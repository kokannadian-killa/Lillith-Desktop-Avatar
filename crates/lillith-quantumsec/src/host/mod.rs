//! # Host defense (Arch slice)
//!
//! A **read-only** monitor for root-level invasions on this machine plus a
//! set of **consent-gated remedies**. Nothing here talks to the network and
//! nothing is sent anywhere: the baseline, findings, backups, quarantine and
//! the audit log all live under `~/.biotek/quantumsec/host-defense/`.
//!
//! - [`baseline::Baseline`] is created on the first scan and kept locally.
//! - [`detect::scan`] compares the live system with it and returns
//!   [`Finding`]s, each with a [`Severity`] and a plain-words explanation.
//! - [`remedy::RemedyPlan`] lays out the exact command(s) a fix would run.
//!   [`remedy::HostDefense::apply`] refuses to run anything without a
//!   [`remedy::RemedyApproval`]: a blood-seal [`crate::ConsentToken`] for
//!   that plan *and* the mouse [`lillith_core::soul_contract::ClickConfirm`]
//!   bound to the plan's fingerprint (the existing Confirm tier). Permanent
//!   deletion of a quarantined item is never done here: it is handed to the
//!   existing Signed-tier delete ([`lillith_core::access::plan::PlanRequest::Delete`]).
//! - Root steps go through `pkexec` (the same polkit path the rest of
//!   Lillith uses), run by the existing [`lillith_core::access::commands::run_child`].
//!
//! The monitor is opt-in ([`HostDefenseConfig::enabled`], default off) with
//! an interval and a CPU budget ([`monitor`]). Windows and Android are
//! planned (see `docs/QUANTUMSEC-HOST-DEFENSE.md`).

pub mod baseline;
pub mod detect;
pub mod monitor;
pub mod remedy;
pub mod sha256;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How bad a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Severity {
    /// Worth knowing; probably fine.
    Info,
    /// Small change; check when convenient.
    Low,
    /// Unexpected; check soon.
    Medium,
    /// Typical of an intrusion; check now.
    High,
    /// Strong sign of a root-level compromise.
    Critical,
}

impl Severity {
    /// Upper-case label for cards and chat.
    pub fn label(self) -> &'static str {
        match self {
            Severity::Info => "INFO",
            Severity::Low => "LOW",
            Severity::Medium => "MEDIUM",
            Severity::High => "HIGH",
            Severity::Critical => "CRITICAL",
        }
    }
}

/// What a detector looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FindingKind {
    /// A kernel module that was not loaded when the baseline was made.
    KernelModule,
    /// New kernel taint flags.
    KernelTaint,
    /// A pid that answers `kill(pid, 0)` but is missing from `/proc`.
    HiddenProcess,
    /// `/etc/ld.so.preload` entries.
    LdPreloadFile,
    /// `LD_PRELOAD` in a running process's environment.
    LdPreloadEnv,
    /// passwd / group / shadow / sudoers (or sudoers.d) changed.
    AccountFile,
    /// A login account that is not in the baseline.
    NewAccount,
    /// A second account with uid 0.
    Uid0Account,
    /// A new set-uid / set-gid binary.
    SuidBinary,
    /// New or changed systemd unit / timer, cron or rc / autostart file.
    Persistence,
    /// A new cron line in a crontab.
    CronEntry,
    /// A listening socket that is not in the baseline.
    Listener,
    /// A process running from a deleted binary or from /tmp, /dev/shm.
    SuspiciousExe,
    /// authorized_keys added or changed.
    AuthorizedKeys,
    /// `pacman -Qkk` reports a modified package file.
    PackageIntegrity,
    /// A critical binary's hash differs from the baseline.
    BinaryHash,
    /// Many authentication failures in a short time.
    AuthFailures,
}

/// One remedy a finding offers (turned into a [`remedy::RemedyPlan`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Remedy {
    /// Move a file into the quarantine (manifest kept; restorable).
    Quarantine {
        /// File to move.
        path: PathBuf,
    },
    /// Put a quarantined file back where it was.
    RestoreQuarantine {
        /// Quarantine id.
        id: String,
    },
    /// Ask a process to quit (SIGTERM). `start` = kernel start time (0 = unknown).
    Kill {
        /// Process id.
        pid: u32,
        /// `/proc/<pid>/stat` start time, re-checked before the kill.
        start: u64,
    },
    /// `systemctl disable --now` (or `mask --now`) a unit.
    DisableUnit {
        /// Unit name (`foo.service`).
        unit: String,
        /// Mask instead of disable.
        mask: bool,
        /// A user unit (`systemctl --user`, no root).
        user: bool,
    },
    /// Remove one line from a crontab (file backed up first).
    RemoveCronEntry {
        /// Crontab file.
        file: PathBuf,
        /// Exact line.
        line: String,
    },
    /// Remove one entry from `/etc/ld.so.preload` (backed up first).
    RemovePreloadEntry {
        /// The preload file.
        file: PathBuf,
        /// Exact entry.
        entry: String,
    },
    /// `rmmod` a module, optionally also blacklisting it.
    Rmmod {
        /// Module name.
        module: String,
        /// Also write a modprobe.d blacklist file.
        blacklist: bool,
    },
    /// Put back the copy of a file saved with the baseline.
    RevertFromBaseline {
        /// File to revert.
        path: PathBuf,
    },
    /// Drop inbound traffic to a port with nftables (own table).
    BlockPort {
        /// `tcp` or `udp`.
        proto: String,
        /// Port number.
        port: u16,
    },
    /// Lock a login account (`usermod -L -e 1`).
    LockAccount {
        /// User name.
        user: String,
    },
    /// Undo the last applied remedy.
    UndoLast,
}

impl Remedy {
    /// Button text.
    pub fn button(&self) -> String {
        match self {
            Remedy::Quarantine { .. } => "Quarantine".into(),
            Remedy::RestoreQuarantine { .. } => "Restore".into(),
            Remedy::Kill { .. } => "Stop process".into(),
            Remedy::DisableUnit { mask: false, .. } => "Disable unit".into(),
            Remedy::DisableUnit { mask: true, .. } => "Mask unit".into(),
            Remedy::RemoveCronEntry { .. } => "Remove cron line".into(),
            Remedy::RemovePreloadEntry { .. } => "Remove preload entry".into(),
            Remedy::Rmmod {
                blacklist: false, ..
            } => "Unload module".into(),
            Remedy::Rmmod {
                blacklist: true, ..
            } => "Unload + blacklist".into(),
            Remedy::RevertFromBaseline { .. } => "Revert to baseline".into(),
            Remedy::BlockPort { .. } => "Block port".into(),
            Remedy::LockAccount { .. } => "Lock account".into(),
            Remedy::UndoLast => "Undo last fix".into(),
        }
    }
}

/// One thing the monitor noticed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Stable id (kind + subject).
    pub id: String,
    /// Detector.
    pub kind: FindingKind,
    /// How bad.
    pub severity: Severity,
    /// What it is about (path, pid, module, port…).
    pub subject: String,
    /// One-line title.
    pub title: String,
    /// Plain-words explanation (what it means, what to do).
    pub explain: String,
    /// Fixes offered (each needs a click on the blood seal).
    pub remedies: Vec<Remedy>,
}

impl Finding {
    /// Build a finding; the id is derived from `kind` and `subject`.
    pub fn new(
        kind: FindingKind,
        severity: Severity,
        subject: impl Into<String>,
        title: impl Into<String>,
        explain: impl Into<String>,
        remedies: Vec<Remedy>,
    ) -> Self {
        let subject = subject.into();
        let id = sha256::hex(format!("{kind:?}|{subject}").as_bytes())[..16].to_string();
        Self {
            id,
            kind,
            severity,
            subject,
            title: title.into(),
            explain: explain.into(),
            remedies,
        }
    }

    /// What Lillith says in chat about it.
    pub fn chat_line(&self) -> String {
        format!(
            "QuantumSec [{}] {}: {} Open Settings › QuantumSec › HOST_DEFENSE to fix it.",
            self.severity.label(),
            self.title,
            self.explain
        )
    }
}

/// Monitor settings (`host-defense/config.json`). Off by default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostDefenseConfig {
    /// Opt-in: the background monitor only runs when true.
    pub enabled: bool,
    /// Seconds between light scans.
    pub interval_s: u64,
    /// CPU budget in percent of one core (the loop stretches its sleep so a
    /// scan never uses more than this on average).
    pub cpu_budget_pct: u8,
    /// Every Nth scan is a full one (SUID walk, hidden-pid sweep, pacman -Qkk).
    pub full_every: u32,
    /// Most files the SUID walk visits per scan.
    pub max_walk_entries: usize,
    /// Highest pid the hidden-process sweep probes.
    pub hidden_sweep_max_pid: u32,
    /// Auth failures within the window that count as a burst.
    pub auth_burst_threshold: usize,
}

impl Default for HostDefenseConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_s: 300,
            cpu_budget_pct: 2,
            full_every: 12,
            max_walk_entries: 300_000,
            hidden_sweep_max_pid: 4_194_304,
            auth_burst_threshold: 5,
        }
    }
}

impl HostDefenseConfig {
    /// Load from `dir/config.json` (defaults when missing / bad).
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join("config.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Save to `dir/config.json`.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let s = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(dir.join("config.json"), s)
    }
}

/// `~/.biotek/quantumsec/host-defense` (never the legacy aether home).
pub fn default_dir() -> Option<PathBuf> {
    lillith_setup::biotek::biotek_home().map(|h| h.join("quantumsec").join("host-defense"))
}

/// What the detectors need from the live system that plain file reads
/// can't give. Tests swap in a fake.
pub trait HostProbe {
    /// Whether `kill(pid, 0)` says the pid exists (alive or not ours).
    fn pid_alive(&self, pid: u32) -> bool;
    /// Run a read-only command (pacman -Qkk, journalctl), `None` on failure.
    fn read_only(&self, argv: &[String]) -> Option<String>;
}

/// The real probe: `kill(pid, 0)` and read-only commands with a timeout.
#[derive(Debug, Default, Clone, Copy)]
pub struct LiveProbe;

impl HostProbe for LiveProbe {
    fn pid_alive(&self, pid: u32) -> bool {
        #[cfg(unix)]
        {
            if pid == 0 || pid > i32::MAX as u32 {
                return false;
            }
            // SAFETY: signal 0 only checks existence / permission.
            let r = unsafe { libc::kill(pid as libc::pid_t, 0) };
            if r == 0 {
                return true;
            }
            std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
        }
        #[cfg(not(unix))]
        {
            let _ = pid;
            false
        }
    }

    fn read_only(&self, argv: &[String]) -> Option<String> {
        let (first, rest) = argv.split_first()?;
        let mut c = lillith_core::proc::command(first);
        c.args(rest);
        lillith_core::access::commands::run_child(c, std::time::Duration::from_secs(60), 4 << 20)
            .ok()
    }
}

/// Current effective uid (0 on non-unix).
pub fn euid() -> u32 {
    #[cfg(unix)]
    {
        // SAFETY: geteuid never fails.
        unsafe { libc::geteuid() }
    }
    #[cfg(not(unix))]
    {
        0
    }
}

pub use baseline::{Baseline, FileSig};
pub use remedy::{AuditEntry, HostDefense, RemedyApproval, RemedyError, RemedyPlan, Step};
