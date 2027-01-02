//! Crash-safe backup and one-click undo journal for the Privacy bot (Balam).
//!
//! Before any setting or file is changed, Balam writes an atomic journal with
//! JournalState::InProgress containing every original value or file snapshot.
//! After all changes finish it transitions to JournalState::Applied.
//! If a crash or error happens partway through, the on-disk InProgress journal
//! still holds every original value so one-click undo restores the exact prior state.

use super::mac::{redact_nmcli_text, unescape_nmcli_value};
use super::redact::redact_macs;
use super::runner::{CommandRunner, RunnerError};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static UNDO_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Lifecycle state of a persisted privacy backup journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalState {
    /// Written before mutations start; indicates a crash or interruption if left on disk.
    InProgress,
    /// All mutations finished cleanly.
    Applied,
    /// Undo restored the original state.
    Restored,
}

/// One reversible item stored inside a BackupJournal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupEntry {
    /// A file on disk: original is None if the file did not exist before
    /// (undo removes it) or Some(bytes) to restore its exact prior bytes.
    File {
        path: PathBuf,
        original: Option<Vec<u8>>,
        requires_admin: bool,
    },
    /// A NetworkManager connection property (nmcli connection modify <uuid> <key> <old_value>).
    NmProperty {
        uuid: String,
        key: String,
        old_value: String,
        requires_admin: bool,
    },
    /// Bring a NetworkManager connection back up after restoring its properties.
    NmReload { uuid: String, requires_admin: bool },
}

/// One atomic backup bundle for a privacy job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupJournal {
    pub id: String,
    pub job_label: String,
    pub state: JournalState,
    pub entries: Vec<BackupEntry>,
}

/// Errors during journal persistence or undo.
#[derive(Debug)]
pub enum UndoError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Runner(RunnerError),
    StepFailed(String),
}

/// Summary of what one-click undo restored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoReport {
    pub journal_id: String,
    pub was_incomplete_crash: bool,
    pub restored_items: Vec<String>,
}

impl BackupJournal {
    pub fn new(
        id: impl Into<String>,
        job_label: impl Into<String>,
        entries: Vec<BackupEntry>,
    ) -> Self {
        Self {
            id: id.into(),
            job_label: job_label.into(),
            state: JournalState::InProgress,
            entries,
        }
    }

    /// Snapshots a file before modifying it (refuses symlinked target or parent).
    pub fn snapshot_file(path: &Path, requires_admin: bool) -> std::io::Result<BackupEntry> {
        if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(std::io::Error::other(format!(
                "{} is a symlink; symlinks are never followed",
                path.display()
            )));
        }
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty()
                && std::fs::symlink_metadata(parent).is_ok_and(|m| m.file_type().is_symlink())
            {
                return Err(std::io::Error::other(format!(
                    "{} is a symlink; symlinks are never followed",
                    parent.display()
                )));
            }
        }
        let original = match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        Ok(BackupEntry::File {
            path: path.to_path_buf(),
            original,
            requires_admin,
        })
    }

    /// Atomically persists the journal into journal_dir/<id>.json with private permissions
    /// (dir 0700, file 0600 on Unix) using an exclusively created temp file.
    pub fn save(&self, journal_dir: &Path) -> Result<PathBuf, UndoError> {
        std::fs::create_dir_all(journal_dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(journal_dir, std::fs::Permissions::from_mode(0o700))?;
        }
        let target = journal_dir.join(format!("{}.json", self.id));
        if std::fs::symlink_metadata(&target).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(UndoError::StepFailed(format!(
                "{} is a symlink; symlinks are never followed",
                target.display()
            )));
        }
        let seq = UNDO_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = journal_dir.join(format!(
            ".{}.{}.{}.json.tmp",
            self.id,
            std::process::id(),
            seq
        ));
        let data = serde_json::to_vec_pretty(&self.to_json())?;
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        if let Err(e) = f.write_all(&data).and_then(|()| f.flush()) {
            drop(f);
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        drop(f);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Err(e) = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)) {
                let _ = std::fs::remove_file(&tmp);
                return Err(e.into());
            }
        }
        if let Err(e) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(target)
    }

    /// Loads a persisted journal from disk.
    pub fn load(path: &Path) -> Result<Self, UndoError> {
        let data = std::fs::read(path)?;
        let v: serde_json::Value = serde_json::from_slice(&data)?;
        Self::from_json(&v)
    }

    /// Lists all journals in journal_dir that have not yet been restored
    /// (both Applied and crashed InProgress journals).
    pub fn list_undoable(journal_dir: &Path) -> Result<Vec<(PathBuf, BackupJournal)>, UndoError> {
        let mut out = Vec::new();
        let rd = match std::fs::read_dir(journal_dir) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
            Err(e) => return Err(e.into()),
        };
        for entry in rd {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if let Ok(j) = Self::load(&path) {
                if j.state != JournalState::Restored {
                    out.push((path, j));
                }
            }
        }
        out.sort_by(|a, b| a.1.id.cmp(&b.1.id));
        Ok(out)
    }

    /// Executes one-click undo for this journal, restoring entries in reverse order.
    /// Works identically whether the journal is Applied or InProgress (after a crash).
    pub fn restore(
        &mut self,
        journal_dir: &Path,
        runner: &dyn CommandRunner,
    ) -> Result<UndoReport, UndoError> {
        let was_incomplete_crash = self.state == JournalState::InProgress;
        let mut restored_items = Vec::new();

        let mut reloads: Vec<(String, bool)> = Vec::new();
        for entry in self.entries.iter().rev() {
            match entry {
                BackupEntry::File {
                    path,
                    original,
                    requires_admin,
                } => {
                    restore_file(
                        path,
                        original.as_deref(),
                        *requires_admin,
                        journal_dir,
                        runner,
                    )?;
                    let action = if original.is_some() {
                        format!("restored {}", path.display())
                    } else {
                        format!("removed newly created {}", path.display())
                    };
                    restored_items.push(redact_macs(&action));
                }
                BackupEntry::NmProperty {
                    uuid,
                    key,
                    old_value,
                    requires_admin,
                } => {
                    if old_value.contains("[MAC:REDACTED]") {
                        return Err(UndoError::StepFailed(format!(
                            "cannot restore {key}: backup journal contains a redacted MAC placeholder instead of the original address; restore it manually in NetworkManager"
                        )));
                    }
                    // Older journals may hold the nmcli-escaped form (02\\:11\\:...); normalize it,
                    // and never hand nmcli a cloned-mac value that is neither a MAC nor a keyword.
                    let restore_value = if key.ends_with("cloned-mac-address") {
                        normalize_cloned_mac_old_value(old_value).map_err(UndoError::StepFailed)?
                    } else {
                        old_value.clone()
                    };
                    let args = [
                        "connection",
                        "modify",
                        uuid.as_str(),
                        key.as_str(),
                        restore_value.as_str(),
                    ];
                    let out = if *requires_admin {
                        runner.run_admin("nmcli", &args)?
                    } else {
                        runner.run("nmcli", &args)?
                    };
                    if !out.success() {
                        return Err(UndoError::StepFailed(redact_nmcli_text(&format!(
                            "nmcli restore {key} failed: {}",
                            out.stderr.trim()
                        ))));
                    }
                    restored_items.push(redact_nmcli_text(&format!(
                        "restored NM {key}={restore_value}"
                    )));
                }
                BackupEntry::NmReload {
                    uuid,
                    requires_admin,
                } => {
                    reloads.push((uuid.clone(), *requires_admin));
                }
            }
        }

        for (uuid, requires_admin) in reloads {
            let down_args = ["connection", "down", uuid.as_str()];
            let up_args = ["connection", "up", uuid.as_str()];
            let _ = if requires_admin {
                runner.run_admin("nmcli", &down_args)
            } else {
                runner.run("nmcli", &down_args)
            };
            let up = if requires_admin {
                runner.run_admin("nmcli", &up_args)?
            } else {
                runner.run("nmcli", &up_args)?
            };
            if !up.success() {
                return Err(UndoError::StepFailed(redact_nmcli_text(&format!(
                    "nmcli connection up failed during undo: {}",
                    up.stderr.trim()
                ))));
            }
            restored_items.push(format!("reloaded NM connection {uuid}"));
        }

        self.state = JournalState::Restored;
        self.save(journal_dir)?;

        Ok(UndoReport {
            journal_id: self.id.clone(),
            was_incomplete_crash,
            restored_items,
        })
    }
}

fn restore_file(
    path: &Path,
    original: Option<&[u8]>,
    requires_admin: bool,
    journal_dir: &Path,
    runner: &dyn CommandRunner,
) -> Result<(), UndoError> {
    if requires_admin {
        let p_str = path.to_string_lossy();
        match original {
            None => {
                let out = runner.run_admin("rm", &["-f", "--", p_str.as_ref()])?;
                if !out.success() {
                    return Err(UndoError::StepFailed(format!(
                        "admin remove {} failed: {}",
                        path.display(),
                        out.stderr.trim()
                    )));
                }
            }
            Some(bytes) => {
                // In the owner-only journal folder, never shared /tmp: root installs this file.
                let tmp = journal_dir.join(format!(".restore-{}.tmp", std::process::id()));
                std::fs::write(&tmp, bytes)?;
                let tmp_str = tmp.to_string_lossy();
                let res =
                    runner.run_admin("install", &["-m", "644", tmp_str.as_ref(), p_str.as_ref()]);
                let _ = std::fs::remove_file(&tmp);
                let out = res?;
                if !out.success() {
                    return Err(UndoError::StepFailed(format!(
                        "admin restore {} failed: {}",
                        path.display(),
                        out.stderr.trim()
                    )));
                }
            }
        }
        return Ok(());
    }

    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(UndoError::StepFailed(format!(
            "{} is a symlink; symlinks are never followed",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty()
            && std::fs::symlink_metadata(parent).is_ok_and(|m| m.file_type().is_symlink())
        {
            return Err(UndoError::StepFailed(format!(
                "{} is a symlink; symlinks are never followed",
                parent.display()
            )));
        }
    }
    match original {
        None => {
            if std::fs::symlink_metadata(path).is_ok() {
                std::fs::remove_file(path)?;
            }
        }
        Some(bytes) => {
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            std::fs::create_dir_all(parent)?;
            if std::fs::symlink_metadata(parent).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(UndoError::StepFailed(format!(
                    "{} is a symlink; symlinks are never followed",
                    parent.display()
                )));
            }
            let seq = UNDO_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let stem = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
            let tmp = parent.join(format!(
                ".{stem}.{}.{}.lillith-restore.tmp",
                std::process::id(),
                seq
            ));
            if std::fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(UndoError::StepFailed(format!(
                    "{} is a symlink; symlinks are never followed",
                    tmp.display()
                )));
            }
            let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            if let Err(e) = f.write_all(bytes).and_then(|()| f.flush()) {
                drop(f);
                let _ = std::fs::remove_file(&tmp);
                return Err(e.into());
            }
            drop(f);
            if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
                let _ = std::fs::remove_file(&tmp);
                return Err(UndoError::StepFailed(format!(
                    "{} is a symlink; symlinks are never followed",
                    path.display()
                )));
            }
            if let Err(e) = std::fs::rename(&tmp, path) {
                let _ = std::fs::remove_file(&tmp);
                return Err(e.into());
            }
        }
    }
    Ok(())
}

impl std::fmt::Display for UndoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "journal I/O error: {e}"),
            Self::Json(e) => write!(f, "journal parse error: {e}"),
            Self::Runner(e) => write!(f, "undo command failed: {e}"),
            Self::StepFailed(s) => write!(f, "undo step failed: {s}"),
        }
    }
}

impl std::error::Error for UndoError {}

impl From<std::io::Error> for UndoError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for UndoError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

impl From<RunnerError> for UndoError {
    fn from(e: RunnerError) -> Self {
        Self::Runner(e)
    }
}

fn bad_json(msg: &str) -> UndoError {
    match serde_json::from_str::<serde_json::Value>(msg) {
        Err(e) => UndoError::Json(e),
        Ok(_) => unreachable!("invalid json literal"),
    }
}

fn field<'a>(v: &'a serde_json::Value, k: &str) -> Result<&'a serde_json::Value, UndoError> {
    v.get(k)
        .ok_or_else(|| UndoError::StepFailed(format!("journal is missing `{k}`")))
}

fn str_field(v: &serde_json::Value, k: &str) -> Result<String, UndoError> {
    field(v, k)?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| UndoError::StepFailed(format!("journal `{k}` is not text")))
}

fn bool_field(v: &serde_json::Value, k: &str) -> Result<bool, UndoError> {
    field(v, k)?
        .as_bool()
        .ok_or_else(|| UndoError::StepFailed(format!("journal `{k}` is not true/false")))
}

impl JournalState {
    fn as_str(self) -> &'static str {
        match self {
            Self::InProgress => "InProgress",
            Self::Applied => "Applied",
            Self::Restored => "Restored",
        }
    }
}

impl BackupEntry {
    fn to_json(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Self::File {
                path,
                original,
                requires_admin,
            } => json!({"File": {
                "path": path.to_string_lossy(),
                "original": original,
                "requires_admin": requires_admin,
            }}),
            Self::NmProperty {
                uuid,
                key,
                old_value,
                requires_admin,
            } => json!({"NmProperty": {
                "uuid": uuid,
                "key": key,
                "old_value": old_value,
                "requires_admin": requires_admin,
            }}),
            Self::NmReload {
                uuid,
                requires_admin,
            } => json!({"NmReload": {"uuid": uuid, "requires_admin": requires_admin}}),
        }
    }

    fn from_json(v: &serde_json::Value) -> Result<Self, UndoError> {
        if let Some(f) = v.get("File") {
            let original = match field(f, "original")? {
                serde_json::Value::Null => None,
                serde_json::Value::Array(a) => {
                    let mut out = Vec::with_capacity(a.len());
                    for b in a {
                        let n = b.as_u64().filter(|n| *n <= 255).ok_or_else(|| {
                            UndoError::StepFailed("journal file bytes are invalid".into())
                        })?;
                        out.push(n as u8);
                    }
                    Some(out)
                }
                _ => {
                    return Err(UndoError::StepFailed(
                        "journal `original` is invalid".into(),
                    ))
                }
            };
            return Ok(Self::File {
                path: PathBuf::from(str_field(f, "path")?),
                original,
                requires_admin: bool_field(f, "requires_admin")?,
            });
        }
        if let Some(n) = v.get("NmProperty") {
            return Ok(Self::NmProperty {
                uuid: str_field(n, "uuid")?,
                key: str_field(n, "key")?,
                old_value: str_field(n, "old_value")?,
                requires_admin: bool_field(n, "requires_admin")?,
            });
        }
        if let Some(n) = v.get("NmReload") {
            return Ok(Self::NmReload {
                uuid: str_field(n, "uuid")?,
                requires_admin: bool_field(n, "requires_admin")?,
            });
        }
        let _ = bad_json;
        Err(UndoError::StepFailed("journal entry is invalid".into()))
    }
}

impl BackupJournal {
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "job_label": self.job_label,
            "state": self.state.as_str(),
            "entries": self.entries.iter().map(BackupEntry::to_json).collect::<Vec<_>>(),
        })
    }

    fn from_json(v: &serde_json::Value) -> Result<Self, UndoError> {
        let state = match str_field(v, "state")?.as_str() {
            "InProgress" => JournalState::InProgress,
            "Applied" => JournalState::Applied,
            "Restored" => JournalState::Restored,
            _ => return Err(UndoError::StepFailed("journal state is invalid".into())),
        };
        let mut entries = Vec::new();
        for e in field(v, "entries")?
            .as_array()
            .ok_or_else(|| UndoError::StepFailed("journal `entries` is not a list".into()))?
        {
            entries.push(BackupEntry::from_json(e)?);
        }
        Ok(Self {
            id: str_field(v, "id")?,
            job_label: str_field(v, "job_label")?,
            state,
            entries,
        })
    }
}

/// Normalizes a journaled cloned-mac-address old value for `nmcli connection modify`.
/// Unescapes nmcli's backslash escapes, then accepts an empty value (NM default), a
/// known keyword, or a plain MAC address (colon or hyphen separated). Anything else,
/// including a redacted placeholder, is refused.
fn normalize_cloned_mac_old_value(old_value: &str) -> Result<String, String> {
    let v = unescape_nmcli_value(old_value.trim());
    let lower = v.to_ascii_lowercase();
    if v.is_empty()
        || matches!(
            lower.as_str(),
            "stable" | "stable-ssid" | "random" | "permanent" | "preserve"
        )
        || is_plain_mac(&v)
    {
        return Ok(v);
    }
    Err(
        "cannot restore cloned-mac-address: backup journal value is not a MAC address or a known NetworkManager keyword (stable, stable-ssid, random, permanent, preserve); restore it manually in NetworkManager"
            .to_string(),
    )
}

fn is_plain_mac(v: &str) -> bool {
    let sep = if v.contains(':') {
        ':'
    } else if v.contains('-') {
        '-'
    } else {
        return false;
    };
    let parts: Vec<&str> = v.split(sep).collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
mod cloned_mac_tests {
    use super::normalize_cloned_mac_old_value;

    #[test]
    fn every_networkmanager_keyword_can_be_restored() {
        for v in [
            "",
            "stable",
            "stable-ssid",
            "random",
            "permanent",
            "preserve",
            "02:11:22:33:44:55",
        ] {
            assert_eq!(normalize_cloned_mac_old_value(v).as_deref(), Ok(v));
        }
        assert!(normalize_cloned_mac_old_value("stable-other").is_err());
    }
}
