//! Deleting, the only way: a full listing, a Soul Contract click, then the
//! Trash (or, only if the signer picks it and types the list phrase, permanent
//! removal).
//!
//! 1. [`DeletionManifest::build`] walks every requested path (recursively, no
//!    symlink following) and records every file and folder with its size and
//!    modification time, plus totals and a fingerprint. System paths are
//!    refused here (see [`super::protected_reason`]).
//! 2. The manifest is filed as
//!    [`PendingAction::DeletePaths`](crate::soul_contract::PendingAction::DeletePaths).
//!    The ordinary Yes ([`SoulContract::confirm`](crate::soul_contract::SoulContract::confirm))
//!    refuses it. Only [`SoulContract::sign_deletion`](crate::soul_contract::SoulContract::sign_deletion)
//!    with a [`DeletionSignature`] runs it. A Trash signature is made by a
//!    mouse click alone. A permanent-delete signature also needs the typed
//!    phrase (`DELETE 12 ITEMS`). Only the GUI / console can produce one; the
//!    model has no way to.
//! 3. Before anything is removed the paths are listed again; if anything
//!    changed the request is re-filed and the human is asked again.
//! 4. Every removed path is written to `deletions.log`.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use super::{human_size, protected_reason};

/// Most entries one contract may list (a bigger set must be split).
pub const MAX_ENTRIES: usize = 20_000;

/// What a listed entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryKind {
    File,
    Dir,
    Symlink,
    Other,
}

/// One file or folder that would be deleted.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeleteEntry {
    /// Absolute path.
    pub path: PathBuf,
    pub kind: EntryKind,
    /// Bytes (0 for folders).
    pub size: u64,
    /// Modification time, ns since the epoch.
    pub mtime_ns: i128,
    /// Nesting below the requested root (0 = the root itself).
    pub depth: usize,
}

/// Everything a deletion would remove, listed up front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionManifest {
    /// The paths that were asked for (absolute).
    pub roots: Vec<PathBuf>,
    /// Every file and folder, each root followed by its contents.
    pub entries: Vec<DeleteEntry>,
}

/// Why a manifest could not be built.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("refused: {0}")]
    Protected(String),
    #[error("{0} does not exist")]
    Missing(PathBuf),
    #[error("too many items ({0}+); delete a smaller set at a time")]
    TooMany(usize),
    #[error("nothing to delete")]
    Empty,
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl DeletionManifest {
    /// Lists `paths` (absolute or `~`) and everything inside them.
    /// `data_dir` (Lillith's own logs) is protected along with system paths.
    pub fn build(paths: &[PathBuf], data_dir: Option<&Path>) -> Result<Self, ManifestError> {
        let mut roots: Vec<PathBuf> = Vec::new();
        for p in paths {
            let abs = super::real_path(p);
            if let Some(r) = protected_reason(p, data_dir) {
                return Err(ManifestError::Protected(r));
            }
            if std::fs::symlink_metadata(&abs).is_err() {
                return Err(ManifestError::Missing(abs));
            }
            // Skip a root already covered by another one.
            if roots.iter().any(|r| abs.starts_with(r)) {
                continue;
            }
            roots.retain(|r| !r.starts_with(&abs));
            roots.push(abs);
        }
        if roots.is_empty() {
            return Err(ManifestError::Empty);
        }
        roots.sort();
        let mut entries = Vec::new();
        for r in &roots {
            walk(r, 0, &mut entries)?;
        }
        Ok(Self { roots, entries })
    }

    /// Lists the same roots again (to compare before deleting).
    pub fn relist(&self, data_dir: Option<&Path>) -> Result<Self, ManifestError> {
        Self::build(&self.roots, data_dir)
    }

    pub fn files(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.kind != EntryKind::Dir)
            .count()
    }
    pub fn dirs(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.kind == EntryKind::Dir)
            .count()
    }
    pub fn bytes(&self) -> u64 {
        self.entries.iter().map(|e| e.size).sum()
    }

    /// A hash over every path, kind, size and mtime: any change on disk
    /// changes it.
    pub fn fingerprint(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.roots.hash(&mut h);
        self.entries.hash(&mut h);
        h.finish()
    }

    /// What the human must type to sign: `DELETE <n> ITEMS`.
    pub fn phrase(&self) -> String {
        let n = self.entries.len();
        if n == 1 {
            "DELETE 1 ITEM".into()
        } else {
            format!("DELETE {n} ITEMS")
        }
    }

    /// `N files, M folders, X total`.
    pub fn totals(&self) -> String {
        format!(
            "{} file{}, {} folder{}, {} total",
            self.files(),
            if self.files() == 1 { "" } else { "s" },
            self.dirs(),
            if self.dirs() == 1 { "" } else { "s" },
            human_size(self.bytes())
        )
    }

    /// The full listing: one line per entry (indented by depth), every path
    /// absolute, then the totals. Nothing is elided.
    pub fn listing(&self) -> String {
        let mut s = String::new();
        for e in &self.entries {
            s.push_str(&entry_line(e));
            s.push('\n');
        }
        s.push_str(&format!("— {}", self.totals()));
        s
    }
}

/// One listing row: `  [dir]  /abs/path/` / `  1.2 MiB  /abs/file`.
pub fn entry_line(e: &DeleteEntry) -> String {
    let indent = "  ".repeat(e.depth.min(12));
    // Display only: control characters (line breaks included) in a file name or
    // symlink target are written as \u{hex}, so one entry stays one row.
    // Backslashes are left alone, and nothing about deletion, fingerprints,
    // phrases, totals or the deletions log changes.
    let shown = log_escape(&e.path.display().to_string());
    match e.kind {
        EntryKind::Dir => format!("{indent}[dir]     {shown}/"),
        EntryKind::Symlink => {
            let t = std::fs::read_link(&e.path)
                .map(|t| log_escape(&t.display().to_string()))
                .unwrap_or_default();
            format!("{indent}[link]    {shown} -> {t}")
        }
        _ => format!("{indent}{:>9} {shown}", human_size(e.size)),
    }
}

fn walk(p: &Path, depth: usize, out: &mut Vec<DeleteEntry>) -> Result<(), ManifestError> {
    if out.len() >= MAX_ENTRIES {
        return Err(ManifestError::TooMany(MAX_ENTRIES));
    }
    let meta = std::fs::symlink_metadata(p)?;
    let ft = meta.file_type();
    let kind = if ft.is_symlink() {
        EntryKind::Symlink
    } else if ft.is_dir() {
        EntryKind::Dir
    } else if ft.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    };
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i128)
        .unwrap_or(0);
    out.push(DeleteEntry {
        path: p.to_path_buf(),
        kind,
        size: if kind == EntryKind::Dir {
            0
        } else {
            meta.len()
        },
        mtime_ns,
        depth,
    });
    if kind == EntryKind::Dir {
        let mut kids: Vec<PathBuf> = std::fs::read_dir(p)?
            .map(|e| e.map(|e| e.path()))
            .collect::<Result<_, _>>()?;
        kids.sort();
        for k in kids {
            walk(&k, depth + 1, out)?;
        }
    }
    Ok(())
}

/// Trash (default, recoverable) or permanent removal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeleteMode {
    #[default]
    Trash,
    Permanent,
}

impl DeleteMode {
    pub fn as_str(self) -> &'static str {
        match self {
            DeleteMode::Trash => "trash",
            DeleteMode::Permanent => "permanent",
        }
    }
}

/// The human's signature on one exact manifest. It is made by
/// [`DeletionSignature::sign`], carries the manifest's fingerprint, and is
/// consumed by
/// [`SoulContract::sign_deletion`](crate::soul_contract::SoulContract::sign_deletion).
/// Trash is click-only; permanent still needs the typed phrase.
#[derive(Debug, PartialEq, Eq)]
pub struct DeletionSignature {
    fingerprint: u64,
    mode: DeleteMode,
}

/// Why a signature was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignError {
    #[error("type exactly \"{0}\" to sign")]
    WrongPhrase(String),
}

impl DeletionSignature {
    /// Signs `manifest` for `mode`.
    ///
    /// Moving to the Trash is click-only: `typed` is ignored. A permanent
    /// delete still requires `typed` to be the manifest's
    /// [`DeletionManifest::phrase`] (surrounding spaces and letter case
    /// ignored).
    pub fn sign(
        manifest: &DeletionManifest,
        typed: &str,
        mode: DeleteMode,
    ) -> Result<Self, SignError> {
        if mode == DeleteMode::Permanent {
            let want = manifest.phrase();
            let norm = |s: &str| {
                s.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_uppercase()
            };
            if norm(typed) != want {
                return Err(SignError::WrongPhrase(want));
            }
        }
        Ok(Self {
            fingerprint: manifest.fingerprint(),
            mode,
        })
    }
    pub fn mode(&self) -> DeleteMode {
        self.mode
    }
    pub(crate) fn fingerprint(&self) -> u64 {
        self.fingerprint
    }
}

/// Removes exactly the listed set. Trash moves each root into the freedesktop
/// Trash; Permanent removes the listed entries deepest-first with
/// non-recursive calls, so anything that appeared inside a folder after the
/// listing makes that folder's removal fail instead of being deleted unseen.
/// Returns one line per removed path and the first error, if any (it stops
/// there).
pub fn execute(
    manifest: &DeletionManifest,
    mode: DeleteMode,
) -> (Vec<String>, Option<std::io::Error>) {
    execute_in(manifest, mode, &home_trash_dir())
}

/// [`execute`] with an explicit Trash folder.
pub fn execute_in(
    manifest: &DeletionManifest,
    mode: DeleteMode,
    trash: &Path,
) -> (Vec<String>, Option<std::io::Error>) {
    let mut done = Vec::new();
    match mode {
        DeleteMode::Trash if recycle_bin_for(trash) => {
            for r in &manifest.roots {
                match recycle(r) {
                    Ok(()) => done.push(format!(
                        "{} → Recycle Bin",
                        log_escape(&r.display().to_string())
                    )),
                    Err(e) => return (done, Some(e)),
                }
            }
        }
        DeleteMode::Trash => {
            for r in &manifest.roots {
                match trash_put_in(r, trash) {
                    Ok((where_, _)) => done.push(format!(
                        "{} → Trash ({})",
                        log_escape(&r.display().to_string()),
                        log_escape(&where_.display().to_string())
                    )),
                    Err(e) => return (done, Some(e)),
                }
            }
        }
        DeleteMode::Permanent => {
            let mut es: Vec<&DeleteEntry> = manifest.entries.iter().collect();
            es.sort_by(|a, b| {
                b.path
                    .components()
                    .count()
                    .cmp(&a.path.components().count())
            });
            for e in es {
                let r = if e.kind == EntryKind::Dir {
                    std::fs::remove_dir(&e.path)
                } else {
                    std::fs::remove_file(&e.path)
                };
                if let Err(err) = r {
                    return (
                        done,
                        Some(std::io::Error::new(
                            err.kind(),
                            format!("{}: {err}", e.path.display()),
                        )),
                    );
                }
                done.push(format!(
                    "{} (permanently deleted)",
                    log_escape(&e.path.display().to_string())
                ));
            }
        }
    }
    (done, None)
}

/// Whether a Trash delete into `trash` goes to the real Windows Recycle
/// Bin: on Windows, for the default Trash ([`home_trash_dir`]). An explicit
/// other folder (tests, a drive's own Trash) keeps the freedesktop layout.
/// Never on other OSes.
pub fn recycle_bin_for(trash: &Path) -> bool {
    cfg!(windows) && trash == home_trash_dir()
}

/// Sends `path` to the Windows Recycle Bin (`SHFileOperationW`, `FO_DELETE`
/// with `FOF_ALLOWUNDO`, no UI): Explorer's "Restore" brings it back.
/// Lillith's own `trashed` / `restore` / undo-last-delete don't list Recycle
/// Bin items (docs/BOTS.md).
#[cfg(windows)]
pub fn recycle(path: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
        SHFILEOPSTRUCTW,
    };
    let abs = super::normalize(path);
    if std::fs::symlink_metadata(&abs).is_err() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{} is gone", abs.display()),
        ));
    }
    // pFrom is a double-NUL-terminated list.
    let mut from: Vec<u16> = abs.as_os_str().encode_wide().collect();
    from.push(0);
    from.push(0);
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE as _;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as _;
    // SAFETY: `op` and `from` outlive the synchronous call.
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.fAnyOperationsAborted != 0 {
        return Err(std::io::Error::other(format!(
            "the Recycle Bin refused {} (code {r:#x}); nothing deleted",
            abs.display()
        )));
    }
    if std::fs::symlink_metadata(&abs).is_ok() {
        return Err(std::io::Error::other(format!(
            "{} is still there after the Recycle Bin move",
            abs.display()
        )));
    }
    Ok(())
}

/// Not on Windows: never reached ([`recycle_bin_for`] is false).
#[cfg(not(windows))]
pub fn recycle(path: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other(format!(
        "no Recycle Bin here for {}",
        path.display()
    )))
}

/// A path as one `deletions.log` column: control characters (newline, CR,
/// tab, …) and `→` (the column separator) are written as `\u{XX}`, so a
/// file name can't split or forge log lines (QA L10); backslashes stay as
/// they are (Windows paths).
/// [`log_unescape`] reverses it.
pub fn log_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() || c == '→' {
            o.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            o.push(c);
        }
    }
    o
}

/// Reverses [`log_escape`] (only `\u{hex}` of a control character or `→`).
pub fn log_unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("\\u{") {
        o.push_str(&rest[..i]);
        let after = &rest[i + 3..];
        let decoded = after.find('}').and_then(|j| {
            let c = u32::from_str_radix(&after[..j], 16)
                .ok()
                .and_then(char::from_u32)
                .filter(|c| c.is_control() || *c == '→')?;
            Some((c, j))
        });
        match decoded {
            Some((c, j)) => {
                o.push(c);
                rest = &after[j + 1..];
            }
            None => {
                o.push_str("\\u{");
                rest = after;
            }
        }
    }
    o.push_str(rest);
    o
}

/// The `.trashinfo` DeletionDate: local time `YYYY-MM-DDThh:mm:ss` as the
/// freedesktop Trash spec says (QA L9). Off unix (no libc localtime) UTC.
pub fn trash_date(t: std::time::SystemTime) -> String {
    #[cfg(unix)]
    {
        let secs = t
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0) as libc::time_t;
        // SAFETY: localtime_r writes only into `tm`.
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        if !unsafe { libc::localtime_r(&secs, &mut tm) }.is_null() {
            return format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                tm.tm_year + 1900,
                tm.tm_mon + 1,
                tm.tm_mday,
                tm.tm_hour,
                tm.tm_min,
                tm.tm_sec
            );
        }
    }
    crate::soul_contract::format_utc(t)
        .trim_end_matches('Z')
        .to_string()
}

/// Seconds since the epoch of a `YYYY-MM-DDTHH:MM:SSZ` stamp.
fn stamp_secs(ts: &str) -> Option<i64> {
    let b = ts.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let n = |r: std::ops::Range<usize>| ts.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (hh, mm, ss) = (n(11..13)?, n(14..16)?, n(17..19)?);
    // Days from civil (Howard Hinnant).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// The items Lillith's **last** delete-to-Trash put in the Trash, read from
/// `deletions.log` (`<ts>\ttrash\t<path> → Trash (<trashed>)`): the trailing
/// run of `trash` lines within 30 s of the newest one, newest batch only.
/// Recycle Bin and permanent deletes are not restorable here.
pub fn last_trash_batch(deletions_log: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(deletions_log) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut newest: Option<i64> = None;
    for line in text.lines().rev() {
        let mut parts = line.splitn(3, '\t');
        let (Some(ts), Some(kind), Some(rest)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if kind == "ERROR" {
            continue;
        }
        if kind != "trash" {
            // The last delete was permanent: nothing to undo.
            break;
        }
        let Some(t) = stamp_secs(ts) else { continue };
        match newest {
            None => newest = Some(t),
            Some(n) if n - t > 30 => break,
            _ => {}
        }
        if let Some(i) = rest.rfind(" → Trash (") {
            let tail = &rest[i + " → Trash (".len()..];
            // Exactly one closing paren (a name may end with its own).
            let p = tail.strip_suffix(')').unwrap_or(tail);
            out.push(PathBuf::from(log_unescape(p)));
        }
    }
    out.reverse();
    out
}

/// `$XDG_DATA_HOME/Trash` (default `~/.local/share/Trash`).
pub fn home_trash_dir() -> PathBuf {
    if let Some(x) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(x).join("Trash");
    }
    super::home()
        .map(|h| h.join(".local/share/Trash"))
        .unwrap_or_else(|| PathBuf::from(".Trash"))
}

/// Moves `path` into the user's Trash.
pub fn trash_put(path: &Path) -> std::io::Result<(PathBuf, PathBuf)> {
    trash_put_in(path, &home_trash_dir())
}

/// Moves `path` into the freedesktop Trash at `trash` (`files/` + a
/// `.trashinfo` in `info/`). If it lives on another drive, the drive's own
/// `$topdir/.Trash-$uid` is used. Returns `(trashed file, info file)`.
pub fn trash_put_in(path: &Path, trash: &Path) -> std::io::Result<(PathBuf, PathBuf)> {
    let abs = super::normalize(path);
    match put_into(&abs, trash, &abs) {
        Err(e) if super::organize::is_cross_device(&e) => {
            let top = mount_top(&abs)?;
            let uid = current_uid();
            let t = top.join(format!(".Trash-{uid}"));
            let rel = abs.strip_prefix(&top).unwrap_or(&abs).to_path_buf();
            put_into(&abs, &t, &rel).map_err(|e| {
                std::io::Error::new(
                    e.kind(),
                    format!(
                        "can't move {} to a Trash on its drive ({e}); choose permanent delete instead",
                        abs.display()
                    ),
                )
            })
        }
        r => r,
    }
}

fn put_into(abs: &Path, trash: &Path, recorded: &Path) -> std::io::Result<(PathBuf, PathBuf)> {
    put_into_with(abs, trash, recorded, |from, to| std::fs::rename(from, to))
}

/// Saves a **copy** of the file `path` into the Trash at `trash` (with a
/// `.trashinfo` naming `path` as its original place) and leaves `path` as
/// it is. Used to back up a file's old version before it is overwritten,
/// so an edit can be undone with `restore`. Folders are refused.
pub fn trash_copy_in(path: &Path, trash: &Path) -> std::io::Result<(PathBuf, PathBuf)> {
    let abs = super::normalize(path);
    let meta = std::fs::symlink_metadata(&abs)?;
    if !meta.is_file() {
        return Err(std::io::Error::other(format!(
            "{} is not a regular file; no backup made",
            abs.display()
        )));
    }
    put_into_with(&abs, trash, &abs, |from, to| {
        std::fs::copy(from, to).map(|_| ())
    })
}

fn put_into_with(
    abs: &Path,
    trash: &Path,
    recorded: &Path,
    place: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<(PathBuf, PathBuf)> {
    let files = trash.join("files");
    let info = trash.join("info");
    std::fs::create_dir_all(&files)?;
    std::fs::create_dir_all(&info)?;
    let base = abs
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "item".into());
    for n in 1u32.. {
        let name = if n == 1 {
            base.clone()
        } else {
            format!("{base}.{n}")
        };
        let info_path = info.join(format!("{name}.trashinfo"));
        // Reserve the name atomically with the info file.
        let f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&info_path);
        let mut f = match f {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let dest = files.join(&name);
        if std::fs::symlink_metadata(&dest).is_ok() {
            let _ = std::fs::remove_file(&info_path);
            continue;
        }
        use std::io::Write;
        let date = trash_date(std::time::SystemTime::now());
        write!(
            f,
            "[Trash Info]\nPath={}\nDeletionDate={date}\n",
            url_encode(&recorded.to_string_lossy())
        )?;
        drop(f);
        if let Err(e) = place(abs, &dest) {
            let _ = std::fs::remove_file(&dest);
            let _ = std::fs::remove_file(&info_path);
            return Err(e);
        }
        return Ok((dest, info_path));
    }
    unreachable!()
}

/// One thing in the Trash: where it sits now and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashedItem {
    /// Name inside `files/` (and `info/<name>.trashinfo`).
    pub name: String,
    /// The trashed file or folder (`<trash>/files/<name>`).
    pub file: PathBuf,
    /// Its original absolute path (from the `.trashinfo`).
    pub original: PathBuf,
    /// `DeletionDate` as written (local time, `YYYY-MM-DDTHH:MM:SS`).
    pub date: String,
}

impl TrashedItem {
    /// The `.trashinfo` file next to it.
    pub fn info_file(&self) -> PathBuf {
        info_file_of(&self.file)
    }
}

/// `<trash>/info/<name>.trashinfo` for `<trash>/files/<name>`.
pub fn info_file_of(trashed: &Path) -> PathBuf {
    let name = trashed
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let root = trashed
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new(""));
    root.join("info").join(format!("{name}.trashinfo"))
}

/// Whether `trashed` really is an item of a freedesktop Trash: it sits
/// directly in a `files/` folder and has its `.trashinfo`.
pub fn is_trashed_item(trashed: &Path) -> bool {
    trashed
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n == "files")
        && std::fs::symlink_metadata(trashed).is_ok()
        && info_file_of(trashed).is_file()
}

/// Reads one `.trashinfo`'s original path and date.
pub fn read_trashinfo(info: &Path) -> Option<(PathBuf, String)> {
    let text = std::fs::read_to_string(info).ok()?;
    let mut path = None;
    let mut date = String::new();
    for l in text.lines() {
        if let Some(v) = l.strip_prefix("Path=") {
            path = Some(PathBuf::from(url_decode(v.trim())));
        } else if let Some(v) = l.strip_prefix("DeletionDate=") {
            date = v.trim().to_string();
        }
    }
    let p = path?;
    // A relative Path is relative to the Trash's drive; only home-Trash
    // (absolute) entries can be restored by name.
    p.is_absolute().then_some((p, date))
}

/// Everything in the Trash at `trash` that still has its file, newest first.
pub fn trashed_items(trash: &Path) -> Vec<TrashedItem> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(trash.join("info")) else {
        return out;
    };
    for e in rd.flatten() {
        let info = e.path();
        let Some(name) = info
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".trashinfo"))
            .map(str::to_string)
        else {
            continue;
        };
        let file = trash.join("files").join(&name);
        if std::fs::symlink_metadata(&file).is_err() {
            continue;
        }
        if let Some((original, date)) = read_trashinfo(&info) {
            out.push(TrashedItem {
                name,
                file,
                original,
                date,
            });
        }
    }
    out.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.name.cmp(&b.name)));
    out
}

/// Finds what `what` names in `items`: the exact original path, the
/// original's file name (when only one original has it), or else the exact
/// name inside the Trash (`x.txt.2`).
/// The newest wins when the same original was trashed more than once.
pub fn find_trashed<'a>(items: &'a [TrashedItem], what: &str) -> Result<&'a TrashedItem, String> {
    let w = what.trim();
    if w.is_empty() {
        return Err("say which item to restore".into());
    }
    let wp = super::normalize(Path::new(w));
    if let Some(i) = items.iter().find(|i| i.original == wp) {
        return Ok(i);
    }
    let by_name: Vec<&TrashedItem> = items
        .iter()
        .filter(|i| {
            i.original
                .file_name()
                .is_some_and(|n| n.to_string_lossy() == w)
        })
        .collect();
    let mut originals: Vec<&Path> = by_name.iter().map(|i| i.original.as_path()).collect();
    originals.dedup();
    match (by_name.first(), originals.len()) {
        (Some(i), 1) => Ok(i),
        (None, _) => items
            .iter()
            .find(|i| i.name == w)
            .ok_or_else(|| format!("nothing called {w:?} in the Trash")),
        _ => Err(format!(
            "more than one {w:?} in the Trash ({}); give the full original path",
            originals
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn url_decode(s: &str) -> String {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(unix)]
fn current_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self")
        .map(|m| m.uid())
        .unwrap_or(1000)
}
#[cfg(not(unix))]
fn current_uid() -> u32 {
    0
}

#[cfg(unix)]
fn mount_top(p: &Path) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let dev = std::fs::symlink_metadata(p)?.dev();
    let mut top = p.to_path_buf();
    while let Some(parent) = top.parent() {
        match std::fs::metadata(parent) {
            Ok(m) if m.dev() == dev => top = parent.to_path_buf(),
            _ => break,
        }
    }
    Ok(top)
}
#[cfg(not(unix))]
fn mount_top(p: &Path) -> std::io::Result<PathBuf> {
    Ok(p.parent().unwrap_or(p).to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::super::testutil::tmp;
    use super::*;

    #[test]
    fn manifest_lists_every_entry_recursively() {
        let d = tmp("del-manifest");
        std::fs::create_dir_all(d.join("old/deep")).unwrap();
        std::fs::write(d.join("old/a.txt"), "aaaa").unwrap();
        std::fs::write(d.join("old/deep/b.bin"), "bb").unwrap();
        std::fs::write(d.join("lone.log"), "x").unwrap();
        let m = DeletionManifest::build(&[d.join("old"), d.join("lone.log")], None).unwrap();
        let paths: Vec<_> = m.entries.iter().map(|e| e.path.clone()).collect();
        assert_eq!(
            paths,
            vec![
                d.join("lone.log"),
                d.join("old"),
                d.join("old/a.txt"),
                d.join("old/deep"),
                d.join("old/deep/b.bin"),
            ]
        );
        assert_eq!((m.files(), m.dirs(), m.bytes()), (3, 2, 7));
        let l = m.listing();
        for p in &paths {
            assert!(l.contains(&p.display().to_string()), "{l}");
        }
        assert!(l.contains("3 files, 2 folders"));
        assert_eq!(m.phrase(), "DELETE 5 ITEMS");
    }

    #[test]
    fn trash_signs_without_a_phrase_permanent_needs_the_exact_phrase() {
        let d = tmp("del-sign");
        std::fs::write(d.join("x"), "1").unwrap();
        let m = DeletionManifest::build(&[d.join("x")], None).unwrap();
        assert!(DeletionSignature::sign(&m, "", DeleteMode::Trash).is_ok());
        assert!(DeletionSignature::sign(&m, "yes", DeleteMode::Trash).is_ok());
        assert!(DeletionSignature::sign(&m, "yes", DeleteMode::Permanent).is_err());
        assert!(DeletionSignature::sign(&m, "DELETE 2 ITEMS", DeleteMode::Permanent).is_err());
        assert!(DeletionSignature::sign(&m, " delete 1 item ", DeleteMode::Permanent).is_ok());
    }

    #[test]
    fn system_paths_are_refused() {
        for p in ["/", "/usr", "/etc/passwd", "/boot", "/bin"] {
            let r = DeletionManifest::build(&[PathBuf::from(p)], None);
            assert!(matches!(r, Err(ManifestError::Protected(_))), "{p}");
        }
        let h = super::super::home().unwrap();
        assert!(matches!(
            DeletionManifest::build(std::slice::from_ref(&h), None),
            Err(ManifestError::Protected(_))
        ));
        assert!(matches!(
            DeletionManifest::build(&[h.join("..")], None),
            Err(ManifestError::Protected(_))
        ));
    }

    #[test]
    fn trash_writes_a_trashinfo_and_never_clobbers() {
        let d = tmp("del-trash");
        let trash = d.join("Trash");
        std::fs::write(d.join("f.txt"), "1").unwrap();
        let (a, info) = trash_put_in(&d.join("f.txt"), &trash).unwrap();
        assert_eq!(a, trash.join("files/f.txt"));
        let i = std::fs::read_to_string(info).unwrap();
        assert!(i.starts_with("[Trash Info]\nPath=/"), "{i}");
        assert!(i.contains("DeletionDate="));
        std::fs::write(d.join("f.txt"), "2").unwrap();
        let (b, _) = trash_put_in(&d.join("f.txt"), &trash).unwrap();
        assert_eq!(b, trash.join("files/f.txt.2"));
        assert_eq!(std::fs::read_to_string(a).unwrap(), "1");
    }

    #[test]
    fn permanent_never_removes_what_was_not_listed() {
        let d = tmp("del-perm");
        std::fs::create_dir(d.join("dir")).unwrap();
        std::fs::write(d.join("dir/a"), "1").unwrap();
        let m = DeletionManifest::build(&[d.join("dir")], None).unwrap();
        std::fs::write(d.join("dir/new"), "late").unwrap();
        assert!(execute(&m, DeleteMode::Permanent).1.is_some());
        assert!(d.join("dir/new").exists(), "unlisted file survived");
        assert!(!d.join("dir/a").exists());
    }

    #[test]
    fn trash_copy_keeps_the_file_and_records_where_it_came_from() {
        let d = tmp("del-copy");
        let trash = d.join("Trash");
        std::fs::write(d.join("notes 1%.txt"), "old").unwrap();
        let (saved, info) = trash_copy_in(&d.join("notes 1%.txt"), &trash).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.join("notes 1%.txt")).unwrap(),
            "old"
        );
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), "old");
        assert!(info.is_file());
        assert!(is_trashed_item(&saved));
        let items = trashed_items(&trash);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].original, d.join("notes 1%.txt"), "url-decoded");
        assert_eq!(items[0].info_file(), info);
        // Folders are never "backed up" this way.
        std::fs::create_dir(d.join("dir")).unwrap();
        assert!(trash_copy_in(&d.join("dir"), &trash).is_err());
        // Something that is not in a Trash is not an item.
        assert!(!is_trashed_item(&d.join("notes 1%.txt")));
    }

    #[test]
    fn find_trashed_by_path_name_or_trash_name() {
        let d = tmp("del-find");
        let trash = d.join("Trash");
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::create_dir_all(d.join("b")).unwrap();
        std::fs::write(d.join("a/x.txt"), "1").unwrap();
        std::fs::write(d.join("b/x.txt"), "2").unwrap();
        std::fs::write(d.join("a/y.txt"), "3").unwrap();
        for p in ["a/x.txt", "b/x.txt", "a/y.txt"] {
            trash_put_in(&d.join(p), &trash).unwrap();
        }
        let items = trashed_items(&trash);
        assert_eq!(items.len(), 3);
        assert_eq!(
            find_trashed(&items, &d.join("b/x.txt").display().to_string())
                .unwrap()
                .original,
            d.join("b/x.txt")
        );
        assert_eq!(
            find_trashed(&items, "y.txt").unwrap().original,
            d.join("a/y.txt")
        );
        let e = find_trashed(&items, "x.txt").unwrap_err();
        assert!(e.contains("more than one"), "{e}");
        assert_eq!(find_trashed(&items, "x.txt.2").unwrap().name, "x.txt.2");
        assert!(find_trashed(&items, "nope").is_err());
        assert!(find_trashed(&items, "  ").is_err());
    }

    #[test]
    fn url_decode_round_trips_and_tolerates_junk() {
        let s = "/home/ko/My Files/ünï%.txt";
        assert_eq!(url_decode(&url_encode(s)), s);
        assert_eq!(url_decode("a%2"), "a%2");
        assert_eq!(url_decode("a%zz"), "a%zz");
    }

    #[test]
    fn only_windows_default_trash_uses_the_recycle_bin() {
        assert!(!recycle_bin_for(Path::new("/tmp/some/Trash")));
        assert_eq!(recycle_bin_for(&home_trash_dir()), cfg!(windows));
        #[cfg(not(windows))]
        assert!(recycle(Path::new("/nonexistent")).is_err());
    }

    #[test]
    fn the_last_delete_batch_is_read_back_from_the_log() {
        let d = std::env::temp_dir().join(format!("lillith-lastdel-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let log = d.join("deletions.log");
        std::fs::write(
            &log,
            "2026-12-01T10:00:00Z\ttrash\t/h/old → Trash (/T/files/old)\n\
             2026-12-01T11:59:59Z\ttrash\t/h/a → Trash (/T/files/a)\n\
             2026-12-01T12:00:01Z\ttrash\t/h/b c → Trash (/T/files/b c)\n",
        )
        .unwrap();
        assert_eq!(
            last_trash_batch(&log),
            [PathBuf::from("/T/files/a"), PathBuf::from("/T/files/b c")]
        );
        std::fs::write(
            &log,
            "2026-12-01T12:00:01Z\tpermanent\t/h/x (permanently deleted)\n",
        )
        .unwrap();
        assert!(last_trash_batch(&log).is_empty());
        assert_eq!(stamp_secs("1970-01-01T00:00:10Z"), Some(10));
        // A name ending in its own paren keeps it.
        std::fs::write(
            &log,
            "2026-12-01T12:00:01Z\ttrash\t/h/f (1) → Trash (/T/files/f (1))\n",
        )
        .unwrap();
        assert_eq!(last_trash_batch(&log), [PathBuf::from("/T/files/f (1)")]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn log_columns_escape_controls_and_the_separator() {
        for raw in [
            "a\nb\tc\rd",
            "x → Trash (y)",
            r"C:\Users\ko\new",
            "plain",
            "\\u{zz}",
        ] {
            let e = log_escape(raw);
            assert!(!e.contains(['\n', '\r', '\t', '→']), "{e}");
            assert_eq!(log_unescape(&e), raw);
        }
        assert_eq!(log_escape(r"C:\new"), r"C:\new", "backslashes untouched");
    }

    #[test]
    fn trashinfo_dates_have_no_zone_suffix() {
        let t = trash_date(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000));
        assert_eq!(t.len(), 19, "{t}");
        assert!(!t.ends_with('Z'));
    }

    #[cfg(unix)]
    #[test]
    fn listing_keeps_one_row_per_entry_when_a_file_name_has_a_newline() {
        let d = tmp("del-list-newline-name");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a\n  0 B  FAKE-ROW.txt"), "x").unwrap();
        std::fs::write(d.join("plain.txt"), "y").unwrap();
        let m = DeletionManifest::build(std::slice::from_ref(&d), None).unwrap();
        let l = m.listing();
        let rows: Vec<&str> = l.lines().collect();
        // dir + 2 files + totals
        assert_eq!(rows.len(), m.entries.len() + 1, "{l:?}");
        assert_eq!(m.entries.len(), 3);
        assert!(
            !rows
                .iter()
                .any(|r| r.trim_start().starts_with("0 B  FAKE-ROW.txt")),
            "{l:?}"
        );
        assert!(l.contains("a\\u{a}  0 B  FAKE-ROW.txt"), "{l:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn listing_keeps_one_row_per_entry_when_a_symlink_target_has_a_newline() {
        let d = tmp("del-list-newline-target");
        std::fs::create_dir_all(&d).unwrap();
        std::os::unix::fs::symlink("elsewhere\n  0 B  /fake/target.txt", d.join("link")).unwrap();
        std::fs::write(d.join("plain.txt"), "y").unwrap();
        let m = DeletionManifest::build(std::slice::from_ref(&d), None).unwrap();
        let l = m.listing();
        let rows: Vec<&str> = l.lines().collect();
        assert_eq!(m.entries.len(), 3);
        assert_eq!(rows.len(), m.entries.len() + 1, "{l:?}");
        assert!(
            !rows
                .iter()
                .any(|r| r.trim_start().starts_with("0 B  /fake/target.txt")),
            "{l:?}"
        );
        assert!(
            l.contains("elsewhere\\u{a}  0 B  /fake/target.txt"),
            "{l:?}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
