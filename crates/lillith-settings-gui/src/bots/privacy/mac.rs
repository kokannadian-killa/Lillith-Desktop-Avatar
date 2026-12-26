//! Hardware (MAC) address randomization through NetworkManager.
//!
//! - Read-only inspection detects NetworkManager vs unsupported stacks (iwd,
//!   systemd-networkd, Windows).
//! - Preview lists every property change with its exact old and new values, plus
//!   warnings about brief Wi-Fi drop, MAC-filtered / captive-portal networks, and
//!   the local-network-only honesty disclaimer.
//! - Apply requires a mouse ClickConfirm, writes a crash-safe BackupJournal first,
//!   uses argument lists (no shell), and runs a reconnect watchdog that rolls back
//!   all old settings automatically if the connection does not come back in time.
//! - Logs never record real or randomized MAC addresses in full.

use super::redact::{redact_macs, reject_specific_mac_spoof, HONESTY_DISCLAIMER};
use super::runner::{CommandOutput, CommandRunner, Platform, RunnerError};
use super::undo::{BackupEntry, BackupJournal, JournalState, UndoError};
use super::PreviewChange;
use lillith_core::soul_contract::ClickConfirm;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Default drop-in path for NetworkManager Wi-Fi scan randomization.
pub const NM_SCAN_RAND_CONF: &str = "/etc/NetworkManager/conf.d/90-lillith-privacy.conf";

/// Detected network manager on the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkBackend {
    NetworkManager,
    UnsupportedIwd,
    UnsupportedSystemdNetworkd,
    UnsupportedWindows,
    NoneDetected,
}

impl NetworkBackend {
    pub fn is_supported(&self) -> bool {
        matches!(self, NetworkBackend::NetworkManager)
    }

    pub fn summary(&self) -> &'static str {
        match self {
            NetworkBackend::NetworkManager => "NetworkManager (supported via nmcli)",
            NetworkBackend::UnsupportedIwd => {
                "iwd detected without NetworkManager (not supported by Balam)"
            }
            NetworkBackend::UnsupportedSystemdNetworkd => {
                "systemd-networkd detected without NetworkManager (not supported by Balam)"
            }
            NetworkBackend::UnsupportedWindows => {
                "Windows: per-connection MAC randomization via NetworkManager is unavailable on Windows"
            }
            NetworkBackend::NoneDetected => {
                "No supported network manager detected (nmcli not found)"
            }
        }
    }
}

/// Hardware address randomization mode offered to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacMode {
    /// Recommended default: same randomized MAC per network profile (NM "stable").
    StablePerNetwork,
    /// Fresh randomized MAC on every connection (NM "random").
    NewEveryConnection,
}

impl MacMode {
    pub fn nm_value(self) -> &'static str {
        match self {
            MacMode::StablePerNetwork => "stable",
            MacMode::NewEveryConnection => "random",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MacMode::StablePerNetwork => "stable (same random MAC per network — recommended)",
            MacMode::NewEveryConnection => "random (new MAC every connection)",
        }
    }
}

/// Connection medium supported by NetworkManager MAC randomization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionKind {
    Wifi,
    Ethernet,
}

impl ConnectionKind {
    pub fn mac_property(self) -> &'static str {
        match self {
            ConnectionKind::Wifi => "802-11-wireless.cloned-mac-address",
            ConnectionKind::Ethernet => "802-3-ethernet.cloned-mac-address",
        }
    }
}

/// Read-only snapshot of one NetworkManager connection profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionState {
    pub name: String,
    pub uuid: String,
    pub kind: ConnectionKind,
    pub device: String,
    pub active: bool,
    /// Display-safe (redacted) MAC mode shown in UI, cards, logs, and status.
    pub cloned_mac_mode: String,
    /// Raw NetworkManager cloned-mac-address value (empty when default/unset),
    /// kept private for the 0600 backup journal and undo only; never logged.
    pub(crate) raw_cloned_mac: String,
    pub dhcp_send_hostname_v4: String,
    pub dhcp_send_hostname_v6: String,
    pub ipv6_privacy: String,
}

/// Read-only snapshot of the host's network privacy state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkAudit {
    pub backend: NetworkBackend,
    pub connections: Vec<ConnectionState>,
    pub scan_rand_conf_path: PathBuf,
    pub scan_rand_enabled: bool,
    pub notes: Vec<String>,
}

/// User-selected options for a hardware-address job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacPlanOptions {
    pub target_uuid: String,
    pub mode: MacMode,
    pub enable_scan_randomization: bool,
    pub suppress_dhcp_hostname: bool,
    pub enable_ipv6_privacy: bool,
    pub use_admin_for_nmcli: bool,
    pub reconnect_timeout: Duration,
    pub poll_interval: Duration,
    pub scan_conf_override: Option<PathBuf>,
}

impl MacPlanOptions {
    pub fn recommended(target_uuid: impl Into<String>) -> Self {
        Self {
            target_uuid: target_uuid.into(),
            mode: MacMode::StablePerNetwork,
            enable_scan_randomization: true,
            suppress_dhcp_hostname: true,
            enable_ipv6_privacy: true,
            use_admin_for_nmcli: false,
            reconnect_timeout: Duration::from_secs(15),
            poll_interval: Duration::from_millis(500),
            scan_conf_override: None,
        }
    }
}

/// Exact preview shown on the Soul Contract card before the user clicks Yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacChangePlan {
    pub connection_name: String,
    pub connection_uuid: String,
    pub connection_kind: ConnectionKind,
    pub was_active: bool,
    pub changes: Vec<PreviewChange>,
    pub nm_modifications: Vec<(String, String, String)>,
    pub write_scan_conf: Option<(PathBuf, String)>,
    pub use_admin_for_nmcli: bool,
    pub reconnect_timeout: Duration,
    pub poll_interval: Duration,
    pub warnings: Vec<String>,
    pub disclaimer: &'static str,
}

/// Outcome of applying a MacChangePlan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacApplyOutcome {
    Applied {
        journal_id: String,
        logs: Vec<String>,
    },
    RolledBack {
        journal_id: String,
        reason: String,
        logs: Vec<String>,
    },
}

/// Errors from planning or applying MAC randomization.
#[derive(Debug)]
pub enum MacError {
    Unsupported(String),
    ConnectionNotFound(String),
    Refused(String),
    ApprovalRequired,
    Runner(RunnerError),
    Undo(UndoError),
    ApplyFailed(String),
}

/// Detects the active network stack without modifying anything.
pub fn detect_backend(runner: &dyn CommandRunner) -> NetworkBackend {
    if runner.platform() == Platform::Windows {
        return NetworkBackend::UnsupportedWindows;
    }
    if runner.platform() != Platform::Linux {
        return NetworkBackend::NoneDetected;
    }
    if runner.which("nmcli") {
        if let Ok(out) = runner.run("nmcli", &["-t", "-f", "RUNNING", "general"]) {
            if out.success() && out.stdout.trim().eq_ignore_ascii_case("running") {
                return NetworkBackend::NetworkManager;
            }
        }
    }
    if runner.which("iwctl") {
        return NetworkBackend::UnsupportedIwd;
    }
    if runner.which("networkctl") {
        return NetworkBackend::UnsupportedSystemdNetworkd;
    }
    NetworkBackend::NoneDetected
}

/// Read-only inspection of NetworkManager connections and scan randomization state.
pub fn inspect_network(runner: &dyn CommandRunner, scan_conf_path: Option<&Path>) -> NetworkAudit {
    let conf_path = scan_conf_path
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(NM_SCAN_RAND_CONF));
    let backend = detect_backend(runner);
    let mut notes = vec![
        backend.summary().to_string(),
        HONESTY_DISCLAIMER.to_string(),
    ];

    if !backend.is_supported() {
        return NetworkAudit {
            backend,
            connections: Vec::new(),
            scan_rand_conf_path: conf_path,
            scan_rand_enabled: false,
            notes,
        };
    }

    let scan_rand_enabled = std::fs::read_to_string(&conf_path)
        .map(|s| s.contains("wifi.scan-rand-mac-address=yes"))
        .unwrap_or(false);

    let list = match runner.run(
        "nmcli",
        &["-t", "-f", "NAME,UUID,TYPE,DEVICE", "connection", "show"],
    ) {
        Ok(o) if o.success() => o.stdout,
        Ok(o) => {
            notes.push(redact_nmcli_text(&format!(
                "nmcli connection show failed: {}",
                o.stderr.trim()
            )));
            return NetworkAudit {
                backend,
                connections: Vec::new(),
                scan_rand_conf_path: conf_path,
                scan_rand_enabled,
                notes,
            };
        }
        Err(e) => {
            notes.push(redact_nmcli_text(&e.to_string()));
            return NetworkAudit {
                backend,
                connections: Vec::new(),
                scan_rand_conf_path: conf_path,
                scan_rand_enabled,
                notes,
            };
        }
    };

    let mut connections = Vec::new();
    for line in list.lines() {
        let parts = split_nmcli_terse(line);
        if parts.len() < 4 {
            continue;
        }
        let name = parts[0].clone();
        let uuid = parts[1].clone();
        let conn_type = parts[2].as_str();
        let device = parts[3].clone();
        let kind = match conn_type {
            "802-11-wireless" | "wifi" => ConnectionKind::Wifi,
            "802-3-ethernet" | "ethernet" => ConnectionKind::Ethernet,
            _ => continue,
        };
        let active = !device.is_empty() && device != "--";
        let mac_prop = kind.mac_property();
        let fields =
            format!("{mac_prop},ipv4.dhcp-send-hostname,ipv6.dhcp-send-hostname,ipv6.ip6-privacy");
        let props = runner
            .run("nmcli", &["-g", &fields, "connection", "show", &uuid])
            .ok()
            .filter(|o| o.success())
            .map(|o| o.stdout)
            .unwrap_or_default();
        let mut p_lines = props.lines();
        // nmcli -g escapes ':' and backslash by default; unescape once here so the mode,
        // redaction, comparison and the private raw value all see the real text.
        let raw_mac = unescape_nmcli_value(p_lines.next().unwrap_or("").trim());
        let cloned_mac_mode = if raw_mac.is_empty() {
            "default (permanent)".to_string()
        } else {
            redact_macs(&raw_mac)
        };
        let dhcp_v4 = unescape_nmcli_value(p_lines.next().unwrap_or("yes").trim());
        let dhcp_v6 = unescape_nmcli_value(p_lines.next().unwrap_or("yes").trim());
        let ip6_priv = unescape_nmcli_value(p_lines.next().unwrap_or("-1").trim());

        connections.push(ConnectionState {
            name: redact_macs(&name),
            uuid,
            kind,
            device,
            active,
            cloned_mac_mode,
            raw_cloned_mac: raw_mac,
            dhcp_send_hostname_v4: if dhcp_v4.is_empty() {
                "yes".into()
            } else {
                dhcp_v4
            },
            dhcp_send_hostname_v6: if dhcp_v6.is_empty() {
                "yes".into()
            } else {
                dhcp_v6
            },
            ipv6_privacy: if ip6_priv.is_empty() {
                "-1".into()
            } else {
                ip6_priv
            },
        });
    }

    NetworkAudit {
        backend,
        connections,
        scan_rand_conf_path: conf_path,
        scan_rand_enabled,
        notes,
    }
}

/// Builds an exact preview plan (every change with old and new values) without mutating anything.
pub fn plan_mac_changes(
    audit: &NetworkAudit,
    opts: &MacPlanOptions,
) -> Result<MacChangePlan, MacError> {
    if !audit.backend.is_supported() {
        return Err(MacError::Unsupported(audit.backend.summary().to_string()));
    }
    let conn = audit
        .connections
        .iter()
        .find(|c| c.uuid == opts.target_uuid)
        .ok_or_else(|| MacError::ConnectionNotFound(opts.target_uuid.clone()))?;

    let new_mac_val = opts.mode.nm_value();
    reject_specific_mac_spoof(new_mac_val).map_err(MacError::Refused)?;

    let mut changes = Vec::new();
    let mut nm_modifications = Vec::new();

    let mac_key = conn.kind.mac_property().to_string();
    let old_mac_for_nm = conn.raw_cloned_mac.clone();
    if conn.raw_cloned_mac != new_mac_val {
        changes.push(PreviewChange {
            item: conn.name.clone(),
            field: mac_key.clone(),
            old_value: conn.cloned_mac_mode.clone(),
            new_value: new_mac_val.to_string(),
            requires_admin: opts.use_admin_for_nmcli,
            warning: Some("Connection will briefly disconnect while applying.".into()),
        });
        nm_modifications.push((mac_key, old_mac_for_nm, new_mac_val.to_string()));
    }

    if opts.suppress_dhcp_hostname {
        if conn.dhcp_send_hostname_v4 != "no" {
            changes.push(PreviewChange {
                item: conn.name.clone(),
                field: "ipv4.dhcp-send-hostname".into(),
                old_value: conn.dhcp_send_hostname_v4.clone(),
                new_value: "no".into(),
                requires_admin: opts.use_admin_for_nmcli,
                warning: None,
            });
            nm_modifications.push((
                "ipv4.dhcp-send-hostname".into(),
                conn.dhcp_send_hostname_v4.clone(),
                "no".into(),
            ));
        }
        if conn.dhcp_send_hostname_v6 != "no" {
            changes.push(PreviewChange {
                item: conn.name.clone(),
                field: "ipv6.dhcp-send-hostname".into(),
                old_value: conn.dhcp_send_hostname_v6.clone(),
                new_value: "no".into(),
                requires_admin: opts.use_admin_for_nmcli,
                warning: None,
            });
            nm_modifications.push((
                "ipv6.dhcp-send-hostname".into(),
                conn.dhcp_send_hostname_v6.clone(),
                "no".into(),
            ));
        }
    }

    if opts.enable_ipv6_privacy && conn.ipv6_privacy != "2" {
        changes.push(PreviewChange {
            item: conn.name.clone(),
            field: "ipv6.ip6-privacy".into(),
            old_value: conn.ipv6_privacy.clone(),
            new_value: "2".into(),
            requires_admin: opts.use_admin_for_nmcli,
            warning: None,
        });
        nm_modifications.push((
            "ipv6.ip6-privacy".into(),
            conn.ipv6_privacy.clone(),
            "2".into(),
        ));
    }

    let conf_path = opts
        .scan_conf_override
        .clone()
        .unwrap_or_else(|| audit.scan_rand_conf_path.clone());
    let write_scan_conf = if opts.enable_scan_randomization && !audit.scan_rand_enabled {
        let body = "[device]\nwifi.scan-rand-mac-address=yes\n".to_string();
        changes.push(PreviewChange {
            item: conf_path.display().to_string(),
            field: "wifi.scan-rand-mac-address".into(),
            old_value: "unset".into(),
            new_value: "yes".into(),
            requires_admin: opts.scan_conf_override.is_none(),
            warning: Some(
                "Requires admin prompt (pkexec) to write /etc/NetworkManager/conf.d/.".into(),
            ),
        });
        Some((conf_path, body))
    } else {
        None
    };

    let warnings = vec![
        "Wi-Fi or Ethernet will drop briefly while NetworkManager reloads the connection.".into(),
        "Networks that filter by hardware (MAC) address or use captive portals (hotels, cafes, campuses) may require you to sign in again.".into(),
        format!(
            "If the connection does not come back within {}s, Balam will automatically restore your previous settings.",
            opts.reconnect_timeout.as_secs()
        ),
    ];

    Ok(MacChangePlan {
        connection_name: conn.name.clone(),
        connection_uuid: conn.uuid.clone(),
        connection_kind: conn.kind,
        was_active: conn.active,
        changes,
        nm_modifications,
        write_scan_conf,
        use_admin_for_nmcli: opts.use_admin_for_nmcli,
        reconnect_timeout: opts.reconnect_timeout,
        poll_interval: opts.poll_interval,
        warnings,
        disclaimer: HONESTY_DISCLAIMER,
    })
}

/// Applies a MacChangePlan ONLY after a mouse ClickConfirm on the Soul Contract card.
/// Writes a crash-safe BackupJournal first, applies exact argument-list commands,
/// and automatically rolls back if the connection fails to reconnect within reconnect_timeout.
pub fn apply_mac_plan(
    plan: &MacChangePlan,
    click: Option<&ClickConfirm>,
    journal_dir: &Path,
    journal_id: &str,
    runner: &dyn CommandRunner,
) -> Result<MacApplyOutcome, MacError> {
    if click.is_none() {
        return Err(MacError::ApprovalRequired);
    }

    let mut logs = Vec::new();

    let mut backup_entries = Vec::new();
    for (key, old_val, new_val) in &plan.nm_modifications {
        reject_specific_mac_spoof(new_val).map_err(MacError::Refused)?;
        backup_entries.push(BackupEntry::NmProperty {
            uuid: plan.connection_uuid.clone(),
            key: key.clone(),
            old_value: old_val.clone(),
            requires_admin: plan.use_admin_for_nmcli,
        });
    }
    if let Some((conf_path, _)) = &plan.write_scan_conf {
        let admin_file = conf_path.starts_with("/etc/");
        backup_entries
            .push(BackupJournal::snapshot_file(conf_path, admin_file).map_err(UndoError::Io)?);
    }
    if plan.was_active {
        backup_entries.push(BackupEntry::NmReload {
            uuid: plan.connection_uuid.clone(),
            requires_admin: plan.use_admin_for_nmcli,
        });
    }

    let mut journal = BackupJournal::new(
        journal_id,
        format!("MAC privacy for {}", plan.connection_name),
        backup_entries,
    );
    journal.save(journal_dir)?;
    logs.push(redact_macs(&format!(
        "saved backup journal {} before applying {} change(s)",
        journal.id,
        plan.changes.len()
    )));

    // Every failure from here on puts the old settings back.
    if let Err(reason) = apply_steps(plan, journal_dir, journal_id, runner, &mut logs) {
        let reason = redact_nmcli_text(&reason);
        logs.push(reason.clone());
        return match journal.restore(journal_dir, runner) {
            Ok(_) => {
                logs.push("automatically restored previous network settings".into());
                Ok(MacApplyOutcome::RolledBack {
                    journal_id: journal.id,
                    reason,
                    logs,
                })
            }
            // Never report a rollback that didn't happen.
            Err(e) => Err(MacError::ApplyFailed(format!(
                "{reason}. Restoring the old settings ALSO failed ({}). The backup {} is kept: use Undo / Backups to try again",
                redact_nmcli_text(&e.to_string()),
                journal.id
            ))),
        };
    }

    journal.state = JournalState::Applied;
    journal.save(journal_dir)?;

    Ok(MacApplyOutcome::Applied {
        journal_id: journal.id,
        logs,
    })
}

/// Runs `nmcli`, through pkexec when the plan asks for it.
fn nmcli(
    plan: &MacChangePlan,
    runner: &dyn CommandRunner,
    args: &[&str],
) -> Result<CommandOutput, String> {
    if plan.use_admin_for_nmcli {
        runner.run_admin("nmcli", args)
    } else {
        runner.run("nmcli", args)
    }
    .map_err(|e| e.to_string())
}

/// Undoes nmcli's default escaping in one `-g` value (backslash-colon becomes a colon,
/// double backslash becomes one backslash).
pub(super) fn unescape_nmcli_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut escaped = false;
    for ch in value.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            out.push(ch);
        }
    }
    if escaped {
        out.push('\\');
    }
    out
}

/// Redacts MAC addresses in nmcli output or error text, including addresses that
/// nmcli printed with escaped colons.
pub(super) fn redact_nmcli_text(text: &str) -> String {
    redact_macs(&unescape_nmcli_value(text))
}

/// Splits one `nmcli -t` terse-output line on unescaped `:`, unescaping `\:` and `\\`.
pub(super) fn split_nmcli_terse(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ':' {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    if escaped {
        cur.push('\\');
    }
    out.push(cur);
    out
}

/// True only for NetworkManager's exact `activated` state ("deactivated" is not connected).
pub(super) fn is_activated(stdout: &str) -> bool {
    stdout
        .lines()
        .any(|l| l.rsplit(':').next().unwrap_or(l).trim() == "activated")
}

/// The change itself. Any `Err` makes the caller restore the backup.
fn apply_steps(
    plan: &MacChangePlan,
    journal_dir: &Path,
    journal_id: &str,
    runner: &dyn CommandRunner,
    logs: &mut Vec<String>,
) -> Result<(), String> {
    let uuid = plan.connection_uuid.as_str();
    for (key, _old_val, new_val) in &plan.nm_modifications {
        let out = nmcli(plan, runner, &["connection", "modify", uuid, key, new_val])?;
        if !out.success() {
            return Err(format!("nmcli modify {key} failed: {}", out.stderr.trim()));
        }
        logs.push(redact_macs(&format!("set {key}={new_val}")));
    }

    if let Some((conf_path, body)) = &plan.write_scan_conf {
        if conf_path.starts_with("/etc/") {
            let tmp = journal_dir.join(format!(".{journal_id}-scan.conf.tmp"));
            std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
            let tmp_s = tmp.to_string_lossy().into_owned();
            let dst_s = conf_path.to_string_lossy().into_owned();
            let out = runner.run_admin("install", &["-m", "644", &tmp_s, &dst_s]);
            let _ = std::fs::remove_file(&tmp);
            let out = out.map_err(|e| e.to_string())?;
            if !out.success() {
                return Err(format!(
                    "failed to install scan randomization config: {}",
                    out.stderr.trim()
                ));
            }
        } else {
            if let Some(p) = conf_path.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(conf_path, body).map_err(|e| e.to_string())?;
        }
        logs.push(format!("wrote {}", conf_path.display()));
    }

    if plan.was_active {
        let _ = nmcli(plan, runner, &["connection", "down", uuid]);
        let up = nmcli(plan, runner, &["connection", "up", uuid])?;
        if !up.success() {
            return Err(format!(
                "connection did not come back up: {}",
                up.stderr.trim()
            ));
        }
        let state_args = ["-t", "-f", "GENERAL.STATE", "connection", "show", uuid];
        let deadline = Instant::now() + plan.reconnect_timeout;
        loop {
            if let Ok(state) = runner.run("nmcli", &state_args) {
                if state.success() && is_activated(&state.stdout) {
                    break;
                }
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "connection '{}' did not reconnect within {}s",
                    plan.connection_name,
                    plan.reconnect_timeout.as_secs()
                ));
            }
            if !plan.poll_interval.is_zero() {
                std::thread::sleep(plan.poll_interval);
            }
        }
        logs.push(redact_macs(&format!(
            "connection '{}' reconnected cleanly",
            plan.connection_name
        )));
    }
    Ok(())
}

impl std::fmt::Display for MacError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported(s) => write!(f, "{s}"),
            Self::ConnectionNotFound(s) => write!(f, "connection not found: {s}"),
            Self::Refused(s) => write!(f, "refused: {s}"),
            Self::ApprovalRequired => write!(
                f,
                "approval required: mouse click on the Soul Contract card is required"
            ),
            Self::Runner(e) => write!(f, "runner error: {e}"),
            Self::Undo(e) => write!(f, "backup/undo error: {e}"),
            Self::ApplyFailed(s) => write!(f, "apply failed: {s}"),
        }
    }
}

impl std::error::Error for MacError {}

impl From<RunnerError> for MacError {
    fn from(e: RunnerError) -> Self {
        Self::Runner(e)
    }
}

impl From<UndoError> for MacError {
    fn from(e: UndoError) -> Self {
        Self::Undo(e)
    }
}
