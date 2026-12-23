//! Forge project workspace: safe paths, source hashing, file drop / add,
//! per-file change records with comments, and packaging.
//!
//! Everything a bot writes is untrusted: paths are checked for absolute
//! form, `..`, symlinks and control, bidi or zero-width characters.

use std::path::{Path, PathBuf};

/// Largest file Forge copies in or accepts from the model.
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Largest source tree hashed / listed.
pub const MAX_TREE_FILES: usize = 5000;

/// Why a path or file was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

/// Control, bidi override / isolate, or zero-width characters, which can
/// disguise a path or command shown on a card.
pub fn hidden_char(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// Text as shown on a card: hidden characters written out as `\\u{..}`.
pub fn show_safe(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if hidden_char(c) {
            o.push_str(&format!("\\u{{{:04X}}}", c as u32));
        } else {
            o.push(c);
        }
    }
    o
}

/// Checks a project-relative path from untrusted input and returns it
/// normalised with `/` separators.
pub fn safe_rel_path(rel: &str) -> Result<String, Refused> {
    let bad = |why: &str| Err(Refused(format!("refused path {:?}: {why}", show_safe(rel))));
    if rel.is_empty() {
        return bad("empty");
    }
    if rel.len() > 512 {
        return bad("too long");
    }
    if rel.chars().any(hidden_char) {
        return bad("control, bidi or zero-width character");
    }
    if rel.starts_with('/') || rel.starts_with('\\') {
        return bad("absolute path");
    }
    let b = rel.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        return bad("absolute path");
    }
    let mut parts = Vec::new();
    for part in rel.split(['/', '\\']) {
        if part.is_empty() {
            return bad("empty path part");
        }
        if part == "." {
            continue;
        }
        if part == ".." {
            return bad("`..`");
        }
        if part.eq_ignore_ascii_case(".git") || part == ".forge" || part == "target" {
            return bad("reserved folder");
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return bad("empty");
    }
    Ok(parts.join("/"))
}

/// Checks a command (argv) before it is shown on a card.
pub fn check_command(argv: &[String]) -> Result<(), Refused> {
    if argv.is_empty() {
        return Err(Refused("empty command".into()));
    }
    for a in argv {
        if a.chars().any(hidden_char) {
            return Err(Refused(format!(
                "refused command: hidden character in {:?}",
                show_safe(a)
            )));
        }
    }
    Ok(())
}

fn is_link(p: &Path) -> bool {
    std::fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Joins a checked relative path under `root`, refusing if the root or
/// any existing component on the way is a symlink.
pub fn resolve_inside(root: &Path, rel: &str) -> Result<PathBuf, Refused> {
    let rel = safe_rel_path(rel)?;
    if is_link(root) {
        return Err(Refused(format!("{} is a symlink", root.display())));
    }
    let mut p = root.to_path_buf();
    for part in rel.split('/') {
        p.push(part);
        if is_link(&p) {
            return Err(Refused(format!(
                "refused: {} is a symlink",
                show_safe(&rel)
            )));
        }
    }
    Ok(p)
}

/// Project name: letters, digits, `-` and `_`, 1 to 64 chars.
pub fn check_project_name(name: &str) -> Result<(), Refused> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(Refused(
            "project names use only letters, digits, - and _ (1 to 64)".into(),
        ))
    }
}

/// All regular files under `root` (relative, sorted), skipping `target/`,
/// `package/` and `.forge/`. A symlink anywhere is refused.
pub fn source_files(root: &Path) -> Result<Vec<String>, Refused> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), Refused> {
        let rd = std::fs::read_dir(dir).map_err(|e| Refused(format!("{}: {e}", dir.display())))?;
        for e in rd.flatten() {
            let p = e.path();
            let rel = p
                .strip_prefix(root)
                .map_err(|_| Refused("outside project".into()))?
                .to_string_lossy()
                .replace('\\', "/");
            let meta = std::fs::symlink_metadata(&p).map_err(|e| Refused(e.to_string()))?;
            if meta.file_type().is_symlink() {
                return Err(Refused(format!("symlink in project: {}", show_safe(&rel))));
            }
            if meta.is_dir() {
                if matches!(rel.as_str(), "target" | "package" | ".forge" | ".git") {
                    continue;
                }
                walk(root, &p, out)?;
            } else {
                out.push(rel);
            }
            if out.len() > MAX_TREE_FILES {
                return Err(Refused("too many files in the project".into()));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    if root.exists() {
        walk(root, root, &mut out)?;
    }
    out.sort();
    Ok(out)
}

/// SHA-256 hex of the project's source files (names and contents). Any
/// change, including a fix attempt, changes it, so an approval goes stale.
pub fn source_hash(root: &Path) -> Result<String, Refused> {
    let mut h = Sha256::new();
    for rel in source_files(root)? {
        let data = std::fs::read(root.join(&rel)).map_err(|e| Refused(format!("{rel}: {e}")))?;
        h.update(rel.as_bytes());
        h.update(&[0]);
        h.update(&(data.len() as u64).to_le_bytes());
        h.update(&data);
    }
    Ok(hex(&h.finish()))
}

/// One recorded change to a file, shown beside the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub file: String,
    pub before: String,
    pub after: String,
    /// Why the change was made (from the model or Forge).
    pub comment: String,
    /// Ko's own note on this file, added to the next fix prompt.
    pub note: String,
}

/// A simple line diff (`-` removed, `+` added), for display beside the code.
pub fn line_diff(before: &str, after: &str) -> String {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    let (n, m) = (a.len(), b.len());
    if n > 2000 || m > 2000 {
        return format!("(file too large for a diff: {n} -> {m} lines)\n");
    }
    let w = m + 1;
    let mut t = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * w + j] = if a[i] == b[j] {
                t[(i + 1) * w + j + 1] + 1
            } else {
                t[(i + 1) * w + j].max(t[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut o = String::new();
    while i < n && j < m {
        if a[i] == b[j] {
            o.push_str(&format!("  {}\n", a[i]));
            i += 1;
            j += 1;
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            o.push_str(&format!("- {}\n", a[i]));
            i += 1;
        } else {
            o.push_str(&format!("+ {}\n", b[j]));
            j += 1;
        }
    }
    for l in &a[i..] {
        o.push_str(&format!("- {l}\n"));
    }
    for l in &b[j..] {
        o.push_str(&format!("+ {l}\n"));
    }
    o
}

/// Writes `content` to a checked path inside the project and returns the
/// change record. Creates parent folders (never through symlinks).
pub fn write_project_file(
    root: &Path,
    rel: &str,
    content: &str,
    comment: &str,
) -> Result<Change, Refused> {
    if content.len() as u64 > MAX_FILE_BYTES {
        return Err(Refused(format!("{rel}: file too large")));
    }
    let rel = safe_rel_path(rel)?;
    let path = resolve_inside(root, &rel)?;
    let before = match std::fs::read(&path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(_) => String::new(),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Refused(e.to_string()))?;
    }
    let path = resolve_inside(root, &rel)?;
    std::fs::write(&path, content.as_bytes()).map_err(|e| Refused(format!("{rel}: {e}")))?;
    Ok(Change {
        file: rel,
        before,
        after: content.to_string(),
        comment: comment.to_string(),
        note: String::new(),
    })
}

/// Result of copying files in.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    pub copied: Vec<String>,
    pub refused: Vec<String>,
    /// Files that exist already and need a click to overwrite:
    /// (source, destination relative path).
    pub needs_overwrite: Vec<(PathBuf, String)>,
}

/// Copies dropped or picked files into `subdir` of the project. Originals
/// are only read, never moved or deleted. Refuses symlinks (source or
/// destination), folders, oversize files and unsafe names. An existing
/// destination is not overwritten unless `overwrite_ok` says so (set only
/// after a click); otherwise it is reported in `needs_overwrite`.
pub fn import_files(
    root: &Path,
    subdir: &str,
    files: &[PathBuf],
    overwrite_ok: &dyn Fn(&str) -> bool,
) -> ImportReport {
    let mut rep = ImportReport::default();
    for src in files {
        let meta = match std::fs::symlink_metadata(src) {
            Ok(m) => m,
            Err(e) => {
                rep.refused.push(format!("{}: {e}", src.display()));
                continue;
            }
        };
        if meta.file_type().is_symlink() {
            rep.refused
                .push(format!("{}: symlink; not copied", src.display()));
            continue;
        }
        if !meta.is_file() {
            rep.refused
                .push(format!("{}: not a regular file", src.display()));
            continue;
        }
        if meta.len() > MAX_FILE_BYTES {
            rep.refused
                .push(format!("{}: larger than 2 MiB", src.display()));
            continue;
        }
        let name = match src.file_name() {
            Some(n) => n.to_string_lossy().into_owned(),
            None => {
                rep.refused.push(format!("{}: no file name", src.display()));
                continue;
            }
        };
        let rel = if subdir.is_empty() {
            name
        } else {
            format!("{subdir}/{name}")
        };
        let rel = match safe_rel_path(&rel) {
            Ok(r) => r,
            Err(e) => {
                rep.refused.push(e.0);
                continue;
            }
        };
        let dst = match resolve_inside(root, &rel) {
            Ok(d) => d,
            Err(e) => {
                rep.refused.push(e.0);
                continue;
            }
        };
        if dst.exists() && !overwrite_ok(&rel) {
            rep.needs_overwrite.push((src.clone(), rel));
            continue;
        }
        if let Some(p) = dst.parent() {
            if let Err(e) = std::fs::create_dir_all(p) {
                rep.refused.push(format!("{rel}: {e}"));
                continue;
            }
        }
        let dst = match resolve_inside(root, &rel) {
            Ok(d) => d,
            Err(e) => {
                rep.refused.push(e.0);
                continue;
            }
        };
        match std::fs::copy(src, &dst) {
            Ok(_) => rep.copied.push(rel),
            Err(e) => rep.refused.push(format!("{rel}: {e}")),
        }
    }
    rep
}

/// Packages the built binary into `package/<name>/` inside the project,
/// with `FILES.txt` listing every packaged file. Nothing is installed.
pub fn package(root: &Path, name: &str) -> Result<PathBuf, Refused> {
    check_project_name(name)?;
    let bin_name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let bin = ["target/debug/", "target/release/"]
        .iter()
        .map(|d| root.join(format!("{d}{bin_name}")))
        .find(|p| p.is_file())
        .ok_or_else(|| Refused("no built binary found; build first".into()))?;
    if is_link(&bin) {
        return Err(Refused("the binary is a symlink".into()));
    }
    std::fs::create_dir_all(root.join("package")).map_err(|e| Refused(e.to_string()))?;
    let out = resolve_inside(root, &format!("package/{name}"))?;
    std::fs::create_dir_all(&out).map_err(|e| Refused(e.to_string()))?;
    std::fs::copy(&bin, out.join(&bin_name)).map_err(|e| Refused(e.to_string()))?;
    let mut list = vec![bin_name];
    for extra in ["README.md", "LICENSE"] {
        let p = root.join(extra);
        if p.is_file() && !is_link(&p) {
            std::fs::copy(&p, out.join(extra)).map_err(|e| Refused(e.to_string()))?;
            list.push(extra.to_string());
        }
    }
    list.push("FILES.txt".into());
    list.sort();
    std::fs::write(out.join("FILES.txt"), format!("{}\n", list.join("\n")))
        .map_err(|e| Refused(e.to_string()))?;
    Ok(out)
}

fn hex(b: &[u8]) -> String {
    b.iter().fold(String::new(), |mut o, x| {
        use std::fmt::Write as _;
        let _ = write!(o, "{x:02x}");
        o
    })
}

/// SHA-256 of an argv (length-prefixed parts), for binding approvals.
pub fn argv_hash(argv: &[String]) -> String {
    let mut h = Sha256::new();
    for a in argv {
        h.update(&(a.len() as u64).to_le_bytes());
        h.update(a.as_bytes());
    }
    hex(&h.finish())
}

/// Minimal SHA-256 (no extra dependency).
pub struct Sha256 {
    state: [u32; 8],
    buf: Vec<u8>,
    len: u64,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: Vec::new(),
            len: 0,
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.len = self.len.wrapping_add(data.len() as u64);
        self.buf.extend_from_slice(data);
        while self.buf.len() >= 64 {
            let block: Vec<u8> = self.buf.drain(..64).collect();
            self.compress(&block);
        }
    }

    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.len.wrapping_mul(8);
        self.buf.push(0x80);
        while self.buf.len() % 64 != 56 {
            self.buf.push(0);
        }
        self.buf.extend_from_slice(&bits.to_be_bytes());
        let blocks = std::mem::take(&mut self.buf);
        for b in blocks.chunks(64) {
            self.compress(b);
        }
        let mut out = [0u8; 32];
        for (i, wd) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&wd.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, b: &[u8]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut bb, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & bb) ^ (a & c) ^ (bb & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = bb;
            bb = a;
            a = t1.wrapping_add(t2);
        }
        for (s, v) in self.state.iter_mut().zip([a, bb, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}
