//! Read-only detectors. Every function reads files under `root` (`/` on a
//! real machine, a fixture folder in tests) and never changes anything.

use super::baseline::{backup_copy, key, Baseline, FileSig};
use super::{
    sha256, Finding, FindingKind as K, HostDefenseConfig, HostProbe, ProbeOutput, Remedy,
    Severity as S,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// `root` joined with an absolute-style path (`"etc/passwd"`).
pub fn at(root: &Path, rel: &str) -> PathBuf {
    root.join(rel.trim_start_matches('/'))
}

/// One passwd line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// Login name.
    pub name: String,
    /// uid.
    pub uid: u32,
    /// Home folder.
    pub home: String,
    /// Login shell.
    pub shell: String,
}

/// Accounts from `etc/passwd`.
pub fn accounts(root: &Path) -> Vec<Account> {
    let Ok(t) = std::fs::read_to_string(at(root, "etc/passwd")) else {
        return Vec::new();
    };
    t.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            if f.len() < 7 {
                return None;
            }
            Some(Account {
                name: f[0].to_string(),
                uid: f[2].parse().ok()?,
                home: f[5].to_string(),
                shell: f[6].to_string(),
            })
        })
        .collect()
}

/// Loaded kernel modules (`proc/modules`).
pub fn modules(root: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(at(root, "proc/modules"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect()
}

/// Kernel taint mask.
pub fn taint(root: &Path) -> u64 {
    std::fs::read_to_string(at(root, "proc/sys/kernel/tainted"))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

const TAINT: &[(u32, char, &str, bool)] = &[
    (0, 'P', "a proprietary module was loaded", false),
    (1, 'F', "a module was force-loaded", true),
    (3, 'R', "a module was force-unloaded", true),
    (4, 'M', "the CPU reported a machine check", false),
    (5, 'B', "a bad memory page was hit", false),
    (6, 'U', "taint was set from user space", true),
    (7, 'D', "the kernel oopsed", false),
    (9, 'W', "the kernel issued a warning", false),
    (10, 'C', "a staging driver was loaded", false),
    (12, 'O', "an out-of-tree module was loaded", true),
    (13, 'E', "an unsigned module was loaded", true),
    (15, 'K', "the kernel was live-patched", true),
];

fn list_dir(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p)
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn walk(p: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for e in list_dir(p) {
        let Ok(m) = std::fs::symlink_metadata(&e) else {
            continue;
        };
        if m.is_dir() && depth > 0 {
            walk(&e, depth - 1, out);
        } else if !m.is_dir() {
            out.push(e);
        }
    }
}

/// A "couldn't check" finding: the check did not run, so the result is not "clean".
pub fn could_not_check(
    subject: impl Into<String>,
    what: &str,
    why: impl std::fmt::Display,
) -> Finding {
    Finding::new(
        K::CouldNotCheck,
        S::Medium,
        subject,
        format!("Couldn't check {what}"),
        format!("{why}. This check did not run, so it is not a clean result."),
        vec![],
    )
}

/// Reads a text file: `Ok(None)` when it doesn't exist, `Err` when it exists but can't be read.
fn read_opt(p: &Path) -> Result<Option<String>, std::io::Error> {
    match std::fs::read_to_string(p) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Lists a folder: empty when it doesn't exist; `Err` when it can't be listed.
fn list_checked(p: &Path) -> Result<Vec<PathBuf>, std::io::Error> {
    match std::fs::read_dir(p) {
        Ok(rd) => {
            let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            v.sort();
            Ok(v)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Checks that the places the detectors read can actually be read, and
/// reports every one that can't as "couldn't check".
pub fn access_checks(root: &Path, accts: &[Account], full: bool, out: &mut Vec<Finding>) {
    for rel in [
        "proc",
        "proc/modules",
        "proc/sys/kernel/tainted",
        "proc/net/tcp",
        "proc/net/tcp6",
        "proc/net/udp",
        "proc/net/udp6",
        "etc/passwd",
    ] {
        let p = at(root, rel);
        let r = if rel == "proc" {
            std::fs::read_dir(&p).map(|_| ())
        } else {
            std::fs::read(&p).map(|_| ())
        };
        if let Err(e) = r {
            out.push(could_not_check(
                key(&p),
                rel,
                format!("{} can't be read: {e}", p.display()),
            ));
        }
    }
    // Account and key files: missing is normal for some (gshadow, ld.so.preload);
    // existing but unreadable (permission denied) is "couldn't check".
    let mut files: Vec<PathBuf> = [
        "etc/group",
        "etc/shadow",
        "etc/gshadow",
        "etc/sudoers",
        "etc/ld.so.preload",
    ]
    .iter()
    .map(|r| at(root, r))
    .collect();
    files.extend(authorized_keys_files(root, accts));
    for p in files {
        if let Err(e) = std::fs::read(&p) {
            if e.kind() != std::io::ErrorKind::NotFound {
                out.push(could_not_check(
                    key(&p),
                    &p.display().to_string(),
                    format!("{} exists but can't be read: {e}", p.display()),
                ));
            }
        }
    }
    let mut dirs: Vec<PathBuf> = [
        "etc/sudoers.d",
        "etc/systemd/system",
        "etc/systemd/user",
        "usr/lib/systemd/system",
        "etc/cron.d",
        "etc/cron.hourly",
        "etc/cron.daily",
        "etc/cron.weekly",
        "etc/cron.monthly",
        "etc/profile.d",
        "etc/xdg/autostart",
        "var/spool/cron",
    ]
    .iter()
    .map(|d| at(root, d))
    .collect();
    for h in homes(root, accts) {
        dirs.push(h.join(".config/systemd/user"));
        dirs.push(h.join(".config/autostart"));
        dirs.push(h.join(".ssh"));
    }
    for d in dirs {
        if let Err(e) = list_checked(&d) {
            out.push(could_not_check(
                key(&d),
                &d.display().to_string(),
                format!("{} can't be listed: {e}", d.display()),
            ));
        }
    }
    if full {
        for d in SUID_DIRS {
            let p = at(root, d);
            if let Err(e) = list_checked(&p) {
                out.push(could_not_check(
                    format!("suid:{}", key(&p)),
                    &format!("set-uid files under {}", p.display()),
                    format!("{} can't be listed: {e}", p.display()),
                ));
            }
        }
    }
}

fn homes(root: &Path, accts: &[Account]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = accts
        .iter()
        .filter(|a| a.uid == 0 || a.uid >= 1000)
        .filter(|a| a.home.starts_with('/') && a.home != "/")
        .map(|a| at(root, &a.home))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// passwd, group, shadow, gshadow, sudoers (+ sudoers.d), ld.so.preload
/// and every authorized_keys.
pub fn watched_files(root: &Path, accts: &[Account]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = [
        "etc/passwd",
        "etc/group",
        "etc/shadow",
        "etc/gshadow",
        "etc/sudoers",
        "etc/ld.so.preload",
    ]
    .iter()
    .map(|r| at(root, r))
    .collect();
    v.extend(list_dir(&at(root, "etc/sudoers.d")));
    v.extend(authorized_keys_files(root, accts));
    v
}

/// `~/.ssh/authorized_keys{,2}` for root and login users.
pub fn authorized_keys_files(root: &Path, accts: &[Account]) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for h in homes(root, accts) {
        v.push(h.join(".ssh/authorized_keys"));
        v.push(h.join(".ssh/authorized_keys2"));
    }
    v
}

/// systemd units / timers, cron, rc and autostart files.
pub fn persistence_files(root: &Path, accts: &[Account]) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for d in [
        "etc/systemd/system",
        "etc/systemd/user",
        "usr/lib/systemd/system",
        "usr/lib/systemd/user",
        "etc/cron.d",
        "etc/cron.hourly",
        "etc/cron.daily",
        "etc/cron.weekly",
        "etc/cron.monthly",
        "etc/profile.d",
        "etc/xdg/autostart",
    ] {
        walk(&at(root, d), 2, &mut v);
    }
    for f in ["etc/crontab", "etc/rc.local", "etc/ld.so.conf"] {
        let p = at(root, f);
        if p.exists() {
            v.push(p);
        }
    }
    v.extend(crontab_files(root));
    for h in homes(root, accts) {
        walk(&h.join(".config/systemd/user"), 2, &mut v);
        walk(&h.join(".config/autostart"), 0, &mut v);
    }
    v.sort();
    v.dedup();
    v
}

/// Files whose baseline copy is kept (not package-owned /usr/lib units).
pub fn backup_worthy(root: &Path, p: &Path) -> bool {
    !p.starts_with(at(root, "usr/lib"))
}

/// `etc/crontab` and per-user spool crontabs.
pub fn crontab_files(root: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let c = at(root, "etc/crontab");
    if c.is_file() {
        v.push(c);
    }
    v.extend(
        list_dir(&at(root, "var/spool/cron"))
            .into_iter()
            .filter(|p| p.is_file()),
    );
    v
}

/// Meaningful crontab lines (no blanks / comments).
pub fn cron_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .map(str::to_string)
        .collect()
}

const SUID_DIRS: &[&str] = &[
    "usr/bin",
    "usr/sbin",
    "usr/lib",
    "usr/libexec",
    "usr/local",
    "opt",
    "tmp",
    "var/tmp",
    "dev/shm",
    "home",
    "srv",
    "root",
];

/// Set-uid / set-gid regular files (bounded by `max` entries visited).
pub fn suid_walk(root: &Path, max: usize) -> BTreeSet<String> {
    // Only the unix branch below inserts into `out`.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut out = BTreeSet::new();
    let mut seen = 0usize;
    let mut stack: Vec<PathBuf> = SUID_DIRS.iter().map(|d| at(root, d)).collect();
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            seen += 1;
            if seen > max {
                return out;
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if let Ok(m) = e.metadata() {
                    if m.is_file() && m.mode() & 0o6000 != 0 {
                        out.insert(key(&e.path()));
                    }
                }
            }
        }
    }
    out
}

/// One listening socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener {
    /// `tcp` / `udp`.
    pub proto: &'static str,
    /// Port.
    pub port: u16,
    /// Bound to loopback only.
    pub loopback: bool,
    /// Socket inode.
    pub inode: u64,
}

/// Listening sockets from `proc/net/{tcp,tcp6,udp,udp6}`, keyed `tcp:any:22`.
pub fn listeners(root: &Path) -> BTreeMap<String, Listener> {
    let mut out = BTreeMap::new();
    for (file, proto, state) in [
        ("proc/net/tcp", "tcp", "0A"),
        ("proc/net/tcp6", "tcp", "0A"),
        ("proc/net/udp", "udp", "07"),
        ("proc/net/udp6", "udp", "07"),
    ] {
        let Ok(t) = std::fs::read_to_string(at(root, file)) else {
            continue;
        };
        for l in t.lines().skip(1) {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 10 || f[3] != state {
                continue;
            }
            let Some((addr, port)) = f[1].split_once(':') else {
                continue;
            };
            let Ok(port) = u16::from_str_radix(port, 16) else {
                continue;
            };
            let loopback = if addr.len() == 8 {
                addr.ends_with("7F")
            } else {
                addr == "00000000000000000000000001000000"
                    || addr.starts_with("0000000000000000FFFF0000") && addr.ends_with("7F")
            };
            let inode = f[9].parse().unwrap_or(0);
            let k = format!("{proto}:{}:{port}", if loopback { "lo" } else { "any" });
            out.entry(k).or_insert(Listener {
                proto,
                port,
                loopback,
                inode,
            });
        }
    }
    out
}

/// Binaries whose hashes the baseline keeps.
pub fn critical_binaries(root: &Path) -> Vec<PathBuf> {
    [
        "sudo",
        "su",
        "passwd",
        "login",
        "ssh",
        "sshd",
        "ls",
        "ps",
        "ss",
        "netstat",
        "top",
        "bash",
        "sh",
        "systemctl",
        "find",
        "grep",
        "lsmod",
        "modprobe",
        "kill",
        "id",
        "crontab",
        "pacman",
        "pkexec",
        "mount",
    ]
    .iter()
    .map(|b| at(root, &format!("usr/bin/{b}")))
    .filter(|p| p.is_file())
    .collect()
}

/// Packages `pacman -Qkk` checks on a full scan.
pub const CRITICAL_PACKAGES: &[&str] = &[
    "sudo",
    "shadow",
    "pam",
    "openssh",
    "coreutils",
    "util-linux",
    "procps-ng",
    "iproute2",
    "systemd",
    "glibc",
    "bash",
    "findutils",
    "grep",
    "polkit",
    "kmod",
    "pacman",
];

/// One process as seen in `proc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    /// pid.
    pub pid: u32,
    /// `comm`.
    pub comm: String,
    /// `exe` link target (may end in ` (deleted)`).
    pub exe: Option<String>,
    /// Kernel start time (0 if unreadable).
    pub start: u64,
}

/// Visible pids under `proc`.
pub fn visible_pids(root: &Path) -> BTreeSet<u32> {
    std::fs::read_dir(at(root, "proc"))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str().and_then(|s| s.parse().ok()))
                .collect()
        })
        .unwrap_or_default()
}

/// `proc/<pid>/stat` start time.
pub fn start_time(root: &Path, pid: u32) -> u64 {
    std::fs::read_to_string(at(root, &format!("proc/{pid}/stat")))
        .ok()
        .and_then(|s| {
            let rest = &s[s.rfind(')')? + 1..];
            rest.split_whitespace().nth(19)?.parse().ok()
        })
        .unwrap_or(0)
}

/// Processes under `proc`.
pub fn processes(root: &Path) -> Vec<Proc> {
    visible_pids(root)
        .into_iter()
        .map(|pid| {
            let d = at(root, &format!("proc/{pid}"));
            Proc {
                pid,
                comm: std::fs::read_to_string(d.join("comm"))
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                exe: std::fs::read_link(d.join("exe"))
                    .ok()
                    .map(|p| p.to_string_lossy().into_owned()),
                start: start_time(root, pid),
            }
        })
        .collect()
}

fn tmp_path(p: &str) -> bool {
    TMP_DIRS.iter().any(|t| p.starts_with(t))
}

const TMP_DIRS: [&str; 3] = ["/tmp/", "/dev/shm/", "/var/tmp/"];

/// Runs every detector against `base`. `full` adds the slow ones (SUID
/// walk, hidden-pid sweep, `pacman -Qkk`).
pub fn scan(
    root: &Path,
    dir: &Path,
    base: &Baseline,
    cfg: &HostDefenseConfig,
    probe: &dyn HostProbe,
    full: bool,
) -> Vec<Finding> {
    let mut out = Vec::new();
    let accts = accounts(root);
    access_checks(root, &accts, full || !base.suid_done, &mut out);
    kernel(root, base, &mut out);
    preload(root, &mut out);
    let procs = processes(root);
    env_preload(root, &procs, &mut out);
    suspicious_exe(&procs, &mut out);
    account_files(root, dir, base, &accts, &mut out);
    persistence(root, dir, base, &accts, &mut out);
    cron(root, base, &mut out);
    listen(root, base, &mut out);
    binaries(root, base, &mut out);
    auth_failures(root, cfg, probe, &mut out);
    if full || !base.suid_done {
        suid(root, base, cfg, &mut out);
        hidden(root, cfg, probe, &mut out);
        pacman(probe, &mut out);
    }
    out.sort_by(|a, b| b.severity.cmp(&a.severity).then(a.subject.cmp(&b.subject)));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

/// Unknown modules and new taint flags.
pub fn kernel(root: &Path, base: &Baseline, out: &mut Vec<Finding>) {
    let new_taint = taint(root) & !base.taint;
    let mut bad_taint = false;
    let mut words = Vec::new();
    for (bit, ch, what, bad) in TAINT {
        if new_taint & (1u64 << bit) != 0 {
            words.push(format!("{ch}: {what}"));
            bad_taint |= *bad;
        }
    }
    for m in modules(root).difference(&base.modules) {
        out.push(Finding::new(
            K::KernelModule,
            if bad_taint { S::Critical } else { S::High },
            m.clone(),
            format!("New kernel module \"{m}\""),
            format!(
                "The kernel module \"{m}\" was not loaded when the baseline was made. Rootkits often hide as kernel modules. If you just plugged in hardware or installed a driver, this is expected; otherwise unload it and blacklist it."
            ),
            vec![
                Remedy::Rmmod {
                    module: m.clone(),
                    blacklist: false,
                },
                Remedy::Rmmod {
                    module: m.clone(),
                    blacklist: true,
                },
            ],
        ));
    }
    if !words.is_empty() {
        out.push(Finding::new(
            K::KernelTaint,
            if bad_taint { S::High } else { S::Low },
            format!("taint:{new_taint}"),
            "The kernel is newly tainted",
            format!(
                "Since the baseline the kernel recorded: {}. Force-loaded, out-of-tree or unsigned modules are how kernel rootkits get in. A reboot clears taint; check which module did it first.",
                words.join("; ")
            ),
            vec![],
        ));
    }
}

/// `/etc/ld.so.preload` entries (every program loads them).
pub fn preload(root: &Path, out: &mut Vec<Finding>) {
    let file = at(root, "etc/ld.so.preload");
    let Ok(t) = std::fs::read_to_string(&file) else {
        return;
    };
    for e in t
        .split(|c: char| c.is_whitespace() || c == ':')
        .filter(|e| !e.is_empty() && !e.starts_with('#'))
    {
        out.push(Finding::new(
            K::LdPreloadFile,
            S::Critical,
            format!("{}:{e}", file.display()),
            format!("Preloaded library {e}"),
            format!(
                "/etc/ld.so.preload makes every program on the system load \"{e}\" first. Arch never ships this file; user-space rootkits use it to hide files and processes. Remove the entry (a backup is kept) unless you put it there yourself."
            ),
            vec![Remedy::RemovePreloadEntry {
                file: file.clone(),
                entry: e.to_string(),
            }],
        ));
    }
}

/// `LD_PRELOAD` in readable process environments.
pub fn env_preload(root: &Path, procs: &[Proc], out: &mut Vec<Finding>) {
    for p in procs {
        let Ok(env) = std::fs::read(at(root, &format!("proc/{}/environ", p.pid))) else {
            continue;
        };
        for kv in env.split(|b| *b == 0) {
            let Some(v) = kv.strip_prefix(b"LD_PRELOAD=") else {
                continue;
            };
            let v = String::from_utf8_lossy(v).to_string();
            if v.trim().is_empty() {
                continue;
            }
            let system = v.split([' ', ':']).all(|l| l.starts_with("/usr/lib/"));
            out.push(Finding::new(
                K::LdPreloadEnv,
                if system { S::Low } else { S::High },
                format!("{}:{}:{v}", p.pid, p.comm),
                format!("{} (pid {}) runs with LD_PRELOAD", p.comm, p.pid),
                format!(
                    "\"{}\" was started with LD_PRELOAD={v}, so that library runs inside it and can read or change what it does. Some games and overlays do this on purpose; a library outside /usr/lib is suspicious.",
                    p.comm
                ),
                vec![Remedy::Kill {
                    pid: p.pid,
                    start: p.start,
                }],
            ));
        }
    }
}

/// Processes running from deleted binaries or temp folders.
pub fn suspicious_exe(procs: &[Proc], out: &mut Vec<Finding>) {
    for p in procs {
        let Some(exe) = &p.exe else { continue };
        let deleted = exe.ends_with(" (deleted)");
        let path = exe.trim_end_matches(" (deleted)");
        let tmp = tmp_path(path);
        if !deleted && !tmp {
            continue;
        }
        let mut remedies = vec![Remedy::Kill {
            pid: p.pid,
            start: p.start,
        }];
        if tmp && !deleted {
            remedies.push(Remedy::Quarantine { path: path.into() });
        }
        let (sev, why) = match (deleted, tmp) {
            (true, true) => (S::Critical, "runs from a temp folder and its file was deleted — a classic way malware hides"),
            (false, true) => (S::High, "runs from a temp folder (/tmp, /var/tmp or /dev/shm), where normal programs are never installed"),
            _ => (S::Medium, "runs from a file that was deleted after it started. After a system update this is normal until you restart the program; otherwise it can be malware covering its tracks"),
        };
        out.push(Finding::new(
            K::SuspiciousExe,
            sev,
            format!("{}:{path}", p.pid),
            format!(
                "{} (pid {}) {}",
                p.comm,
                p.pid,
                if deleted {
                    "runs a deleted binary"
                } else {
                    "runs from a temp folder"
                }
            ),
            format!("\"{}\" ({path}) {why}.", p.comm),
            remedies,
        ));
    }
}

fn revert_or_quarantine(dir: &Path, p: &Path, existed: bool) -> Vec<Remedy> {
    let mut r = Vec::new();
    if existed && backup_copy(dir, p).is_file() {
        r.push(Remedy::RevertFromBaseline { path: p.into() });
    }
    if !existed && p.exists() {
        r.push(Remedy::Quarantine { path: p.into() });
    }
    r
}

/// Account files, sudoers, authorized_keys, new / uid-0 accounts.
pub fn account_files(
    root: &Path,
    dir: &Path,
    base: &Baseline,
    accts: &[Account],
    out: &mut Vec<Finding>,
) {
    let mut paths = watched_files(root, accts);
    paths.extend(base.files.keys().map(PathBuf::from));
    paths.sort();
    paths.dedup();
    let preload_file = at(root, "etc/ld.so.preload");
    for p in paths {
        if p == preload_file {
            continue;
        }
        let k = key(&p);
        let now = FileSig::of(&p);
        let was = base.files.get(&k);
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ak = name.starts_with("authorized_keys");
        let state = match (was, &now) {
            (None, Some(_)) => "was added",
            (Some(_), None) => "was removed",
            (Some(a), Some(b)) if a.changed(b) => "changed",
            _ => continue,
        };
        let (kind, sev, explain) = if ak {
            (
                K::AuthorizedKeys,
                S::High,
                format!("{} {state} since the baseline. Every key in it can log in over SSH as that user without a password. Attackers add their key here to keep access. Revert it unless you added a key yourself.", p.display()),
            )
        } else if k.contains("sudoers") {
            (
                K::AccountFile,
                S::High,
                format!("{} {state} since the baseline. sudoers decides who may run commands as root; a new rule is a common way to keep root access.", p.display()),
            )
        } else {
            (
                K::AccountFile,
                if name == "shadow" || name == "gshadow" { S::Medium } else { S::High },
                format!("{} {state} since the baseline. It changes when accounts or passwords change. If you did not add a user or change a password, look at it now.", p.display()),
            )
        };
        out.push(Finding::new(
            kind,
            sev,
            k.clone(),
            format!("{name} {state}"),
            explain,
            revert_or_quarantine(dir, &p, was.is_some()),
        ));
    }
    for a in accts {
        if a.uid == 0 && a.name != "root" {
            out.push(Finding::new(
                K::Uid0Account,
                S::Critical,
                a.name.clone(),
                format!("Second root account \"{}\"", a.name),
                format!("The account \"{}\" has user id 0, which makes it root. Arch has exactly one root account; an extra one is a backdoor. Lock it now.", a.name),
                vec![Remedy::LockAccount { user: a.name.clone() }],
            ));
        } else if !base.accounts.contains_key(&a.name) {
            let login = !a.shell.ends_with("nologin") && !a.shell.ends_with("false");
            out.push(Finding::new(
                K::NewAccount,
                if login { S::High } else { S::Low },
                a.name.clone(),
                format!("New account \"{}\"", a.name),
                format!(
                    "The account \"{}\" (uid {}, shell {}) did not exist at the baseline.{}",
                    a.name,
                    a.uid,
                    a.shell,
                    if login {
                        " It can log in. If you did not create it, lock it."
                    } else {
                        " It can't log in (a package may have added it)."
                    }
                ),
                vec![Remedy::LockAccount {
                    user: a.name.clone(),
                }],
            ));
        }
    }
}

fn unit_remedies(root: &Path, p: &Path) -> Vec<Remedy> {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut r = Vec::new();
    if name.ends_with(".service")
        || name.ends_with(".timer")
        || name.ends_with(".socket")
        || name.ends_with(".path")
    {
        let user = !p.starts_with(at(root, "etc/systemd/system"))
            && !p.starts_with(at(root, "usr/lib/systemd/system"));
        r.push(Remedy::DisableUnit {
            unit: name.clone(),
            mask: false,
            user,
        });
        r.push(Remedy::DisableUnit {
            unit: name,
            mask: true,
            user,
        });
    }
    r
}

/// New / changed units, timers, cron, rc and autostart files.
pub fn persistence(
    root: &Path,
    dir: &Path,
    base: &Baseline,
    accts: &[Account],
    out: &mut Vec<Finding>,
) {
    for p in persistence_files(root, accts) {
        let k = key(&p);
        let Some(now) = FileSig::of(&p) else { continue };
        let was = base.persistence.get(&k);
        let state = match was {
            None => "new",
            Some(a) if a.changed(&now) => "changed",
            _ => continue,
        };
        let body = std::fs::read_to_string(&p).unwrap_or_default();
        let shady = [
            "/tmp/",
            "/dev/shm/",
            "/var/tmp/",
            "curl ",
            "wget ",
            "base64",
            "nc ",
            "bash -i",
        ]
        .iter()
        .any(|s| body.contains(s));
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut remedies = unit_remedies(root, &p);
        remedies.extend(revert_or_quarantine(dir, &p, was.is_some()));
        out.push(Finding::new(
            K::Persistence,
            if shady { S::High } else { S::Medium },
            k.clone(),
            format!("{state} autostart: {name}"),
            format!(
                "{} is {state} since the baseline. Files here start programs at boot, login or on a timer, so malware puts itself here to survive reboots.{} If you didn't install or enable something, disable or quarantine it.",
                p.display(),
                if shady { " It mentions a temp folder or a download/shell trick, which is suspicious." } else { "" }
            ),
            remedies,
        ));
    }
}

/// New crontab lines.
pub fn cron(root: &Path, base: &Baseline, out: &mut Vec<Finding>) {
    for f in crontab_files(root) {
        let k = key(&f);
        let Ok(t) = std::fs::read_to_string(&f) else {
            continue;
        };
        let old: BTreeSet<&String> = base
            .cron_lines
            .get(&k)
            .map(|v| v.iter().collect())
            .unwrap_or_default();
        for l in cron_lines(&t) {
            if old.contains(&l) {
                continue;
            }
            out.push(Finding::new(
                K::CronEntry,
                if TMP_DIRS.iter().any(|t| l.contains(t)) || l.contains("curl") || l.contains("wget") { S::High } else { S::Medium },
                format!("{k}:{l}"),
                format!("New cron line in {}", f.display()),
                format!("This line was added to {} since the baseline and runs on a schedule: `{l}`. Malware uses cron to come back after it is removed. Remove the line (the file is backed up) unless you added it.", f.display()),
                vec![Remedy::RemoveCronEntry { file: f.clone(), line: l.clone() }],
            ));
        }
    }
}

fn pid_for_inode(root: &Path, inode: u64) -> Option<(u32, u64)> {
    if inode == 0 {
        return None;
    }
    let want = format!("socket:[{inode}]");
    for pid in visible_pids(root) {
        for fd in list_dir(&at(root, &format!("proc/{pid}/fd"))) {
            if std::fs::read_link(&fd)
                .map(|l| l.to_string_lossy() == want)
                .unwrap_or(false)
            {
                return Some((pid, start_time(root, pid)));
            }
        }
    }
    None
}

/// Listening sockets not in the baseline.
pub fn listen(root: &Path, base: &Baseline, out: &mut Vec<Finding>) {
    for (k, l) in listeners(root) {
        if base.listeners.contains(&k) {
            continue;
        }
        let mut remedies = Vec::new();
        if !l.loopback {
            remedies.push(Remedy::BlockPort {
                proto: l.proto.into(),
                port: l.port,
            });
        }
        if let Some((pid, start)) = pid_for_inode(root, l.inode) {
            remedies.push(Remedy::Kill { pid, start });
        }
        out.push(Finding::new(
            K::Listener,
            if l.loopback { S::Low } else { S::Medium },
            k.clone(),
            format!("New {} listener on port {}", l.proto.to_uppercase(), l.port),
            format!(
                "Something started listening on {} port {}{} since the baseline. Backdoors listen for their owner to connect.{}",
                l.proto.to_uppercase(),
                l.port,
                if l.loopback { " (this machine only)" } else { " on every network" },
                if l.loopback { "" } else { " If you didn't start a server, block the port and stop the program." }
            ),
            remedies,
        ));
    }
}

/// Critical binaries whose hash changed.
pub fn binaries(root: &Path, base: &Baseline, out: &mut Vec<Finding>) {
    let _ = root;
    for (p, h) in &base.binaries {
        let now = sha256::file_hex(Path::new(p));
        if now.is_none() {
            let why = match std::fs::File::open(p) {
                Err(e) => format!("{p} can't be read: {e}"),
                Ok(_) => format!("{p} could not be hashed"),
            };
            out.push(could_not_check(format!("hash:{p}"), p, why));
            continue;
        }
        if now.as_deref() == Some(h.as_str()) {
            continue;
        }
        out.push(Finding::new(
            K::BinaryHash,
            S::Low,
            p.clone(),
            format!("{p} changed since the baseline"),
            format!("The system program {p} is different from when the baseline was made. After a pacman update that is normal (re-baseline afterwards). Without an update, a replaced system program is a sign of a rootkit; the full scan also checks it with pacman -Qkk."),
            vec![],
        ));
    }
}

/// Bursts of authentication failures (journal, or `var/log/auth.log`).
pub fn auth_failures(
    root: &Path,
    cfg: &HostDefenseConfig,
    probe: &dyn HostProbe,
    out: &mut Vec<Finding>,
) {
    let window = cfg.interval_s.max(600);
    let argv: Vec<String> = [
        "journalctl".to_string(),
        "-q".into(),
        "--no-pager".into(),
        "-o".into(),
        "short-unix".into(),
        format!("--since=-{window}s"),
        "SYSLOG_FACILITY=4".into(),
        "SYSLOG_FACILITY=10".into(),
    ]
    .to_vec();
    let journal = match probe.read_only_checked(&argv) {
        ProbeOutput::Ran {
            text,
            code: Some(0),
        } if !text.contains("insufficient permissions")
            && !text.contains("not seeing messages") =>
        {
            Some(text)
        }
        _ => None,
    };
    let text = match journal {
        Some(t) => t,
        None => match read_opt(&at(root, "var/log/auth.log")) {
            Ok(Some(t)) => t,
            Ok(None) => {
                out.push(could_not_check(
                    "auth-log",
                    "failed logins",
                    "journalctl could not be read and there is no var/log/auth.log",
                ));
                return;
            }
            Err(e) => {
                out.push(could_not_check(
                    "auth-log",
                    "failed logins",
                    format!("journalctl could not be read and var/log/auth.log can't be read: {e}"),
                ));
                return;
            }
        },
    };
    let pats = [
        "authentication failure",
        "Failed password",
        "FAILED SU",
        "Invalid user",
        "incorrect password attempt",
        "FAILED LOGIN",
    ];
    let n = text
        .lines()
        .filter(|l| pats.iter().any(|p| l.contains(p)))
        .count();
    if n >= cfg.auth_burst_threshold.max(1) {
        let ssh = text.contains("sshd");
        let mut remedies = Vec::new();
        if ssh {
            remedies.push(Remedy::BlockPort {
                proto: "tcp".into(),
                port: 22,
            });
        }
        out.push(Finding::new(
            K::AuthFailures,
            if n >= cfg.auth_burst_threshold.max(1) * 4 { S::Critical } else { S::High },
            format!("auth-burst:{}", n / cfg.auth_burst_threshold.max(1)),
            format!("{n} failed logins in {} minutes", window / 60),
            format!(
                "There were {n} failed password / login attempts in the last {} minutes{}. That looks like someone guessing passwords. Make sure your password is strong{}.",
                window / 60,
                if ssh { ", some over SSH" } else { "" },
                if ssh { " and consider blocking SSH (port 22)" } else { "" }
            ),
            remedies,
        ));
    }
}

/// New SUID / SGID files.
pub fn suid(root: &Path, base: &Baseline, cfg: &HostDefenseConfig, out: &mut Vec<Finding>) {
    if !base.suid_done {
        return;
    }
    for p in suid_walk(root, cfg.max_walk_entries).difference(&base.suid) {
        let rel = p.strip_prefix(&key(root)).unwrap_or(p);
        let rel = format!("/{}", rel.trim_start_matches('/'));
        let risky = tmp_path(&rel) || rel.starts_with("/home/") || rel.starts_with("/root/");
        out.push(Finding::new(
            K::SuidBinary,
            if risky { S::Critical } else { S::High },
            p.clone(),
            format!("New set-uid/set-gid file {rel}"),
            format!("{rel} runs with its owner's rights (often root) no matter who starts it, and it is new since the baseline. Attackers leave such a file behind to get root back. Quarantine it unless a package you just installed owns it."),
            vec![Remedy::Quarantine { path: PathBuf::from(p) }],
        ));
    }
}

/// Most pids the hidden-process sweep probes, whatever the settings say.
pub const SWEEP_HARD_CAP: u32 = 65_536;

/// Pids `kill(pid, 0)` knows about that `proc` doesn't list.
pub fn hidden(root: &Path, cfg: &HostDefenseConfig, probe: &dyn HostProbe, out: &mut Vec<Finding>) {
    let visible = visible_pids(root);
    let pid_max: u32 = std::fs::read_to_string(at(root, "proc/sys/kernel/pid_max"))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(32768);
    // Keep the sweep light: never probe more than SWEEP_HARD_CAP pids.
    let top = pid_max.min(cfg.hidden_sweep_max_pid).min(SWEEP_HARD_CAP);
    if top < pid_max {
        out.push(Finding::new(
            K::CouldNotCheck,
            S::Info,
            "hidden-sweep-partial",
            "Hidden-process sweep was partial",
            format!(
                "Only process ids 1 to {top} of {pid_max} were checked for hidden processes, to keep the scan light. A hidden process with a higher id would not be seen, so this is not a clean result for those ids."
            ),
            vec![],
        ));
    }
    let mut candidates = Vec::new();
    for pid in 1..=top {
        if !visible.contains(&pid) && probe.pid_alive(pid) {
            candidates.push(pid);
        }
    }
    if candidates.is_empty() {
        return;
    }
    let again = visible_pids(root);
    for pid in candidates {
        if again.contains(&pid) || !probe.pid_alive(pid) {
            continue;
        }
        // Threads answer kill(0) but aren't listed: a readable status with
        // Tgid != pid is a thread, not a hidden process.
        let status = std::fs::read_to_string(at(root, &format!("proc/{pid}/status"))).ok();
        let tgid = status.as_deref().and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("Tgid:"))
                .and_then(|v| v.trim().parse::<u32>().ok())
        });
        if matches!(tgid, Some(t) if t != pid) {
            continue;
        }
        out.push(Finding::new(
            K::HiddenProcess,
            S::Critical,
            format!("pid:{pid}"),
            format!("Hidden process {pid}"),
            format!("Process {pid} exists (the kernel answers for it) but is missing from the process list. Hiding processes is what rootkits do. Stopping it may not be enough: boot from a trusted USB and check the system."),
            vec![Remedy::Kill { pid, start: start_time(root, pid) }],
        ));
    }
}

/// `pacman -Qkk` mismatches for critical packages.
pub fn pacman(probe: &dyn HostProbe, out: &mut Vec<Finding>) {
    let mut argv = vec!["pacman".to_string(), "-Qkk".into()];
    argv.extend(CRITICAL_PACKAGES.iter().map(|s| s.to_string()));
    let text = match probe.read_only_checked(&argv) {
        ProbeOutput::Unavailable(why) => {
            out.push(could_not_check(
                "pacman",
                "package integrity (pacman -Qkk)",
                format!("pacman could not be run: {why}"),
            ));
            return;
        }
        ProbeOutput::Ran { text, code } => {
            // pacman -Qkk exits non-zero when it finds mismatches; that is a result.
            // Any other failure (no such tool, database error) is "couldn't check".
            let failed = code != Some(0) && !text.contains("warning:");
            if failed {
                let last = text
                    .trim()
                    .lines()
                    .rev()
                    .find(|l| !l.starts_with("[exit"))
                    .unwrap_or("")
                    .trim()
                    .to_string();
                out.push(could_not_check(
                    "pacman",
                    "package integrity (pacman -Qkk)",
                    format!("pacman -Qkk did not finish normally (exit {code:?}) {last}"),
                ));
                return;
            }
            text
        }
    };
    for l in text.lines() {
        if l.starts_with("backup file:") {
            continue;
        }
        let Some(rest) = l.strip_prefix("warning: ") else {
            continue;
        };
        let checksum = rest.contains("checksum mismatch");
        let size = rest.contains("Size mismatch");
        if !checksum && !size {
            continue;
        }
        let mut parts = rest.splitn(2, ": ");
        let pkg = parts.next().unwrap_or("").to_string();
        let what = parts.next().unwrap_or("").to_string();
        let path = what.split(" (").next().unwrap_or("").to_string();
        let bin = path.contains("/bin/") || path.contains("/lib/");
        out.push(Finding::new(
            K::PackageIntegrity,
            if bin { S::High } else { S::Medium },
            path.clone(),
            format!("{path} doesn't match package {pkg}"),
            format!("pacman says {path} from package {pkg} differs from what was installed ({}). A system file changed outside pacman can mean it was replaced by malware. Reinstalling the package (pacman -S {pkg}) puts the original back.", if checksum { "checksum mismatch" } else { "size mismatch" }),
            vec![],
        ));
    }
}
