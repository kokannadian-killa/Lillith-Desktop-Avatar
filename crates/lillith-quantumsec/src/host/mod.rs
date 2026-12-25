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

//!
//! # Entry point for the desktop Security section
//!
//! Everything a UI needs is on [`remedy::HostDefense`]:
//!
//! - [`HostDefense::open_default()`]: the real machine (`/`), data under
//!   `~/.biotek/quantumsec/host-defense`. [`HostDefense::new`] takes a fixture
//!   root, data folder, runner and probe (tests).
//! - [`HostDefense::scan(full)`]: read-only scan; returns [`Finding`]s (also saved
//!   to `findings.json`). The first run only records the baseline and returns none.
//!   A corrupt, tampered or deleted baseline gives one [`FindingKind::BaselineDamaged`]
//!   finding and is never rebuilt; checks that could not run give
//!   [`FindingKind::CouldNotCheck`] findings, never a clean result.
//! - [`HostDefense::last_findings(dir)`]: findings of the last scan.
//! - [`Finding::remedies`]: the [`Remedy`]s offered for a finding.
//! - [`HostDefense::plan(&remedy)`]: a [`remedy::RemedyPlan`] that changes nothing.
//!   Show [`RemedyPlan::command_line()`] (exact command) and
//!   [`RemedyPlan::detail_block()`] on the blood-seal card.
//! - Consent: [`crate::ConsentLog::approve(&plan.proposal())`] gives the token after
//!   the click; build [`remedy::RemedyApproval`] with that token and a
//!   [`lillith_core::soul_contract::ClickConfirm::pointer_clicked`] carrying
//!   [`RemedyPlan::fingerprint`].
//! - [`HostDefense::apply(&plan, Some(approval))`]: runs only with an approval whose
//!   token is sealed for this plan's exact command and whose click matches the
//!   fingerprint; otherwise it returns an error and audits "refused".
//! - [`HostDefense::baseline_status()`], [`HostDefense::rebaseline()`] (only after the
//!   user reviewed the findings), [`HostDefense::audit_tail(n)`],
//!   [`HostDefense::quarantine_list()`], [`HostDefense::last_undoable()`],
//!   [`HostDefense::purge_request(id)`] (hands permanent deletion to the Signed tier).
//! - [`monitor::spawn(hd, on_new)`]: opt-in background monitor (off unless
//!   [`HostDefenseConfig::enabled`]); returns `None` when not opted in.
//!
//! Nothing in the app calls this module yet.

pub mod baseline;
pub mod detect;
pub mod monitor;
pub mod remedy;
pub mod sha256;

#[cfg(test)]
mod tests;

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
    /// A check could not run (unreadable file or folder, missing tool, failed command).
    CouldNotCheck,
    /// The saved baseline is corrupt, tampered with, or was deleted.
    BaselineDamaged,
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

    /// Save to `dir/config.json` (folder `0700`, file `0600`).
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        baseline::ensure_private_dir(dir)?;
        let s = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        baseline::write_private(&dir.join("config.json"), s.as_bytes())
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
    /// Run a read-only command and say how it ended, so a missing tool or a
    /// failed command is reported as "couldn't check" instead of "clean".
    fn read_only_checked(&self, argv: &[String]) -> ProbeOutput {
        match self.read_only(argv) {
            Some(text) => ProbeOutput::Ran {
                text,
                code: Some(0),
            },
            None => ProbeOutput::Unavailable("the command could not be run".into()),
        }
    }
}

/// How a read-only probe command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutput {
    /// It ran. `code` is its exit code (`None` when it was stopped or timed out).
    Ran {
        /// Combined output, including the trailing status line.
        text: String,
        /// Exit code.
        code: Option<i32>,
    },
    /// It could not be started (missing tool, permission denied).
    Unavailable(String),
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
        match self.read_only_checked(argv) {
            ProbeOutput::Ran { text, .. } => Some(text),
            ProbeOutput::Unavailable(_) => None,
        }
    }

    fn read_only_checked(&self, argv: &[String]) -> ProbeOutput {
        let Some((first, rest)) = argv.split_first() else {
            return ProbeOutput::Unavailable("empty command".into());
        };
        let mut c = lillith_core::proc::command(first);
        c.args(rest);
        match lillith_core::access::commands::run_child(
            c,
            std::time::Duration::from_secs(60),
            4 << 20,
        ) {
            Ok(text) => {
                let code = exit_code(&text);
                ProbeOutput::Ran { text, code }
            }
            Err(e) => ProbeOutput::Unavailable(format!("{first}: {e}")),
        }
    }
}

/// Exit code from the trailing `[exit N]` line `run_child` adds (`None` if stopped / timed out).
pub fn exit_code(text: &str) -> Option<i32> {
    let last = text.trim_end().lines().last()?.trim();
    last.strip_prefix("[exit ")?.strip_suffix(']')?.parse().ok()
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

pub use baseline::{Baseline, BaselineStatus, FileSig};
pub use remedy::{AuditEntry, HostDefense, RemedyApproval, RemedyError, RemedyPlan, Step};
