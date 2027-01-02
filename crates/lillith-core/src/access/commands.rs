//! CLI commands for finishing tasks: a conservative classifier, a runner with
//! a timeout and captured output, and the command log.
//!
//! [`classify`] sorts a command line into:
//! - [`CommandClass::Safe`]: every part is a known read-only command (ls, cat,
//!   grep, du, df, `pacman -Q`, `git status`, …) with no redirection or
//!   substitution. Runs straight away.
//! - [`CommandClass::NeedsApproval`]: anything else (writes, installs, config
//!   changes, `sudo`/`pkexec`, `kill`, `>` redirection, `$(…)`, unknown
//!   programs, scripts). Shown on an approval card with the exact command.
//! - [`CommandClass::Removal`]: deletes files (`rm`, `rmdir`, `shred`,
//!   `unlink`, `find -delete`, …). Never run as a command; deletion goes
//!   through the delete Soul Contract with a full file listing.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How a command line may run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandClass {
    /// Read-only: runs without asking.
    Safe,
    /// Needs an explicit Yes on a card showing the exact command (the reason).
    NeedsApproval(String),
    /// Deletes files: refused as a command (use the delete contract).
    Removal(String),
}

impl CommandClass {
    pub fn is_safe(&self) -> bool {
        matches!(self, CommandClass::Safe)
    }
}

/// Read-only programs (any arguments, subject to the per-program checks below).
const SAFE: &[&str] = &[
    "ls",
    "cat",
    "head",
    "tail",
    "wc",
    "grep",
    "egrep",
    "fgrep",
    "rg",
    "fd",
    "find",
    "du",
    "df",
    "file",
    "stat",
    "which",
    "whereis",
    "uname",
    "date",
    "uptime",
    "free",
    "ps",
    "pgrep",
    "lsblk",
    "findmnt",
    "id",
    "whoami",
    "hostname",
    "pwd",
    "echo",
    "printf",
    "sort",
    "uniq",
    "cut",
    "tr",
    "nl",
    "tree",
    "md5sum",
    "sha1sum",
    "sha256sum",
    "basename",
    "dirname",
    "realpath",
    "readlink",
    "lscpu",
    "lspci",
    "lsusb",
    "nproc",
    "sensors",
    "ffprobe",
    "pdfinfo",
    "identify",
    "exiftool",
    "mediainfo",
    "less",
    "column",
    "diff",
    "cmp",
    "jq",
    "true",
    "false",
    "test",
    "locale",
    "xdg-user-dir",
    "fc-list",
    "glxinfo",
    "vainfo",
    "inxi",
    "fastfetch",
    "neofetch",
    "awk",
    "seq",
];

/// Programs that delete files.
const REMOVERS: &[&str] = &[
    "rm",
    "rmdir",
    "unlink",
    "shred",
    "srm",
    "wipe",
    "trash",
    "trash-put",
    "trash-rm",
    "trash-empty",
    "gio",
];

/// Wrappers whose next word is the real program.
pub(crate) const WRAPPERS: &[&str] = &[
    "sudo",
    "doas",
    "pkexec",
    "su",
    "env",
    "nice",
    "nohup",
    "timeout",
    "command",
    "exec",
    "xargs",
    "busybox",
    "stdbuf",
    "ionice",
    "time",
    "run0",
    "flatpak-spawn",
];

/// Splits on `|`, `||`, `&&`, `;`, `&` and newlines (outside quotes). Returns
/// `None` if quoting is unbalanced.
pub(crate) fn segments(cmd: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut sq, mut dq) = (false, false);
    let mut it = cmd.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\'' if !dq => {
                sq = !sq;
                cur.push(c);
            }
            '"' if !sq => {
                dq = !dq;
                cur.push(c);
            }
            '\\' if !sq => {
                cur.push(c);
                if let Some(n) = it.next() {
                    cur.push(n);
                }
            }
            '|' | '&' | ';' | '\n' if !sq && !dq => {
                if matches!(it.peek(), Some('|') | Some('&')) && c != ';' && c != '\n' {
                    it.next();
                }
                out.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    if sq || dq {
        return None;
    }
    out.push(cur);
    Some(
        out.into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
    )
}

/// Shell words of the first command in `cmd` (quotes removed).
pub fn split_words(cmd: &str) -> Vec<String> {
    match segments(cmd) {
        Some(segs) => segs.first().map(|s| words(s)).unwrap_or_default(),
        None => words(cmd),
    }
}

/// Shell words of one segment (quotes removed).
pub(crate) fn words(seg: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut sq, mut dq, mut have) = (false, false, false);
    let mut it = seg.chars();
    while let Some(c) = it.next() {
        match c {
            '\'' if !dq => {
                sq = !sq;
                have = true;
            }
            '"' if !sq => {
                dq = !dq;
                have = true;
            }
            '\\' if !sq => {
                if let Some(n) = it.next() {
                    cur.push(n);
                    have = true;
                }
            }
            c if c.is_whitespace() && !sq && !dq => {
                if have {
                    out.push(std::mem::take(&mut cur));
                    have = false;
                }
            }
            c => {
                cur.push(c);
                have = true;
            }
        }
    }
    if have {
        out.push(cur);
    }
    out
}

pub(crate) fn prog_name(w: &str) -> String {
    Path::new(w)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| w.to_string())
}

/// Classifies `cmd`. `deny` are folders that make a command need approval when
/// any argument points into them (secrets dirs).
pub fn classify(cmd: &str, deny: &[PathBuf]) -> CommandClass {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return CommandClass::NeedsApproval("empty command".into());
    }
    let Some(segs) = segments(cmd) else {
        return CommandClass::NeedsApproval("unbalanced quotes".into());
    };
    // Removal anywhere wins: it is never a command.
    for seg in &segs {
        let w = words(seg);
        if let Some(r) = removal_in(&w) {
            return CommandClass::Removal(r);
        }
    }
    if cmd.contains("$(") || cmd.contains('`') || cmd.contains("<(") || cmd.contains(">(") {
        return CommandClass::NeedsApproval("uses command substitution".into());
    }
    let mut reasons: Vec<String> = Vec::new();
    for seg in &segs {
        let quiet = seg
            .replace("2>/dev/null", "")
            .replace("&>/dev/null", "")
            .replace(">/dev/null", "")
            .replace("2>&1", "");
        if quiet.contains('>') {
            reasons.push("redirects output into a file (could overwrite)".into());
        }
        let w = words(seg);
        let Some(first) = w.first() else { continue };
        let p = prog_name(first);
        if first.contains('=') && !first.starts_with('-') {
            reasons.push(format!("sets environment variable {first}"));
            continue;
        }
        if ["sudo", "doas", "pkexec", "su", "run0"].contains(&p.as_str()) {
            reasons.push(format!("uses {p} (root rights)"));
            continue;
        }
        if ["kill", "pkill", "killall", "xkill"].contains(&p.as_str()) {
            reasons.push(format!("{p} stops processes"));
            continue;
        }
        if p.starts_with("mkfs")
            || ["dd", "wipefs", "fdisk", "parted", "sfdisk", "mkswap"].contains(&p.as_str())
        {
            reasons.push(format!("{p} can format or overwrite a disk"));
            continue;
        }
        if [
            "systemctl",
            "chmod",
            "chown",
            "chgrp",
            "usermod",
            "passwd",
            "mount",
            "umount",
            "modprobe",
            "sysctl",
            "grub-mkconfig",
            "mkinitcpio",
            "update-grub",
        ]
        .contains(&p.as_str())
        {
            reasons.push(format!("{p} changes system configuration"));
            continue;
        }
        if let Some(r) = unsafe_args(&p, &w[1..]) {
            reasons.push(r);
            continue;
        }
        if !is_safe_program(&p, &w[1..]) {
            reasons.push(format!("{p} may change things"));
            continue;
        }
        for a in &w[1..] {
            if touches_deny(a, deny) {
                reasons.push(format!("reads a protected folder ({a})"));
            }
        }
    }
    if reasons.is_empty() {
        CommandClass::Safe
    } else {
        reasons.dedup();
        CommandClass::NeedsApproval(reasons.join("; "))
    }
}

/// Best-effort denylist for file-removing commands. This is NOT a standalone
/// security boundary (arbitrary code in a script or build step can still unlink
/// files); sandboxed execution ([`run_captured_sandboxed`]) is the real
/// filesystem and network boundary for swarm batches.
fn removal_in(w: &[String]) -> Option<String> {
    let mut i = 0;
    while i < w.len() {
        let p = prog_name(&w[i]);
        if REMOVERS.contains(&p.as_str()) {
            if p == "gio" && !w.get(i + 1).is_some_and(|s| s == "trash" || s == "remove") {
                return None;
            }
            return Some(format!(
                "`{p}` deletes files — ask me to delete instead so you can sign the list"
            ));
        }
        if p == "find" {
            if w[i + 1..].iter().any(|a| a == "-delete") {
                return Some("`find -delete` deletes files — ask me to delete instead".into());
            }
            for (k, arg) in w[i + 1..].iter().enumerate() {
                if matches!(arg.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir") {
                    if let Some(sub) = w.get(i + 1 + k + 1..) {
                        if let Some(r) = removal_in(sub) {
                            return Some(r);
                        }
                    }
                }
            }
        }
        if (p == "git" && w.get(i + 1).is_some_and(|s| s == "clean"))
            || (p == "rsync"
                && w.iter()
                    .any(|a| a.starts_with("--delete") || a == "--remove-source-files"))
        {
            return Some(format!(
                "`{p}` would delete files — ask me to delete instead"
            ));
        }
        if WRAPPERS.contains(&p.as_str()) {
            // Skip the wrapper's own options / VAR=val, look at what it runs.
            i += 1;
            while i < w.len()
                && (w[i].starts_with('-') || w[i].contains('=') || w[i].parse::<f64>().is_ok())
            {
                i += 1;
            }
            continue;
        }
        if ["sh", "bash", "zsh", "fish", "dash"].contains(&p.as_str()) {
            if let Some(pos) = w[i + 1..]
                .iter()
                .position(|a| {
                    a == "-c"
                        || (a.starts_with('-')
                            && !a.starts_with("--")
                            && a[1..].chars().all(|c| c.is_ascii_alphabetic())
                            && a[1..].contains('c'))
                })
                .map(|p| i + 1 + p)
            {
                if let Some(inner) = w.get(pos + 1) {
                    if let CommandClass::Removal(r) = classify(inner, &[]) {
                        return Some(r);
                    }
                }
            }
        }
        return None;
    }
    None
}

fn unsafe_args(p: &str, args: &[String]) -> Option<String> {
    match p {
        "find" => args
            .iter()
            .find(|a| {
                [
                    "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls",
                ]
                .contains(&a.as_str())
            })
            .map(|a| format!("find {a} runs or writes")),
        "awk"
            if args
                .iter()
                .any(|a| a.contains("system") || a.contains('>') || a.contains('|')) =>
        {
            Some("awk script may run commands or write".into())
        }
        "sort" if args.iter().any(|a| a == "-o" || a.starts_with("--output")) => {
            Some("sort -o writes a file".into())
        }
        "fd" if args
            .iter()
            .any(|a| a == "-x" || a == "-X" || a.starts_with("--exec")) =>
        {
            Some("fd --exec runs commands".into())
        }
        "less"
            if args
                .iter()
                .any(|a| a.starts_with("-o") || a.starts_with("--log-file")) =>
        {
            Some("less -o writes a file".into())
        }
        _ => None,
    }
}

fn is_safe_program(p: &str, args: &[String]) -> bool {
    if SAFE.contains(&p) {
        return true;
    }
    let first = args.first().map(String::as_str).unwrap_or("");
    match p {
        "pacman" => {
            (first.starts_with("-Q")
                || first == "-Ss"
                || first == "-Si"
                || first == "-Fl"
                || first == "-Fs")
                && !first.contains('y')
                && !first.contains('u')
        }
        "paru" | "yay" => first == "-Ss" || first == "-Si" || first.starts_with("-Q"),
        "git" => [
            "status",
            "log",
            "diff",
            "show",
            "blame",
            "ls-files",
            "rev-parse",
        ]
        .contains(&first),
        "flatpak" => ["list", "info", "search"].contains(&first),
        "systemctl" => false,
        "xdg-mime" => first == "query",
        "kreadconfig5" | "kreadconfig6" => true,
        "journalctl" => !args
            .iter()
            .any(|a| a.starts_with("--vacuum") || a == "--rotate" || a.starts_with("--flush")),
        "ip" => ["a", "addr", "route", "r", "link", "-br"].contains(&first) && args.len() <= 3,
        "command" => first == "-v",
        "type" => true,
        _ => false,
    }
}

fn touches_deny(arg: &str, deny: &[PathBuf]) -> bool {
    if !(arg.starts_with('/') || arg.starts_with('~') || arg.contains("..") || arg.starts_with('.'))
    {
        return false;
    }
    let p = super::normalize(Path::new(arg));
    deny.iter().any(|d| p.starts_with(d))
}

/// Runs `cmd` through `sh -c` in `cwd` (home if `None`), with no stdin, a
/// `timeout` and output capped at `cap` bytes. Returns the combined output and
/// an `[exit N]` line (`[timed out after Ns]` if it was stopped).
/// Optional caller-owned cancellation probe (e.g. a swarm `Cancel` token).
pub type CancelProbe<'a> = &'a dyn Fn() -> bool;

/// Environment variables preserved for sandboxed swarm commands. Everything
/// else (`SSH_AUTH_SOCK`, `DBUS_SESSION_BUS_ADDRESS`, API keys, tokens, etc.)
/// is scrubbed via `env_clear()`.
pub const SANDBOX_ENV_ALLOWLIST: &[&str] = &["PATH", "LANG", "LC_ALL", "LC_CTYPE", "TERM", "TZ"];

pub fn run_captured(
    cmd: &str,
    cwd: Option<&Path>,
    timeout: Duration,
    cap: usize,
) -> std::io::Result<String> {
    let mut c = crate::proc::command("sh");
    c.arg("-c").arg(cmd);
    if let Some(d) = cwd.map(Path::to_path_buf).or_else(super::home) {
        if d.is_dir() {
            c.current_dir(d);
        }
    }
    run_child(c, timeout, cap)
}

/// True for PATH entries inside a user's home folder (`/home/<name>/...`,
/// `/Users/<name>/...`, `/root/...`), which would show the user name to the
/// sandboxed command (for example through `/proc/1/environ`).
#[cfg(target_os = "linux")]
fn under_user_home(seg: &str) -> bool {
    let p = Path::new(seg);
    for base in ["/home", "/Users", "/root"] {
        if let Ok(rest) = p.strip_prefix(base) {
            if base == "/root" || rest.components().next().is_some() {
                return true;
            }
        }
    }
    false
}

/// Neutral files and hidden folders that keep the host's identity out of the
/// swarm sandbox. Data for the neutral files travels through pipes
/// (`--ro-bind-data`), so no temp files are written.
#[cfg(target_os = "linux")]
struct IdentityMask {
    /// (read end of a pipe holding the content, destination path)
    files: Vec<(std::os::fd::OwnedFd, PathBuf)>,
    /// Folders hidden with an empty tmpfs.
    hidden_dirs: Vec<PathBuf>,
    /// Files hidden with `/dev/null`.
    nulled_files: Vec<PathBuf>,
}

#[cfg(target_os = "linux")]
fn pipe_with(content: &[u8]) -> std::io::Result<std::os::fd::OwnedFd> {
    use std::io::Write;
    use std::os::fd::{FromRawFd, OwnedFd};
    let mut fds = [0 as libc::c_int; 2];
    // SAFETY: fds is a valid array of two ints.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: both descriptors are freshly created and owned here.
    let (r, w) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    let mut w = std::fs::File::from(w);
    w.write_all(content)?;
    Ok(r)
}

/// Neutral numeric user and group ID mapped inside the sandbox user namespace
/// (`--unshare-user --uid 1000 --gid 1000`) so the host's real numeric UID/GID
/// is never exposed to sandboxed workers.
#[cfg(target_os = "linux")]
const SANDBOX_UID: u32 = 1000;
#[cfg(target_os = "linux")]
const SANDBOX_GID: u32 = 1000;

/// The folder to cover with an empty tmpfs for `path`: the path itself, or
/// the folder a symlink resolves to (for example `/home` -> `/var/home`).
/// `Ok(None)` when the path does not exist or is a dangling symlink (nothing
/// exists to hide). Still fails closed (returns `Err`) on other errors such as
/// symlink loops, permission errors, or targets that would hide `/` or a
/// system folder needed to run commands.
#[cfg(target_os = "linux")]
fn hidden_dir_target(path: &Path) -> std::io::Result<Option<PathBuf>> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(std::io::Error::new(
                e.kind(),
                format!("cannot inspect {} ({e})", path.display()),
            ));
        }
    };
    let target = if meta.file_type().is_symlink() {
        match std::fs::canonicalize(path) {
            Ok(p) => p,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(std::io::Error::new(
                    e.kind(),
                    format!("cannot resolve {} ({e})", path.display()),
                ));
            }
        }
    } else if meta.is_dir() {
        path.to_path_buf()
    } else {
        return Ok(None);
    };
    if !target.is_dir() {
        return Ok(None);
    }
    const NEEDED: &[&str] = &[
        "/", "/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc", "/proc", "/dev", "/tmp", "/var",
        "/opt", "/nix",
    ];
    if NEEDED.iter().any(|n| target == Path::new(n)) {
        return Err(std::io::Error::other(format!(
            "{} resolves to {}, which is needed to run commands",
            path.display(),
            target.display()
        )));
    }
    Ok(Some(target))
}

/// Where a bind mount for `path` must land: the path itself, or, when it is a
/// symlink (for example `/var/lib/dbus/machine-id`), the file it resolves to.
/// `None` when the path or its target does not exist.
#[cfg(target_os = "linux")]
fn bind_target(path: &Path) -> Option<PathBuf> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        let real = std::fs::canonicalize(path).ok()?;
        return real.is_file().then_some(real);
    }
    meta.is_file().then_some(path.to_path_buf())
}

#[cfg(target_os = "linux")]
fn identity_mask() -> std::io::Result<IdentityMask> {
    let mut m = IdentityMask {
        files: Vec::new(),
        hidden_dirs: Vec::new(),
        nulled_files: Vec::new(),
    };
    let mut pending: Vec<(PathBuf, String)> = Vec::new();
    let mut add = |dest: PathBuf, content: String| {
        if !pending.iter().any(|(d, _)| *d == dest) {
            pending.push((dest, content));
        }
    };
    for p in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
        if let Some(t) = bind_target(Path::new(p)) {
            add(t, "00000000000000000000000000000000\n".into());
        }
    }
    if let Some(t) = bind_target(Path::new("/etc/hostname")) {
        add(t, "worker\n".into());
    }
    // Always neutral: matching the hostname is unreliable (case differences,
    // non-UTF-8 content), and nothing in the offline sandbox needs host entries.
    if let Some(t) = bind_target(Path::new("/etc/hosts")) {
        add(
            t,
            "127.0.0.1 localhost
::1 localhost
127.0.1.1 worker
"
            .into(),
        );
    }
    if let Some(t) = bind_target(Path::new("/etc/passwd")) {
        let s = format!(
            "root:x:0:0:root:/root:/bin/sh\nworker:x:{SANDBOX_UID}:{SANDBOX_GID}:worker:/tmp/sandbox:/bin/sh\nnobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin\n"
        );
        add(t, s);
    }
    if let Some(t) = bind_target(Path::new("/etc/group")) {
        let s = format!("root:x:0:\nworker:x:{SANDBOX_GID}:\nnogroup:x:65534:\n");
        add(t, s);
    }
    for (dest, content) in pending {
        m.files.push((pipe_with(content.as_bytes())?, dest));
    }
    // Keep every neutral-file pipe at descriptor 64 or higher, clear of the
    // low numbers std uses for its exec-error pipe. Still close-on-exec here;
    // only the child clears that, just before exec.
    use std::os::fd::AsRawFd as _;
    for (fd, _) in m.files.iter_mut() {
        if fd.as_raw_fd() < 64 {
            use std::os::fd::FromRawFd;
            // SAFETY: fd is an open descriptor owned by m.
            let h = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 64) };
            if h < 0 {
                return Err(std::io::Error::last_os_error());
            }
            // SAFETY: h is a fresh descriptor owned by nobody else.
            *fd = unsafe { std::os::fd::OwnedFd::from_raw_fd(h) };
        }
    }
    for d in [
        "/sys",
        "/var/log",
        "/mnt",
        "/media",
        "/srv",
        "/home",
        "/root",
        "/etc/NetworkManager",
        // File names here can be the user's name (sudo rules per user).
        "/etc/sudoers.d",
        // Host keys and their comments (often user@host); no network in here.
        "/etc/ssh",
        // Per-user account metadata, avatars, mailboxes, crontabs and backups.
        "/var/lib/AccountsService",
        "/var/mail",
        "/var/spool/mail",
        "/var/spool/cron",
        "/var/backups",
        // VPN configurations (no network inside sandbox).
        "/etc/wireguard",
        "/etc/openvpn",
    ] {
        if let Some(t) = hidden_dir_target(Path::new(d))? {
            if !m.hidden_dirs.contains(&t) {
                m.hidden_dirs.push(t);
            }
        }
    }
    for f in [
        "/proc/sys/kernel/random/boot_id",
        "/proc/sys/kernel/random/uuid",
        "/proc/cmdline",
    ] {
        if Path::new(f).exists() {
            m.nulled_files.push(PathBuf::from(f));
        }
    }
    // Backup account files, subordinate-id files, disk/LUKS UUID tables,
    // DNS search domains and host metadata files workers do not need offline.
    for f in [
        "/etc/subuid",
        "/etc/subgid",
        "/etc/passwd-",
        "/etc/group-",
        "/etc/shadow-",
        "/etc/gshadow-",
        "/etc/fstab",
        "/etc/crypttab",
        "/etc/resolv.conf",
        "/etc/mailname",
        "/etc/machine-info",
    ] {
        if let Some(t) = bind_target(Path::new(f)) {
            if !m.nulled_files.contains(&t) {
                m.nulled_files.push(t);
            }
        }
    }
    Ok(m)
}

/// Runs `cmd` confined inside `sandbox_dir` using Linux bubblewrap (`bwrap`):
/// - root filesystem read-only (`--ro-bind / /`), sensitive user secret dirs
///   hidden (`~/.ssh`, `~/.gnupg`, `~/.aws`, `~/.config/lillith`)
/// - only `sandbox_dir` writable (`--bind`) plus a private `/tmp` (`--tmpfs`)
/// - network namespace unshared (`--unshare-net`, no external or host loopback)
/// - environment cleared and repopulated strictly from [`SANDBOX_ENV_ALLOWLIST`]
///   with `HOME=sandbox_dir` and `TMPDIR=/tmp`
/// - honours both the process-wide kill switch and `cancel` (re-checked before
///   and immediately after spawn).
///
/// Fails closed if `bwrap` is not available; never falls back to unsandboxed `sh`.
#[cfg(target_os = "linux")]
pub fn run_captured_sandboxed(
    cmd: &str,
    sandbox_dir: &Path,
    timeout: Duration,
    cap: usize,
    cancel: Option<CancelProbe<'_>>,
) -> std::io::Result<String> {
    let bwrap = if Path::new("/usr/bin/bwrap").is_file() {
        "/usr/bin/bwrap"
    } else {
        "bwrap"
    };
    run_captured_sandboxed_with_bwrap(bwrap, cmd, sandbox_dir, timeout, cap, cancel)
}

/// Like [`run_captured_sandboxed`] with an explicit `bwrap` binary path (also
/// used by tests to prove missing or failing `bwrap` refuses to run unsandboxed).
#[cfg(target_os = "linux")]
pub fn run_captured_sandboxed_with_bwrap(
    bwrap: &str,
    cmd: &str,
    sandbox_dir: &Path,
    timeout: Duration,
    cap: usize,
    cancel: Option<CancelProbe<'_>>,
) -> std::io::Result<String> {
    if !sandbox_dir.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "sandbox directory does not exist; refusing to run unsandboxed",
        ));
    }
    let sb = sandbox_dir.canonicalize()?;
    // Probe that bwrap actually starts before running the user command; if it
    // is missing or exits non-zero, refuse clearly (never fall back to plain sh).
    let probe = crate::proc::command(bwrap)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    match probe {
        Ok(st) if st.success() => {}
        Ok(st) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("bubblewrap ({bwrap}) failed to start (status {st}); refusing to run unsandboxed"),
            ));
        }
        Err(e) => {
            return Err(std::io::Error::new(
                e.kind(),
                format!("bubblewrap ({bwrap}) is unavailable ({e}); refusing to run unsandboxed"),
            ));
        }
    }

    let mut c = crate::proc::command(bwrap);
    // Root filesystem read-only; fresh /tmp, /var/tmp, /run, /workspace (if present)
    // and real $HOME hide X11, Wayland, D-Bus, PipeWire, voice sockets, SSH/GPG keys,
    // browser profiles, keyrings, Lillith config, bots.json, audit.log and other bots'
    // projects. The project itself is mounted at neutral `/sandbox`.
    c.args([
        "--ro-bind",
        "/",
        "/",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/tmp",
        "--tmpfs",
        "/run",
    ]);
    for hide in ["/var/tmp", "/workspace"] {
        let p = Path::new(hide);
        if p.is_dir() {
            c.arg("--tmpfs").arg(p);
        }
    }
    if let Some(home) = super::home() {
        if home.is_dir() {
            c.arg("--tmpfs").arg(&home);
        }
    }
    if let Some(xdg_rt) = std::env::var_os("XDG_RUNTIME_DIR") {
        let rt = PathBuf::from(xdg_rt);
        if rt.is_dir() && !rt.starts_with("/run") && !rt.starts_with("/tmp") {
            c.arg("--tmpfs").arg(&rt);
        }
    }
    // Hide host identity (interface MACs under /sys, logs, other homes, ...).
    // These come before the project bind below, so a project under /home stays
    // visible. Neutral files are passed through pipes (`--ro-bind-data`).
    let mask = identity_mask().map_err(|e| {
        std::io::Error::new(
            e.kind(),
            format!(
                "could not prepare the sandbox identity mask ({e}); refusing to run unsandboxed"
            ),
        )
    })?;
    for d in &mask.hidden_dirs {
        c.arg("--tmpfs").arg(d);
    }
    use std::os::fd::AsRawFd;
    let mut fd_map: Vec<i32> = Vec::new();
    // Pass each pipe at its own descriptor number (moved to 64 or higher in
    // `identity_mask`). No dup2, so no fixed target can overwrite another
    // descriptor such as std's exec-error pipe.
    for (fd, dest) in mask.files.iter() {
        let n = fd.as_raw_fd();
        fd_map.push(n);
        c.arg("--ro-bind-data").arg(n.to_string()).arg(dest);
    }
    // Mount project at neutral /sandbox (no real username in cwd/HOME).
    // Cap per-file write size inside the sandbox shell (32 MiB) to bound disk filling.
    let wrapped = format!("ulimit -f 65536 2>/dev/null; {cmd}");
    c.args(["--dir", "/tmp/sandbox", "--bind"])
        .arg(&sb)
        .arg("/tmp/sandbox")
        .arg("--unshare-user")
        .args([
            "--uid",
            &SANDBOX_UID.to_string(),
            "--gid",
            &SANDBOX_GID.to_string(),
        ])
        .arg("--unshare-uts")
        // Own process list with the shell as PID 1: commands cannot see or
        // signal host programs, and /proc/1/cmdline does not expose bwrap's
        // argv (which contains the host's real project path).
        .arg("--unshare-pid")
        .arg("--as-pid-1")
        .arg("--unshare-ipc")
        .args(["--hostname", "worker"])
        .arg("--unshare-net")
        .arg("--die-with-parent")
        .args(["--chdir", "/tmp/sandbox"]);
    // After /proc is mounted: hide boot_id, uuid and the kernel command line.
    for f in &mask.nulled_files {
        c.arg("--ro-bind").arg("/dev/null").arg(f);
    }
    c.args(["--", "/bin/sh", "-c", &wrapped]);

    // Only the neutral-file pipes reach bwrap; any other descriptor above 2
    // inherited by Lillith is marked close-on-exec in the child before exec.
    {
        use std::os::unix::process::CommandExt;
        let map = fd_map.clone();
        // SAFETY: only fcntl and close_range syscalls on descriptors; no allocation.
        unsafe {
            c.pre_exec(move || {
                let n = map.len();
                if n > 16 {
                    return Err(std::io::Error::from_raw_os_error(libc::EINVAL));
                }
                // The pipes stay at their own numbers (64 or higher), so nothing
                // is moved with dup2 and std's exec-error pipe cannot be
                // overwritten. Only this child clears close-on-exec, so a
                // concurrent spawn in another thread never inherits them.
                for fd in map.iter() {
                    if libc::fcntl(*fd, libc::F_SETFD, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                // Mark every other descriptor above 2 close-on-exec instead of
                // closing it: std's own exec-error pipe must stay open until
                // exec so a failed exec is still reported. Nothing above 2
                // except the neutral-file pipes reaches bwrap.
                const CLOSE_RANGE_CLOEXEC: libc::c_uint = 1 << 2;
                let mark = |from: libc::c_int, to: libc::c_uint| -> std::io::Result<()> {
                    if from as libc::c_uint > to {
                        return Ok(());
                    }
                    let rc = libc::syscall(
                        libc::SYS_close_range,
                        from as libc::c_uint,
                        to,
                        CLOSE_RANGE_CLOEXEC,
                    );
                    if rc == 0 {
                        return Ok(());
                    }
                    let err = std::io::Error::last_os_error();
                    if err.raw_os_error() != Some(libc::ENOSYS)
                        && err.raw_os_error() != Some(libc::EINVAL)
                    {
                        return Err(err);
                    }
                    // Kernel without close_range: set FD_CLOEXEC one by one.
                    let limit = if to == libc::c_uint::MAX {
                        let max = libc::sysconf(libc::_SC_OPEN_MAX);
                        if max <= 0 {
                            4096
                        } else {
                            max as libc::c_uint
                        }
                    } else {
                        to + 1
                    };
                    let mut fd = from as libc::c_uint;
                    while fd < limit {
                        let flags = libc::fcntl(fd as libc::c_int, libc::F_GETFD);
                        if flags >= 0
                            && libc::fcntl(
                                fd as libc::c_int,
                                libc::F_SETFD,
                                flags | libc::FD_CLOEXEC,
                            ) < 0
                        {
                            return Err(std::io::Error::last_os_error());
                        }
                        fd += 1;
                    }
                    Ok(())
                };
                let mut sorted = [0 as libc::c_int; 16];
                sorted[..n].copy_from_slice(&map[..n]);
                sorted[..n].sort_unstable();
                let mut start = 3 as libc::c_int;
                for t in sorted[..n].iter() {
                    if *t > start {
                        mark(start, (*t - 1) as libc::c_uint)?;
                    }
                    start = (*t + 1).max(start);
                }
                mark(start, libc::c_uint::MAX)?;
                Ok(())
            });
        }
    }
    let _keep_pipes_open = &mask;

    c.env_clear();
    for &key in SANDBOX_ENV_ALLOWLIST {
        if let Some(val) = std::env::var_os(key) {
            if key == "PATH" {
                let real_home = super::home()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let clean: Vec<&str> = val
                    .to_str()
                    .unwrap_or("/usr/local/bin:/usr/bin:/bin")
                    .split(':')
                    .filter(|seg| {
                        !seg.is_empty()
                            && (real_home.is_empty() || !seg.starts_with(&real_home))
                            && !under_user_home(seg)
                    })
                    .collect();
                c.env(
                    "PATH",
                    if clean.is_empty() {
                        "/usr/local/bin:/usr/bin:/bin".to_string()
                    } else {
                        clean.join(":")
                    },
                );
            } else {
                c.env(key, val);
            }
        }
    }
    if std::env::var_os("PATH").is_none() {
        c.env("PATH", "/usr/local/bin:/usr/bin:/bin");
    }
    c.env("USER", "worker");
    c.env("LOGNAME", "worker");
    c.env("HOSTNAME", "worker");
    c.env("HOME", "/tmp/sandbox");
    c.env("TMPDIR", "/tmp");

    run_child_cancellable(c, timeout, cap, cancel)
}

#[cfg(not(target_os = "linux"))]
pub fn run_captured_sandboxed(
    _cmd: &str,
    _sandbox_dir: &Path,
    _timeout: Duration,
    _cap: usize,
    _cancel: Option<CancelProbe<'_>>,
) -> std::io::Result<String> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "sandboxed command batches require Linux bubblewrap",
    ))
}

/// Like [`run_child`], plus an optional caller cancellation probe checked before
/// spawn, immediately after spawn, and on every poll tick.
pub fn run_child_cancellable(
    c: std::process::Command,
    timeout: Duration,
    cap: usize,
    cancel: Option<CancelProbe<'_>>,
) -> std::io::Result<String> {
    #[cfg(test)]
    let _gate = test_gate();
    run_child_impl(c, timeout, cap, None, cancel)
}

/// The last line of a command's output when a stop ([`super::kill_switch::stop_all`]:
/// Ctrl-C / SIGTERM / app shutdown) killed it. `soul_contract.rs` audits on
/// it; the safeword itself never kills commands.
pub const STOPPED_LINE: &str = "[stopped by Ctrl-C/shutdown]";
/// Put before the stop / timeout line when the process didn't exit within
/// [`STOP_REAP_DEADLINE`] after the kill (e.g. it runs elevated through
/// pkexec / an installer and our signal can't reach it).
pub const INCOMPLETE_LINE: &str = "[INCOMPLETE (unconfirmed): the process did not exit after the stop; it may still be running and may finish]";
/// How long a stop waits for the killed process to exit before reporting
/// [`INCOMPLETE_LINE`] (it never blocks until the process ends; QA H2).
pub const STOP_REAP_DEADLINE: Duration = Duration::from_secs(3);

/// Whether a command result says a stop (Ctrl-C / shutdown) killed it (audited as
/// `RESULT-STOPPED`, not `RESULT-OK`).
pub fn was_stopped(output: &str) -> bool {
    output.trim_end().ends_with(STOPPED_LINE)
}

/// Runs a prepared command with no stdin and captured stdout/stderr, a
/// `timeout` and output capped at `cap` bytes. The whole child tree is
/// killed on timeout or on a stop ([`super::kill_switch::stop_all`]:
/// Ctrl-C / SIGTERM / app shutdown; not the safeword). Returns the combined output plus an
/// `[exit N]` / `[timed out after Ns]` / `[stopped by Ctrl-C/shutdown]` line.
pub fn run_child(
    c: std::process::Command,
    timeout: Duration,
    cap: usize,
) -> std::io::Result<String> {
    // Tests that pull the safeword hold the write side, so other tests'
    // commands are never caught by it.
    #[cfg(test)]
    let _gate = test_gate();
    run_child_ungated(c, timeout, cap)
}

#[cfg(test)]
thread_local! {
    /// Test-only: this thread's runs skip the read side of the test gate, so
    /// a test that holds the write side (to pull a stop) can still run a
    /// command through the public entry points on a worker thread.
    pub(crate) static SKIP_TEST_GATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) fn test_gate() -> Option<std::sync::RwLockReadGuard<'static, ()>> {
    if SKIP_TEST_GATE.with(|c| c.get()) {
        return None;
    }
    Some(
        super::kill_switch::TEST_GATE
            .read()
            .unwrap_or_else(|e| e.into_inner()),
    )
}

/// A callback that gets each output line (stdout and stderr, in arrival
/// order, without the newline) while a command runs.
pub type LineSink<'a> = &'a mut dyn FnMut(&str);

/// [`run_child`] that also hands every output line to `sink` as it arrives
/// (the Build tab's live log). Same stop / timeout / kill-job handling and
/// result line; the returned text is the lines in arrival order, capped at
/// `cap` bytes.
pub fn run_child_streaming(
    c: std::process::Command,
    timeout: Duration,
    cap: usize,
    sink: LineSink<'_>,
) -> std::io::Result<String> {
    #[cfg(test)]
    let _gate = test_gate();
    run_child_impl(c, timeout, cap, Some(sink), None)
}

fn run_child_ungated(
    c: std::process::Command,
    timeout: Duration,
    cap: usize,
) -> std::io::Result<String> {
    run_child_impl(c, timeout, cap, None, None)
}

/// Reads `r` line by line, sending each line on `lines` and keeping a
/// `cap`-byte prefix (with newlines) as the capture.
fn drain_lines<R: Read>(r: R, cap: usize, lines: std::sync::mpsc::Sender<String>) -> CappedBuf {
    use std::io::BufRead;
    let mut b = CappedBuf::new(cap);
    let mut r = std::io::BufReader::new(r);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match r.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                b.push(&buf);
                let line = String::from_utf8_lossy(&buf);
                let _ = lines.send(line.trim_end_matches(['\n', '\r']).to_string());
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    b
}

/// Hands every line received so far to `sink` (no-op without one).
fn pump_lines(
    lines: &std::sync::mpsc::Receiver<String>,
    sink: &mut Option<LineSink<'_>>,
    streamed: &mut CappedBuf,
) {
    if let Some(f) = sink.as_mut() {
        while let Ok(l) = lines.try_recv() {
            f(&l);
            streamed.push(l.as_bytes());
            streamed.push(b"\n");
        }
    }
}

fn run_child_impl(
    mut c: std::process::Command,
    timeout: Duration,
    cap: usize,
    mut sink: Option<LineSink<'_>>,
    cancel: Option<CancelProbe<'_>>,
) -> std::io::Result<String> {
    let epoch = super::kill_switch::epoch();
    // A global stop disarms dispatch (every process, until re-armed).
    if super::stop_session::disarmed() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            super::stop_session::DISARMED_MSG,
        ));
    }
    let cancelled = || super::kill_switch::stopped_since(epoch) || cancel.is_some_and(|f| f());
    if cancelled() {
        return Ok(STOPPED_LINE.into());
    }
    c.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    // The command's top process becomes a child subreaper (Linux): anything
    // in its tree that double-forks and orphans itself is re-parented to it
    // instead of to init / an outside subreaper, so the runner's `/proc`
    // walk (and a stop) still finds and kills it. Set in the child between
    // fork and exec (prctl is async-signal-safe; the attribute survives
    // execve and is not inherited by the command's own children), so
    // Lillith itself never inherits, or has to reap, anyone's orphans.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: the closure only makes one raw syscall (no allocation, no
        // locks), which is what `pre_exec` requires.
        unsafe {
            c.pre_exec(|| {
                if libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    // Windows: the child starts suspended, goes into a Job with
    // KILL_ON_JOB_CLOSE and only then runs, so nothing it starts can escape
    // the job (S-1); if the job can't be set up the child is killed before
    // it ran and the run fails (S-2, counted for the stop line). A stop /
    // timeout then tears down the whole tree (cmd → nested processes) at
    // once. Elsewhere this is a plain (hidden) spawn.
    let (mut child, job) = super::winjob::spawn_in_job(&mut c, 0)?;
    // Lets a (cross-process) stop check this tree is really gone.
    let mut tracked = super::stop_session::track_group(child.id(), epoch);
    // Descendants seen so far (a stop kills them even if they left the group).
    let mut seen: Vec<(u32, u64)> = Vec::new();
    // Close the spawn race (QA L4): if a stop or swarm cancel arrived while
    // spawning, kill the child tree immediately before entering the wait loop.
    if cancelled() {
        #[cfg(windows)]
        if let Some(ref j) = job {
            j.terminate();
        }
        freeze_group(child.id());
        super::stop_session::kill_descendants(child.id(), &mut seen);
        tracked.note_pids(&seen);
        let unconfirmed = !kill_tree(&mut child);
        drop(job);
        if unconfirmed {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            return Ok(format!("{INCOMPLETE_LINE}\n{STOPPED_LINE}"));
        }
        return Ok(STOPPED_LINE.into());
    }
    let so = child.stdout.take();
    let se = child.stderr.take();
    // Both pipes are drained continuously (so the child never blocks on a
    // full pipe), but only a `cap`-byte prefix of each is ever kept. They
    // report over channels so a stop never waits forever on a pipe some
    // escaped or background process still holds open. With a sink, each
    // line also goes over `lines` and is handed to the sink by this thread.
    let (tx_out, t_out) = std::sync::mpsc::channel();
    let (tx_err, t_err) = std::sync::mpsc::channel();
    let (line_tx, lines) = std::sync::mpsc::channel::<String>();
    let streaming = sink.is_some();
    let line_tx2 = line_tx.clone();
    std::thread::spawn(move || {
        let b = match so {
            Some(s) if streaming => drain_lines(s, cap, line_tx),
            Some(s) => drain_capped(s, cap),
            None => CappedBuf::default(),
        };
        let _ = tx_out.send(b);
    });
    std::thread::spawn(move || {
        let b = match se {
            Some(s) if streaming => drain_lines(s, cap, line_tx2),
            Some(s) => drain_capped(s, cap),
            None => CappedBuf::default(),
        };
        let _ = tx_err.send(b);
    });
    let mut streamed = CappedBuf::new(cap);
    let start = Instant::now();
    let mut stop: Option<&'static str> = None;
    let mut unconfirmed = false;
    let mut polls: u32 = 0;
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break Some(st);
        }
        polls = polls.wrapping_add(1);
        if polls % 10 == 1 {
            let before = seen.len();
            for p in super::stop_session::descendants(child.id()) {
                if !seen.contains(&p) {
                    seen.push(p);
                }
            }
            if seen.len() != before {
                // Persisted, so a stop still finds them if we die.
                tracked.note_pids(&seen);
            }
        }
        let why = if cancelled() {
            Some("safeword")
        } else if start.elapsed() >= timeout {
            Some("timeout")
        } else {
            None
        };
        if let Some(w) = why {
            // The child may have exited while this poll was busy (a slow
            // `/proc` walk or a stalled fsync of the stop-session entry
            // under load): an exit that already happened is never reported
            // as a timeout (QA re-run N-4).
            if w == "timeout" {
                if let Some(st) = child.try_wait()? {
                    break Some(st);
                }
            }
            stop = Some(w);
            #[cfg(windows)]
            if let Some(ref j) = job {
                j.terminate();
            }
            freeze_group(child.id());
            super::stop_session::kill_descendants(child.id(), &mut seen);
            tracked.note_pids(&seen);
            if !kill_tree(&mut child) {
                unconfirmed = true;
            }
            break None;
        }
        pump_lines(&lines, &mut sink, &mut streamed);
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut drain = Drain {
        epoch,
        cancel,
        deadline: start + timeout,
        child: &mut child,
        seen: &mut seen,
        tracked: &mut tracked,
        stop: &mut stop,
        unconfirmed: &mut unconfirmed,
    };
    let out = drain.recv(&t_out);
    let err = drain.recv(&t_err);
    let mut text = if streaming {
        // Both readers are done (or given up on): hand over what is left.
        pump_lines(&lines, &mut sink, &mut streamed);
        combine_capped(streamed, CappedBuf::default(), cap)
    } else {
        combine_capped(out, err, cap)
    };
    drop(job);
    if unconfirmed {
        // Reap it later on a thread; never block the caller on it.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    if unconfirmed {
        text.push_str(INCOMPLETE_LINE);
        text.push('\n');
    }
    match (stop, status) {
        (Some("safeword"), _) => text.push_str(STOPPED_LINE),
        (Some(_), _) => text.push_str(&format!("[timed out after {}s]", timeout.as_secs())),
        (_, Some(st)) => text.push_str(&format!(
            "[exit {}]",
            st.code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "signal".into())
        )),
        _ => {}
    }
    Ok(text)
}

/// Waits for a reader's capture after the child ended or was killed. While
/// nothing was stopped it waits as long as the pipe stays open (a normal
/// command's background child may legitimately keep writing) up to the
/// run's timeout; a stop arriving meanwhile, or the timeout passing, kills
/// whatever still holds the pipe (the group and every tracked descendant)
/// and marks the run stopped / timed out. After that it waits at most 2 s,
/// so an escaped holder can't hang the runner. (The pipes themselves are
/// close-on-exec, so no unrelated program Lillith starts inherits them.)
struct Drain<'a> {
    epoch: u64,
    cancel: Option<CancelProbe<'a>>,
    /// The run's overall timeout: a pipe still held open by a background
    /// process after the child exited is not waited on past it.
    deadline: Instant,
    child: &'a mut std::process::Child,
    seen: &'a mut Vec<(u32, u64)>,
    tracked: &'a mut super::stop_session::GroupGuard,
    stop: &'a mut Option<&'static str>,
    unconfirmed: &'a mut bool,
}

impl Drain<'_> {
    fn recv(&mut self, rx: &std::sync::mpsc::Receiver<CappedBuf>) -> CappedBuf {
        use std::sync::mpsc::RecvTimeoutError;
        let mut t0 = Instant::now();
        loop {
            let wait = if self.stop.is_some() {
                Duration::from_secs(2).saturating_sub(t0.elapsed())
            } else {
                Duration::from_millis(50)
            };
            match rx.recv_timeout(wait) {
                Ok(b) => return b,
                Err(RecvTimeoutError::Disconnected) => return CappedBuf::default(),
                Err(RecvTimeoutError::Timeout) if self.stop.is_some() => {
                    if t0.elapsed() >= Duration::from_secs(2) {
                        return CappedBuf::default();
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    let why = if super::kill_switch::stopped_since(self.epoch)
                        || self.cancel.is_some_and(|f| f())
                    {
                        Some("safeword")
                    } else if Instant::now() >= self.deadline {
                        Some("timeout")
                    } else {
                        None
                    };
                    if let Some(w) = why {
                        *self.stop = Some(w);
                        // The 2 s grace runs from the kill, not from when
                        // the wait began, so the output written so far
                        // still arrives.
                        t0 = Instant::now();
                        freeze_group(self.child.id());
                        super::stop_session::kill_descendants(self.child.id(), self.seen);
                        self.tracked.note_pids(self.seen);
                        if !kill_tree(self.child) {
                            *self.unconfirmed = true;
                        }
                    }
                }
            }
        }
    }
}

/// A bounded capture of one output stream: the first `cap` bytes plus a count
/// of every byte the stream produced. Memory never exceeds `cap` (plus one
/// read chunk on the stack), however much the child writes.
#[derive(Debug, Default, Clone)]
pub struct CappedBuf {
    /// The kept prefix (`len() <= cap`; may end mid UTF-8 sequence).
    pub kept: Vec<u8>,
    /// Total bytes the stream produced, kept or not.
    pub total: u64,
    cap: usize,
}

impl CappedBuf {
    /// An empty capture that keeps at most `cap` bytes.
    pub fn new(cap: usize) -> Self {
        Self {
            kept: Vec::with_capacity(cap.min(64 * 1024)),
            total: 0,
            cap,
        }
    }

    /// Counts `chunk` and keeps whatever still fits under the cap.
    pub fn push(&mut self, chunk: &[u8]) {
        self.total += chunk.len() as u64;
        let room = self.cap.saturating_sub(self.kept.len());
        self.kept.extend_from_slice(&chunk[..chunk.len().min(room)]);
    }

    /// Bytes the stream produced that were not kept.
    pub fn dropped(&self) -> u64 {
        self.total - self.kept.len() as u64
    }
}

/// Reads `r` to EOF (or the first hard error) in 8 KiB chunks, keeping only a
/// `cap`-byte prefix. Used for each child pipe, so a chatty command can't
/// grow memory without bound while it runs.
pub fn drain_capped<R: Read>(mut r: R, cap: usize) -> CappedBuf {
    let mut b = CappedBuf::new(cap);
    let mut chunk = [0u8; 8192];
    loop {
        match r.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => b.push(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    b
}

/// The largest cut `<= end` that leaves no partial UTF-8 sequence at the end
/// of `b[..cut]` (backs off at most 3 bytes).
fn utf8_floor(b: &[u8], end: usize) -> usize {
    let e = end.min(b.len());
    for back in 1..=e.min(3) {
        let i = e - back;
        let w = match b[i] {
            0x80..=0xBF => continue,
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            _ => 1,
        };
        return if i + w > e { i } else { e };
    }
    e
}

/// Joins stdout then stderr (newline between them), capped at `cap` bytes
/// without splitting a character, lossily decoded. If anything was dropped,
/// appends `…[N more bytes]`, N being the true count of stream bytes not
/// shown.
fn combine_capped(out: CappedBuf, err: CappedBuf, cap: usize) -> String {
    let total = out.total + err.total;
    let out_clipped = out.dropped() > 0;
    let clipped = out_clipped || err.dropped() > 0;
    let mut raw = out.kept;
    if out_clipped {
        let e = utf8_floor(&raw, raw.len());
        raw.truncate(e);
    }
    let out_kept = raw.len();
    let mut sep = 0;
    if !err.kept.is_empty() {
        if !raw.is_empty() && !raw.ends_with(b"\n") {
            raw.push(b'\n');
            sep = 1;
        }
        raw.extend_from_slice(&err.kept);
    }
    if clipped || raw.len() > cap {
        let e = utf8_floor(&raw, raw.len().min(cap));
        raw.truncate(e);
    }
    let end = raw.len();
    let shown = if end > out_kept { end - sep } else { end };
    let mut text = String::from_utf8_lossy(&raw).into_owned();
    let more = total - shown as u64;
    if more > 0 {
        text.push_str(&format!("\n…[{more} more bytes]"));
    }
    text
}

/// Freezes (SIGSTOP) the command's process group before its descendants
/// are killed one by one, so a shell in the group can't go on to its next
/// command (`sleep 5; rm x`) in the gap between killing its child and
/// killing the group. A stopped process still dies on SIGKILL.
fn freeze_group(pgid: u32) {
    #[cfg(unix)]
    {
        if pgid > 1 {
            // SAFETY: killpg(2) on the group this runner created
            // (process_group(0) made the child its leader).
            unsafe {
                libc::killpg(pgid as libc::pid_t, libc::SIGSTOP);
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pgid;
    }
}

/// Kills `child` and everything it started, then reaps it, waiting at most
/// [`STOP_REAP_DEADLINE`]. Returns whether it exited (false: it is still
/// running, e.g. elevated, and the caller reports the run INCOMPLETE).
fn kill_tree(child: &mut std::process::Child) -> bool {
    #[cfg(unix)]
    {
        // Kill the whole process group we started. `-s KILL -- -<pgid>` is
        // the POSIX form; procps-ng 4.0.x mis-parses `kill -KILL -<pgid>`
        // (exit 1, and on the GitHub runner the group survived, so a
        // grandchild kept the output pipe open until it exited).
        let mut c = crate::proc::command("kill");
        c.args(["-s", "KILL", "--", &format!("-{}", child.id())]);
        crate::launch_audit::record_command("kill_tree", &c);
        let _ = c
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(windows)]
    {
        let mut c = crate::proc::command("taskkill");
        c.args(["/T", "/F", "/PID", &child.id().to_string()]);
        crate::launch_audit::record_command("kill_tree", &c);
        let _ = c
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    let _ = child.kill();
    reap_within(child, STOP_REAP_DEADLINE)
}

/// Polls `child` until it exits or `deadline` passes.
fn reap_within(child: &mut std::process::Child, deadline: Duration) -> bool {
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) if t0.elapsed() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => return false,
            Err(_) => return true,
        }
    }
}

/// Appends `<utc>\t<decision>\t<command>\t<result>` to the command log.
pub fn log_command(log: &Path, decision: &str, cmd: &str, result: &str) {
    let ts = crate::soul_contract::format_utc(std::time::SystemTime::now());
    let flat = |s: &str| s.replace(['\n', '\t'], " ");
    let line = format!("{ts}\t{decision}\t{}\t{}", flat(cmd), flat(result));
    if let Err(e) = super::append_line(log, &line) {
        tracing::warn!("could not write command log {}: {e}", log.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(c: &str) -> CommandClass {
        classify(c, &[super::super::home().unwrap().join(".ssh")])
    }

    #[test]
    fn read_only_commands_are_safe() {
        for c in [
            "ls -la ~/Downloads",
            "du -sh ~/Videos/* | sort -h | tail -5",
            "pacman -Qi firefox",
            "git status",
            "df -h && free -m",
            "grep -ri 'todo' ~/notes",
            "find ~/Pictures -name '*.png'",
            "which gimp",
            "ls ~/nope 2>/dev/null",
        ] {
            assert_eq!(class(c), CommandClass::Safe, "{c}");
        }
    }

    #[test]
    fn risky_commands_need_approval() {
        for c in [
            "sudo pacman -Syu",
            "pkexec nano /etc/fstab",
            "kill 1234",
            "killall firefox",
            "systemctl restart sddm",
            "echo hi > ~/notes.txt",
            "cat a >> b",
            "mkfs.ext4 /dev/sdb1",
            "dd if=/dev/zero of=/dev/sda",
            "chmod -R 777 ~",
            "sed -i s/a/b/ file",
            "cp a b",
            "mv a b",
            "pacman -S gimp",
            "ls $(cat x)",
            "find . -exec chmod 700 {} ;",
            "python3 ~/.local/share/lillith/skills/tidy.py",
            "bash ~/script.sh",
            "cat ~/.ssh/id_ed25519",
            "FOO=1 ls",
        ] {
            assert!(
                matches!(class(c), CommandClass::NeedsApproval(_)),
                "{c}: {:?}",
                class(c)
            );
        }
    }

    #[test]
    fn removals_are_never_commands() {
        for c in [
            "rm -rf ~/old",
            "ls | xargs rm",
            "sudo rm /etc/x",
            "find ~/tmp -name '*.log' -delete",
            "rmdir empty",
            "shred -u secret",
            "ls; rm x",
            "sh -c 'rm -f a'",
            "gio trash file",
            "git clean -fdx",
            "/usr/bin/rm a",
            "env FOO=1 rm a",
        ] {
            assert!(
                matches!(class(c), CommandClass::Removal(_)),
                "{c}: {:?}",
                class(c)
            );
        }
    }

    #[test]
    fn runner_captures_output_and_times_out() {
        let out = run_captured(
            "echo hello; echo oops >&2",
            None,
            Duration::from_secs(5),
            4096,
        )
        .unwrap();
        assert!(
            out.contains("hello") && out.contains("oops") && out.ends_with("[exit 0]"),
            "{out}"
        );
        let out = run_captured("sleep 5", None, Duration::from_millis(200), 4096).unwrap();
        assert!(out.contains("timed out"), "{out}");
        let out = run_captured("yes | head -c 10000", None, Duration::from_secs(5), 100).unwrap();
        assert!(out.contains("more bytes"), "{out}");
    }

    #[test]
    fn the_safeword_hush_leaves_a_running_command_alone() {
        let _gate = super::super::kill_switch::TEST_GATE
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let t = std::thread::spawn(|| {
            let mut c = crate::proc::command("sh");
            c.arg("-c").arg("sleep 1; echo done");
            run_child_ungated(c, Duration::from_secs(30), 4096)
        });
        std::thread::sleep(Duration::from_millis(300));
        super::super::kill_switch::hush();
        let out = t.join().unwrap().unwrap();
        assert!(!was_stopped(&out), "{out}");
        assert!(out.contains("done") && out.contains("[exit 0]"), "{out}");
    }

    /// A background process that keeps the output pipe open after the
    /// command exited is not waited on past the run's timeout: it is killed
    /// and the run reports the timeout (QA re-run N-4).
    #[cfg(unix)]
    #[test]
    fn a_held_pipe_is_not_waited_on_past_the_timeout() {
        let _gate = test_gate();
        let mut c = crate::proc::command("sh");
        c.arg("-c").arg("sleep 30 & echo started");
        let t0 = Instant::now();
        let out = run_child_ungated(c, Duration::from_secs(2), 4096).unwrap();
        assert!(t0.elapsed() < Duration::from_secs(10), "{:?}", t0.elapsed());
        assert!(out.contains("started"), "{out}");
        assert!(out.contains("[timed out after 2s]"), "{out}");
    }

    /// The runner's output pipes are close-on-exec, so a program another
    /// thread starts meanwhile never inherits (and holds open) them.
    /// Only this run's pipes are checked (the parent ends of the child's
    /// stdout and stderr): other tests in the same process can hold pipes
    /// of their own, and scanning every fd raced in CI.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_output_pipes_are_close_on_exec() {
        let _gate = test_gate();
        let dir = std::env::temp_dir().join(format!(
            "lillith-cloexec-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pidf = dir.join("child.pid");
        let mut c = crate::proc::command("sh");
        c.env("LILLITH_CLOEXEC_PIDFILE", &pidf);
        c.arg("-c")
            .arg(r#"echo $$ > "$LILLITH_CLOEXEC_PIDFILE"; sleep 1; echo ok"#);
        let t = std::thread::spawn(move || run_child_ungated(c, Duration::from_secs(10), 4096));
        let t0 = Instant::now();
        let child = loop {
            if let Ok(s) = std::fs::read_to_string(&pidf) {
                if let Ok(p) = s.trim().parse::<u32>() {
                    break p;
                }
            }
            assert!(
                t0.elapsed() < Duration::from_secs(2),
                "the child did not write its pid"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        // Match the parent ends by the child's stdout/stderr pipe inodes.
        let mut inodes = Vec::new();
        for fd in [1i32, 2] {
            let target = std::fs::read_link(format!("/proc/{child}/fd/{fd}"))
                .unwrap_or_else(|e| panic!("child {child} fd {fd}: {e}"));
            let name = target.to_string_lossy().into_owned();
            assert!(name.starts_with("pipe:"), "child fd {fd} is {name}");
            inodes.push(name);
        }
        let mut pipes = 0;
        for e in std::fs::read_dir("/proc/self/fd").unwrap().flatten() {
            let Ok(target) = std::fs::read_link(e.path()) else {
                continue;
            };
            if !inodes.iter().any(|i| target.to_string_lossy() == *i) {
                continue;
            }
            let Some(fd) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else {
                continue;
            };
            if fd <= 2 {
                continue;
            }
            // SAFETY: F_GETFD on an fd number only reads its flags.
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
            assert!(flags >= 0, "fcntl on the runner's pipe fd {fd}");
            assert!(flags & libc::FD_CLOEXEC != 0, "pipe fd {fd} is inheritable");
            pipes += 1;
        }
        assert!(pipes >= 2, "the runner's pipes were seen");
        let out = t.join().unwrap().unwrap();
        assert!(out.contains("ok") && out.contains("[exit 0]"), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stop_all_kills_a_running_command() {
        let _gate = super::super::kill_switch::TEST_GATE
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let t = std::thread::spawn(|| {
            let mut c = crate::proc::command("sh");
            c.arg("-c").arg("sleep 20");
            run_child_ungated(c, Duration::from_secs(30), 4096)
        });
        std::thread::sleep(Duration::from_millis(300));
        let started = Instant::now();
        super::super::kill_switch::stop_all();
        let out = t.join().unwrap().unwrap();
        assert!(out.contains("stopped by Ctrl-C/shutdown"), "{out}");
        assert!(was_stopped(&out), "{out}");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn streaming_hands_over_each_line_and_a_stop_kills_it() {
        let _gate = super::super::kill_switch::TEST_GATE
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let t = std::thread::spawn(move || {
            SKIP_TEST_GATE.with(|c| c.set(true));
            let mut c = crate::proc::command("sh");
            c.arg("-c")
                .arg("echo one; echo two >&2; sleep 20; echo never");
            let mut sink = |l: &str| {
                let _ = tx.send(l.to_string());
            };
            run_child_streaming(c, Duration::from_secs(30), 4096, &mut sink)
        });
        let first = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let second = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let mut got = [first, second];
        got.sort();
        assert_eq!(
            got,
            ["one".to_string(), "two".to_string()],
            "lines arrive live"
        );
        let started = Instant::now();
        super::super::kill_switch::stop_process();
        let out = t.join().unwrap().unwrap();
        assert!(was_stopped(&out), "{out}");
        assert!(out.contains("one") && out.contains("two"), "{out}");
        assert!(!out.contains("never"), "{out}");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// The child exits but a background grandchild keeps stdout open: the
    /// runner waits for the pipe as before, yet a stop now ends that wait,
    /// kills the holder and reports stopped (it used to block forever).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_stop_ends_a_wait_on_a_background_pipe_holder() {
        let _gate = super::super::kill_switch::TEST_GATE
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("lillith-bgpipe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pidf = dir.join("bg.pid");
        let script = format!(
            "sh -c 'echo $$ > \"{}\"; exec sleep 30' & echo started",
            pidf.display()
        );
        let t = std::thread::spawn(move || {
            let mut c = crate::proc::command("sh");
            c.arg("-c").arg(script);
            run_child_ungated(c, Duration::from_secs(60), 4096)
        });
        let t0 = Instant::now();
        while !pidf.exists() && t0.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(400));
        assert!(!t.is_finished(), "runner still waits on the open pipe");
        let started = Instant::now();
        super::super::kill_switch::stop_process();
        let out = t.join().unwrap().unwrap();
        assert!(was_stopped(&out), "{out}");
        assert!(out.contains("started"), "{out}");
        assert!(started.elapsed() < Duration::from_secs(5));
        let bg: u32 = std::fs::read_to_string(&pidf)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let st = std::fs::read_to_string(format!("/proc/{bg}/stat")).unwrap_or_default();
        let alive = st
            .rsplit_once(')')
            .is_some_and(|(_, r)| !r.trim_start().starts_with('Z'));
        assert!(!alive, "the background holder was killed: {st}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_stop_never_waits_long_for_a_process_that_will_not_exit() {
        // Stands in for an elevated child our SIGKILL can't reach: a child
        // we simply don't kill. The reaper gives up at the deadline.
        let mut c = crate::proc::command("sleep").arg("30").spawn().unwrap();
        let t0 = Instant::now();
        assert!(!reap_within(&mut c, Duration::from_millis(300)));
        assert!(t0.elapsed() < Duration::from_secs(2));
        let _ = c.kill();
        assert!(reap_within(&mut c, Duration::from_secs(5)));
        assert!(STOP_REAP_DEADLINE <= Duration::from_secs(5));
    }

    #[test]
    fn was_stopped_only_matches_the_final_marker() {
        assert!(was_stopped("partial\n[stopped by Ctrl-C/shutdown]"));
        assert!(was_stopped("[stopped by Ctrl-C/shutdown]\n"));
        assert!(!was_stopped("hi\n[exit 0]"));
        assert!(!was_stopped("echo [stopped by Ctrl-C/shutdown]\n[exit 0]"));
        assert!(!was_stopped(""));
    }

    /// Host identity must not be readable inside the swarm sandbox. Host values
    /// are compared but never printed, including in assertion messages.
    #[cfg(target_os = "linux")]
    #[test]
    fn sandbox_hides_host_machine_id_hostname_username_and_interface_macs() {
        if !Path::new("/usr/bin/bwrap").is_file() {
            eprintln!("bwrap not installed; sandbox identity test skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "lillith-sbx-identity-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let read = |p: &str| {
            std::fs::read_to_string(p)
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let machine_id = read("/etc/machine-id");
        let hostname = read("/etc/hostname");
        let user = std::env::var("USER").unwrap_or_default();
        let mut macs: Vec<String> = Vec::new();
        if let Ok(rd) = std::fs::read_dir("/sys/class/net") {
            for e in rd.flatten() {
                let m = read(&e.path().join("address").to_string_lossy());
                if m.len() == 17 && m != "00:00:00:00:00:00" {
                    macs.push(m.to_ascii_lowercase());
                }
            }
        }
        let script = "echo MID=$(cat /etc/machine-id 2>/dev/null); echo DBUS=$(cat /var/lib/dbus/machine-id 2>/dev/null); echo HOST=$(cat /etc/hostname 2>/dev/null); echo HN=$(hostname 2>/dev/null); echo HOSTS=$(cat /etc/hosts 2>/dev/null | tr '\\n' ' '); echo PASSWD=$(cat /etc/passwd 2>/dev/null | tr '\\n' ' '); echo GROUP=$(cat /etc/group 2>/dev/null | tr '\\n' ' '); for f in /sys/class/net/*/address; do echo MAC=$(cat $f 2>/dev/null); done; echo BOOT=$(cat /proc/sys/kernel/random/boot_id 2>/dev/null); ls /home /root /var/log 2>&1 | tr '\\n' ' '; echo";
        let out = run_captured_sandboxed(script, &dir, Duration::from_secs(20), 256 * 1024, None)
            .expect("sandboxed command runs");
        // The neutral passwd entry's home is /tmp/sandbox; that word is ours,
        // not the host's, so it must not count as a username hit (e.g. "box").
        let lower = out
            .to_ascii_lowercase()
            .replace("/tmp/sandbox", "/tmp/<neutral>");
        let leaks = |v: &str| !v.is_empty() && lower.contains(&v.to_ascii_lowercase());
        let mut leaked: Vec<&str> = Vec::new();
        if leaks(&machine_id) {
            leaked.push("machine-id");
        }
        if leaks(&hostname) {
            leaked.push("hostname");
        }
        if leaks(&user) {
            leaked.push("username");
        }
        let boot_id = read("/proc/sys/kernel/random/boot_id");
        if leaks(&boot_id) {
            leaked.push("boot_id");
        }
        if macs.iter().any(|m| lower.contains(m.as_str())) {
            leaked.push("interface MAC");
        }
        // Tools still work inside the sandbox.
        let tools = run_captured_sandboxed(
            "sh -c 'echo sh-ok'; echo written > w.txt && cat w.txt; command -v cargo >/dev/null && cargo --version; command -v rustc >/dev/null && rustc --version; command -v python3 >/dev/null && python3 -c 'print(\"py-ok\")'; command -v git >/dev/null && git init -q repo && cd repo && echo a > a.txt && git add a.txt && git -c user.name=t -c user.email=t@example.invalid commit -q -m init && git status --short && git log --oneline | wc -l && cd ..; true",
            &dir,
            Duration::from_secs(60),
            256 * 1024,
            None,
        )
        .expect("tool check runs");
        let wrote = std::fs::read_to_string(dir.join("w.txt")).unwrap_or_default();
        let dir_had_commit =
            dir.join("repo/.git").is_dir() && tools.lines().any(|l| l.trim() == "1");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            leaked.is_empty(),
            "sandbox exposed host identity: {leaked:?}"
        );
        assert!(tools.contains("sh-ok"), "sh failed: {tools}");
        assert_eq!(wrote.trim(), "written", "project write failed: {tools}");
        if Path::new("/usr/bin/cargo").is_file() {
            assert!(tools.contains("cargo "), "cargo --version failed: {tools}");
        }
        if Path::new("/usr/bin/python3").is_file() {
            assert!(tools.contains("py-ok"), "python3 failed: {tools}");
        }
        if Path::new("/usr/bin/git").is_file() {
            assert!(tools.contains("[exit 0]"), "git failed: {tools}");
            assert!(
                dir_had_commit,
                "git commit in the project folder failed: {tools}"
            );
        }
        if Path::new("/usr/bin/rustc").is_file() {
            assert!(tools.contains("rustc "), "rustc --version failed: {tools}");
        }
    }

    #[cfg(target_os = "linux")]
    fn fake_still_executable(p: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }

    /// Descriptor clobbering: neutral-file pipes are duplicated to descriptor
    /// 64 or higher with `F_DUPFD_CLOEXEC` and passed directly without `dup2`.
    /// This verifies that when Lillith already has low descriptors open (with
    /// overlaps or gaps), neutral files still arrive intact and std's
    /// exec-error pipe is never overwritten. Runs in a child copy of this test
    /// binary so the opened descriptors do not disturb parallel test threads.
    #[cfg(target_os = "linux")]
    #[test]
    fn sandbox_neutral_files_survive_low_numbered_pipe_descriptors() {
        use std::os::fd::AsRawFd;
        if !Path::new("/usr/bin/bwrap").is_file() {
            eprintln!("bwrap not installed; descriptor test skipped");
            return;
        }
        let mode = std::env::var("LILLITH_FD_CLOBBER_CHILD").unwrap_or_default();
        if mode.is_empty() {
            let exe = std::env::current_exe().unwrap();
            for m in ["overlap", "gaps", "evengaps", "execfail", "execlow"] {
                let out = crate::proc::command(&exe)
                    .args([
                        "--exact",
                        "access::commands::tests::sandbox_neutral_files_survive_low_numbered_pipe_descriptors",
                        "--nocapture",
                        "--test-threads=1",
                    ])
                    .env("LILLITH_FD_CLOBBER_CHILD", m)
                    .output()
                    .unwrap();
                let text = String::from_utf8_lossy(&out.stdout).into_owned()
                    + &String::from_utf8_lossy(&out.stderr);
                assert!(
                    out.status.success(),
                    "child mode {m} failed: {}",
                    text.lines()
                        .filter(|l| l.contains("clobber") || l.contains("execfail"))
                        .collect::<Vec<_>>()
                        .join(" | ")
                );
            }
            return;
        }
        // Fill every descriptor from 3 up to 40 with /dev/null.
        let mut held: Vec<std::fs::File> = Vec::new();
        loop {
            let f = std::fs::File::open("/dev/null").unwrap();
            let done = f.as_raw_fd() >= 40;
            held.push(f);
            if done {
                break;
            }
        }
        let mut close_fd = |fd: i32| {
            held.retain(|f| f.as_raw_fd() != fd);
        };
        match mode.as_str() {
            "overlap" | "execfail" => {
                for fd in 9..=40 {
                    close_fd(fd);
                }
            }
            "execlow" => {
                for fd in 3..=40 {
                    close_fd(fd);
                }
            }
            "evengaps" => {
                // Gaps the other way: free 10, 12, 14, ... so read ends land on targets.
                for fd in (10..=40).step_by(2) {
                    close_fd(fd);
                }
            }
            _ => {
                // Gaps: free 9, 11, 13, 15, ... so pipe ends land on odd numbers.
                for fd in (9..=40).step_by(2) {
                    close_fd(fd);
                }
            }
        }
        let dir =
            std::env::temp_dir().join(format!("lillith-sbx-clobber-{}-{mode}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        if mode == "execfail" || mode == "execlow" {
            use std::os::unix::fs::PermissionsExt;
            // Answers the --version probe, then removes its own execute bit,
            // so the real spawn gets past the probe and fails at exec.
            let fake = dir.join("probe-then-fail-bwrap");
            std::fs::write(
                &fake,
                b"#!/bin/sh\nif [ \"$1\" = --version ]; then chmod 644 \"$0\"; echo fake; exit 0; fi\nexit 0\n",
            )
            .unwrap();
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
            let started = std::time::Instant::now();
            let r = run_captured_sandboxed_with_bwrap(
                &fake.to_string_lossy(),
                "echo hi",
                &dir,
                Duration::from_secs(10),
                4096,
                None,
            );
            let _ = std::fs::remove_dir_all(&dir);
            assert!(
                r.is_err(),
                "execfail: a bwrap that cannot exec was reported as success"
            );
            let msg = r.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
            assert!(
                !msg.is_empty(),
                "execfail: expected a clear refusal, got: {msg}"
            );
            assert!(
                !fake_still_executable(&dir.join("probe-then-fail-bwrap")),
                "execfail: the probe did not run, so exec was never reached"
            );
            assert!(started.elapsed() < Duration::from_secs(9), "execfail: hung");
            println!("execfail: refused as expected");
            return;
        }
        let out = run_captured_sandboxed(
            "for f in /etc/machine-id /var/lib/dbus/machine-id /etc/hostname /etc/passwd /etc/group; do echo \"== $f\"; cat $f 2>/dev/null; done",
            &dir,
            Duration::from_secs(20),
            64 * 1024,
            None,
        )
        .expect("sandboxed command runs");
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: getuid/getgid have no preconditions.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        let mut passwd = String::from("root:x:0:0:root:/root:/bin/sh\n");
        if uid != 0 {
            passwd.push_str(&format!(
                "worker:x:{uid}:{gid}:worker:/tmp/sandbox:/bin/sh\n"
            ));
        }
        if uid != 65534 {
            passwd.push_str("nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin\n");
        }
        let mut group = String::from("root:x:0:\n");
        if gid != 0 {
            group.push_str(&format!("worker:x:{gid}:\n"));
        }
        if gid != 65534 {
            group.push_str("nogroup:x:65534:\n");
        }
        let mut sections: Vec<(String, String)> = Vec::new();
        for chunk in out.split("== ").skip(1) {
            let mut lines = chunk.splitn(2, '\n');
            let name = lines.next().unwrap_or("").trim().to_string();
            let mut body = lines.next().unwrap_or("").to_string();
            if let Some(k) = body.find("[exit ") {
                body.truncate(k);
            }
            sections.push((name, body));
        }
        let mut wrong: Vec<String> = Vec::new();
        for (name, body) in &sections {
            let want: Option<String> = match name.as_str() {
                "/etc/machine-id" | "/var/lib/dbus/machine-id" => {
                    Some("00000000000000000000000000000000\n".into())
                }
                "/etc/hostname" => Some("worker\n".into()),
                "/etc/passwd" => Some(passwd.clone()),
                "/etc/group" => Some(group.clone()),
                _ => None,
            };
            if let Some(w) = want {
                if *body != w {
                    wrong.push(name.clone());
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "clobber mode {mode}: neutral sandbox files had the wrong content: {wrong:?}"
        );
        println!("clobber mode {mode}: neutral files exact");
    }

    /// An inheritable descriptor above 2 opened by the parent on a synthetic
    /// secret file must not be readable through /proc/self/fd in the sandbox.
    #[cfg(target_os = "linux")]
    #[test]
    fn sandbox_cannot_read_parent_inheritable_descriptor() {
        use std::os::fd::AsRawFd;
        if !Path::new("/usr/bin/bwrap").is_file() {
            return;
        }
        if std::env::var_os("LILLITH_FD_SECRET_CHILD").is_none() {
            let exe = std::env::current_exe().unwrap();
            let out = crate::proc::command(exe)
                .args([
                    "--exact",
                    "access::commands::tests::sandbox_cannot_read_parent_inheritable_descriptor",
                    "--test-threads=1",
                ])
                .env("LILLITH_FD_SECRET_CHILD", "1")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "secret descriptor child failed: {}",
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .filter(|l| l.contains("secret"))
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
            return;
        }
        let dir = std::env::temp_dir().join(format!("lillith-sbx-secret-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let secret = dir.join("synthetic-secret.txt");
        std::fs::write(&secret, "SYNTHETIC-SECRET-7f3a\n").unwrap();
        let f = std::fs::File::open(&secret).unwrap();
        // Make it inheritable (not close-on-exec), as a leaked descriptor would be.
        // SAFETY: f is an open descriptor owned here.
        unsafe {
            libc::fcntl(f.as_raw_fd(), libc::F_SETFD, 0);
        }
        let fd = f.as_raw_fd();
        let out = run_captured_sandboxed(
            &format!(
                "if [ -e /proc/self/fd/{fd} ]; then echo FD-PRESENT; cat /proc/self/fd/{fd} 2>/dev/null; else echo FD-ABSENT; fi; ls /proc/self/fd | tr '\\n' ' '; echo"
            ),
            &dir,
            Duration::from_secs(20),
            64 * 1024,
            None,
        )
        .expect("sandboxed command runs");
        drop(f);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            !out.contains("SYNTHETIC-SECRET"),
            "secret: parent descriptor content readable in sandbox"
        );
        assert!(
            !out.contains("FD-PRESENT"),
            "secret: parent descriptor visible in sandbox"
        );
        assert!(out.contains("FD-ABSENT"), "secret: unexpected output");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn hidden_dir_target_skips_missing_and_dangling_symlinks_but_fails_closed_on_loops_and_system_dirs(
    ) {
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!(
            "lillith-hidden-dir-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        // Missing path -> Ok(None)
        assert_eq!(hidden_dir_target(&base.join("missing")).unwrap(), None);

        // Dangling symlink (e.g. /media -> missing /run/media) -> Ok(None)
        let dangling = base.join("dangling");
        symlink(base.join("does-not-exist"), &dangling).unwrap();
        assert_eq!(hidden_dir_target(&dangling).unwrap(), None);

        // Valid symlink to directory -> Ok(Some(canonical))
        let real_dir = base.join("real");
        std::fs::create_dir_all(&real_dir).unwrap();
        let good_link = base.join("good_link");
        symlink(&real_dir, &good_link).unwrap();
        assert_eq!(
            hidden_dir_target(&good_link).unwrap(),
            Some(real_dir.canonicalize().unwrap())
        );

        // Symlink loop -> Err (fail closed)
        let loop_a = base.join("loop_a");
        let loop_b = base.join("loop_b");
        symlink(&loop_b, &loop_a).unwrap();
        symlink(&loop_a, &loop_b).unwrap();
        assert!(
            hidden_dir_target(&loop_a).is_err(),
            "symlink loop must fail closed"
        );

        // Symlink to needed system dir -> Err (fail closed)
        let sys_link = base.join("sys_link");
        symlink("/etc", &sys_link).unwrap();
        assert!(
            hidden_dir_target(&sys_link).is_err(),
            "symlink to /etc must fail closed"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sandbox_hides_proc1_cmdline_host_uid_and_identifying_etc_files_and_supports_offline_cargo() {
        if !Path::new("/usr/bin/bwrap").is_file() {
            eprintln!("bwrap not installed; sandbox hardening test skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "lillith-sbx-hardening-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let canon = dir.canonicalize().unwrap();
        let canon_str = canon.to_string_lossy().into_owned();

        let script = "echo UID=$(id -u); echo GID=$(id -g); echo UNAME=$(id -un); echo P1=$(tr '\\0' ' ' < /proc/1/cmdline 2>/dev/null); echo FSTAB_LEN=$(wc -c < /etc/fstab 2>/dev/null || echo 0); echo RESOLV_LEN=$(wc -c < /etc/resolv.conf 2>/dev/null || echo 0)";
        let out = run_captured_sandboxed(script, &dir, Duration::from_secs(20), 64 * 1024, None)
            .expect("sandboxed probe runs");

        assert!(out.contains("UID=1000"), "expected neutral uid 1000: {out}");
        assert!(out.contains("GID=1000"), "expected neutral gid 1000: {out}");
        assert!(
            out.contains("UNAME=worker"),
            "expected neutral username worker: {out}"
        );
        let p1_line = out.lines().find(|l| l.starts_with("P1=")).unwrap_or("");
        assert!(
            !p1_line.contains("bwrap"),
            "/proc/1/cmdline must not expose bwrap argv: {p1_line}"
        );
        assert!(
            !p1_line.contains(&canon_str),
            "/proc/1/cmdline must not expose host project path: {p1_line}"
        );
        if Path::new("/etc/fstab").is_file() {
            assert!(
                out.contains("FSTAB_LEN=0"),
                "/etc/fstab should be masked empty: {out}"
            );
        }
        if Path::new("/etc/resolv.conf").is_file() {
            assert!(
                out.contains("RESOLV_LEN=0"),
                "/etc/resolv.conf should be masked empty: {out}"
            );
        }

        // Offline cargo build of a tiny dependency-free crate inside the sandbox
        // must still succeed with --as-pid-1 and --uid/--gid 1000.
        if Path::new("/usr/bin/cargo").is_file()
            || Path::new("/home/box/.cargo/bin/cargo").is_file()
        {
            std::fs::create_dir_all(dir.join("mini/src")).unwrap();
            std::fs::write(
                dir.join("mini/Cargo.toml"),
                "[package]\nname = \"mini\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            )
            .unwrap();
            std::fs::write(
                dir.join("mini/src/main.rs"),
                "fn main() { println!(\"mini-ok\"); }\n",
            )
            .unwrap();
            let build_cmd = "cd mini && CARGO_TARGET_DIR=/tmp/mini-target cargo build --offline --quiet && /tmp/mini-target/debug/mini";
            let build_out =
                run_captured_sandboxed(build_cmd, &dir, Duration::from_secs(60), 64 * 1024, None)
                    .expect("offline cargo build runs");
            if build_out.contains("cargo: not found")
                || build_out.contains("rustc") && build_out.contains("not found")
            {
                eprintln!("cargo/rustc not on sandbox PATH; offline cargo assertion skipped");
            } else {
                assert!(
                    build_out.contains("mini-ok") && build_out.contains("[exit 0]"),
                    "offline cargo build failed inside sandbox: {build_out}"
                );
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
