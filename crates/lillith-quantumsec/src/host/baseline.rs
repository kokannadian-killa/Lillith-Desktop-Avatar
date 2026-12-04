//! The local baseline: what "normal" looked like on the first scan.
//! Stored as `baseline.json` (+ copies of small config files under
//! `baseline-files/`) in the host-defense folder. Never leaves the machine.

use super::detect;
use super::{sha256, HostDefenseConfig, HostProbe};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Largest file the baseline keeps a copy of (for "revert").
pub const BACKUP_MAX: u64 = 256 * 1024;
/// Largest file the baseline hashes in persistence / account checks.
pub const HASH_MAX: u64 = 4 * 1024 * 1024;

/// What a file looked like (metadata always; hash when readable).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSig {
    /// Size in bytes.
    pub size: u64,
    /// Modification time (unix seconds).
    pub mtime: i64,
    /// Mode bits (permissions + type), 0 when unknown.
    pub mode: u32,
    /// Owner uid.
    pub uid: u32,
    /// Owner gid.
    pub gid: u32,
    /// SHA-256 when readable (and not huge).
    pub sha256: Option<String>,
    /// Symlink target, if it is a symlink.
    pub link: Option<String>,
}

impl FileSig {
    /// Signature of `path` (`None` if it does not exist).
    pub fn of(path: &Path) -> Option<Self> {
        let m = std::fs::symlink_metadata(path).ok()?;
        let mut s = FileSig {
            size: m.len(),
            ..Default::default()
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            s.mtime = m.mtime();
            s.mode = m.mode();
            s.uid = m.uid();
            s.gid = m.gid();
        }
        if m.file_type().is_symlink() {
            s.link = std::fs::read_link(path)
                .ok()
                .map(|p| p.to_string_lossy().into_owned());
        } else if m.is_file() && m.len() <= HASH_MAX {
            s.sha256 = sha256::file_hex(path);
        }
        Some(s)
    }

    /// Whether `other` means the content changed. With hashes on both sides
    /// only the hash counts; otherwise size / mtime / mode / owner.
    pub fn changed(&self, other: &FileSig) -> bool {
        if self.link != other.link {
            return true;
        }
        match (&self.sha256, &other.sha256) {
            (Some(a), Some(b)) => a != b || self.mode != other.mode || self.uid != other.uid,
            _ => {
                self.size != other.size
                    || self.mtime != other.mtime
                    || self.mode != other.mode
                    || self.uid != other.uid
            }
        }
    }

    /// Permission bits only.
    pub fn perm(&self) -> u32 {
        self.mode & 0o7777
    }
}

/// What normal looked like.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Baseline {
    /// When it was made (unix seconds).
    pub created_unix: u64,
    /// Loaded kernel modules.
    pub modules: BTreeSet<String>,
    /// `/proc/sys/kernel/tainted`.
    pub taint: u64,
    /// Accounts in passwd (name → uid).
    pub accounts: BTreeMap<String, u32>,
    /// Account / sudoers / preload / authorized_keys files.
    pub files: BTreeMap<String, FileSig>,
    /// Units, timers, cron, rc and autostart files.
    pub persistence: BTreeMap<String, FileSig>,
    /// Crontab lines per crontab file.
    pub cron_lines: BTreeMap<String, Vec<String>>,
    /// Set-uid / set-gid files.
    pub suid: BTreeSet<String>,
    /// Whether the SUID walk ran (it is a full-scan job).
    pub suid_done: bool,
    /// Listening sockets (`tcp:any:22`).
    pub listeners: BTreeSet<String>,
    /// Critical binaries (path → sha256).
    pub binaries: BTreeMap<String, String>,
}

impl Baseline {
    /// Builds the baseline from the live system under `root` and copies
    /// small config files into `dir/baseline-files/`.
    pub fn build(root: &Path, dir: &Path, cfg: &HostDefenseConfig, _probe: &dyn HostProbe) -> Self {
        let accounts = detect::accounts(root);
        let mut b = Baseline {
            created_unix: now(),
            modules: detect::modules(root),
            taint: detect::taint(root),
            accounts: accounts.iter().map(|a| (a.name.clone(), a.uid)).collect(),
            ..Default::default()
        };
        for p in detect::watched_files(root, &accounts) {
            if let Some(s) = FileSig::of(&p) {
                b.files.insert(key(&p), s);
                keep_copy(dir, &p);
            }
        }
        for p in detect::persistence_files(root, &accounts) {
            if let Some(s) = FileSig::of(&p) {
                if detect::backup_worthy(root, &p) {
                    keep_copy(dir, &p);
                }
                b.persistence.insert(key(&p), s);
            }
        }
        for p in detect::crontab_files(root) {
            if let Ok(t) = std::fs::read_to_string(&p) {
                b.cron_lines.insert(key(&p), detect::cron_lines(&t));
            }
        }
        b.suid = detect::suid_walk(root, cfg.max_walk_entries);
        b.suid_done = true;
        b.listeners = detect::listeners(root).into_keys().collect();
        for p in detect::critical_binaries(root) {
            if let Some(h) = sha256::file_hex(&p) {
                b.binaries.insert(key(&p), h);
            }
        }
        b
    }

    /// `dir/baseline.json`.
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("baseline.json")
    }

    /// Load the saved baseline.
    pub fn load(dir: &Path) -> Option<Self> {
        let s = std::fs::read_to_string(Self::path(dir)).ok()?;
        serde_json::from_str(&s).ok()
    }

    /// Save (owner-only file).
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let s = serde_json::to_string(self).map_err(std::io::Error::other)?;
        write_private(&Self::path(dir), s.as_bytes())
    }
}

/// Map key for a path.
pub fn key(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Where the baseline copy of `path` lives.
pub fn backup_copy(dir: &Path, path: &Path) -> PathBuf {
    let k = key(path);
    let base = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    dir.join("baseline-files")
        .join(format!("{}-{base}", &sha256::hex(k.as_bytes())[..16]))
}

fn keep_copy(dir: &Path, p: &Path) {
    let Ok(m) = std::fs::metadata(p) else { return };
    if !m.is_file() || m.len() > BACKUP_MAX {
        return;
    }
    let Ok(bytes) = std::fs::read(p) else { return };
    let dst = backup_copy(dir, p);
    if let Some(parent) = dst.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = write_private(&dst, &bytes);
}

/// Writes `bytes` to `path`, created `0600` on unix.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path)?;
    f.write_all(bytes)
}

pub(crate) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
