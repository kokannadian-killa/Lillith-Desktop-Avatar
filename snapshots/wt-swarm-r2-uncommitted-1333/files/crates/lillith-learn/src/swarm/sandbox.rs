//! One folder per project. A bot's file tools only ever resolve paths
//! inside it: `..` is refused, symlinks are resolved and must stay inside,
//! and an absolute path outside is [`SandboxError::Outside`] (the tool
//! layer then routes it to the Soul Contract tiers or refuses it; nothing
//! here writes outside).

use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

/// Most bytes one read returns.
pub const MAX_READ: usize = 64 * 1024;
/// Largest file one write may create.
pub const MAX_WRITE: usize = 1024 * 1024;
/// Most entries one listing returns.
pub const MAX_LIST: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    /// Empty path, NUL, bad project name.
    Bad(String),
    /// `..` or a symlink leading out of the sandbox. Never routed anywhere.
    Escape(String),
    /// An absolute path outside the sandbox (routable to the card tiers).
    Outside(PathBuf),
    Io(String),
    TooBig(usize),
}

impl std::fmt::Display for SandboxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SandboxError::Bad(p) => write!(f, "bad path {p:?}"),
            SandboxError::Escape(p) => write!(f, "{p:?} leaves the project sandbox; refused"),
            SandboxError::Outside(_) => write!(f, "path is outside the project sandbox"),
            SandboxError::Io(e) => write!(f, "{e}"),
            SandboxError::TooBig(n) => write!(f, "{n} bytes is over the limit"),
        }
    }
}

fn io_err(e: io::Error) -> SandboxError {
    SandboxError::Io(e.to_string())
}

/// A project's sandbox folder (canonical).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    /// `<projects>/<project>`, created 0700 if missing. `project` is a
    /// bot-id-shaped name (no separators, no dots).
    pub fn open(projects: &Path, project: &str) -> Result<Self, SandboxError> {
        super::bot::check_id(project).map_err(|e| SandboxError::Bad(e.to_string()))?;
        let dir = projects.join(project);
        crate::store::private_dir(&dir).map_err(io_err)?;
        let root = dir.canonicalize().map_err(io_err)?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The real path of `p` inside the sandbox. Relative paths are taken
    /// from the root; an absolute path must already be inside it.
    pub fn resolve(&self, p: &str) -> Result<PathBuf, SandboxError> {
        if p.trim().is_empty() || p.contains('\0') {
            return Err(SandboxError::Bad(p.into()));
        }
        let path = Path::new(p);
        if path.components().any(|c| c == Component::ParentDir) {
            return Err(SandboxError::Escape(p.into()));
        }
        let joined = if path.is_absolute() || path.has_root() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        // The deepest part that exists, resolved (symlinks followed).
        let mut existing = joined.as_path();
        let mut rest: Vec<&std::ffi::OsStr> = Vec::new();
        loop {
            if std::fs::symlink_metadata(existing).is_ok() {
                break;
            }
            match (existing.file_name(), existing.parent()) {
                (Some(n), Some(parent)) => {
                    rest.push(n);
                    existing = parent;
                }
                _ => return Err(SandboxError::Bad(p.into())),
            }
        }
        let real = match existing.canonicalize() {
            Ok(r) => r,
            // A dangling symlink: never follow it.
            Err(_) => return Err(SandboxError::Escape(p.into())),
        };
        let mut out = real;
        for n in rest.iter().rev() {
            out.push(n);
        }
        if out.starts_with(&self.root) {
            Ok(out)
        } else if path.is_absolute() && !joined.starts_with(&self.root) {
            Err(SandboxError::Outside(joined))
        } else {
            Err(SandboxError::Escape(p.into()))
        }
    }

    /// Up to [`MAX_READ`] bytes of a file (lossy UTF-8).
    pub fn read(&self, p: &str) -> Result<String, SandboxError> {
        let path = self.resolve(p)?;
        let mut o = std::fs::OpenOptions::new();
        o.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.custom_flags(libc::O_NOFOLLOW);
        }
        let f = o.open(&path).map_err(io_err)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if f.metadata().map_err(io_err)?.nlink() > 1 {
                return Err(SandboxError::Escape(p.into()));
            }
        }
        let mut buf = Vec::new();
        f.take(MAX_READ as u64 + 1)
            .read_to_end(&mut buf)
            .map_err(io_err)?;
        let cut = buf.len() > MAX_READ;
        buf.truncate(MAX_READ);
        let mut s = String::from_utf8_lossy(&buf).into_owned();
        if cut {
            s.push_str("\n[cut at 64 KiB]");
        }
        Ok(s)
    }

    /// The names in a folder (`/` after folders), sorted, capped.
    pub fn list(&self, p: &str) -> Result<Vec<String>, SandboxError> {
        let path = self.resolve(p)?;
        let mut out: Vec<String> = std::fs::read_dir(&path)
            .map_err(io_err)?
            .flatten()
            .map(|e| {
                let mut n = e.file_name().to_string_lossy().into_owned();
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    n.push('/');
                }
                n
            })
            .collect();
        out.sort();
        out.truncate(MAX_LIST);
        Ok(out)
    }

    /// Makes a folder (and its parents) inside the sandbox.
    pub fn mkdir(&self, p: &str) -> Result<PathBuf, SandboxError> {
        let path = self.resolve(p)?;
        crate::store::private_dir(&path).map_err(io_err)?;
        // Re-check after creating: nothing raced a symlink in.
        self.resolve(p)
    }

    /// Writes a file inside the sandbox (parents created). Refuses to write
    /// through a symlink.
    pub fn write(&self, p: &str, body: &str) -> Result<PathBuf, SandboxError> {
        if body.len() > MAX_WRITE {
            return Err(SandboxError::TooBig(body.len()));
        }
        let path = self.resolve(p)?;
        if let Some(parent) = path.parent() {
            crate::store::private_dir(parent).map_err(io_err)?;
        }
        if let Ok(m) = std::fs::symlink_metadata(&path) {
            if m.file_type().is_symlink() {
                return Err(SandboxError::Escape(p.into()));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if m.nlink() > 1 {
                    return Err(SandboxError::Escape(p.into()));
                }
            }
        }
        // Re-resolve after creating parents (a raced symlink is caught).
        let again = self.resolve(p)?;
        if again != path {
            return Err(SandboxError::Escape(p.into()));
        }
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let mut f = o.open(&path).map_err(io_err)?;
        f.write_all(body.as_bytes()).map_err(io_err)?;
        Ok(path)
    }
}
