//! Crash-safe backup and one-click undo journal for the Privacy bot (Balam).
//!
//! Before any setting or file is changed, Balam writes an atomic journal with
//! JournalState::InProgress containing every original value or file snapshot.
//! After all changes finish it transitions to JournalState::Applied.
//! If a crash or error happens partway through, the on-disk InProgress journal
//! still holds every original value so one-click undo restores the exact prior state.

use super::redact::redact_macs;
use super::runner::{CommandRunner, RunnerError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Lifecycle state of a persisted privacy backup journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JournalState {
    /// Written before mutations start; indicates a crash or interruption if left on disk.
    InProgress,
    /// All mutations finished cleanly.
    Applied,
    /// Undo restored the original state.
    Restored,
}

/// One reversible item stored inside a BackupJournal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    NmReload {
        uuid: String,
        requires_admin: bool,
    },
}

/// One atomic backup bundle for a privacy job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupJournal {
    pub id: String,
    pub job_label: String,
    pub state: JournalState,
    pub entries: Vec<BackupEntry>,
}

/// Errors during journal persistence or undo.
#[derive(Debug, thiserror::Error)]
pub enum UndoError {
    #[error("journal I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("journal parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("undo command failed: {0}")]
    Runner(#[from] RunnerError),
    #[error("undo step failed: {0}")]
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

    /// Snapshots a file before modifying it.
    pub fn snapshot_file(path: &Path, requires_admin: bool) -> std::io::Result<BackupEntry> {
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

    /// Atomically persists the journal into journal_dir/<id>.json.
    pub fn save(&self, journal_dir: &Path) -> Result<PathBuf, UndoError> {
        std::fs::create_dir_all(journal_dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(journal_dir, std::fs::Permissions::from_mode(0o700));
        }
        let target = journal_dir.join(format!("{}.json", self.id));
        let tmp = journal_dir.join(format!(".{}.json.tmp", self.id));
        let data = serde_json::to_vec_pretty(self)?;
        std::fs::write(&tmp, &data)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, &target)?;
        Ok(target)
    }

    /// Loads a persisted journal from disk.
    pub fn load(path: &Path) -> Result<Self, UndoError> {
        let data = std::fs::read(path)?;
        Ok(serde_json::from_slice(&data)?)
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
                    restore_file(path, original.as_deref(), *requires_admin, runner)?;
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
                    let args = [
                        "connection",
                        "modify",
                        uuid.as_str(),
                        key.as_str(),
                        old_value.as_str(),
                    ];
                    let out = if *requires_admin {
                        runner.run_admin("nmcli", &args)?
                    } else {
                        runner.run("nmcli", &args)?
                    };
                    if !out.success() {
                        return Err(UndoError::StepFailed(redact_macs(&format!(
                            "nmcli restore {key} failed: {}",
                            out.stderr.trim()
                        ))));
                    }
                    restored_items.push(redact_macs(&format!("restored NM {key}={old_value}")));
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
                return Err(UndoError::StepFailed(redact_macs(&format!(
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
                let tmp = std::env::temp_dir().join(format!(
                    "lillith-privacy-restore-{}.tmp",
                    std::process::id()
                ));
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

    match original {
        None => {
            if path.exists() {
                std::fs::remove_file(path)?;
            }
        }
        Some(bytes) => {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let tmp = path.with_extension("lillith-restore.tmp");
            std::fs::write(&tmp, bytes)?;
            std::fs::rename(&tmp, path)?;
        }
    }
    Ok(())
}
