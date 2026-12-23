//! Privacy bot (Balam) engine: hardware address randomization,
//! digital footprint cleanup, file metadata cleaning, and anti-fingerprinting.
//!
//! Isolation: This module lives inside lillith-settings-gui::bots::privacy
//! and is gated by PrivacyCapability::for_bot, which only succeeds for
//! BotKind::Privacy. Ordinary swarm workers in lillith-learn::swarm cannot
//! import or invoke it, and no other BotKind can acquire a capability token.

pub mod fingerprint;
pub mod footprint;
pub mod mac;
pub mod metadata;
pub mod redact;
pub mod runner;
pub mod ui;
pub mod undo;

#[cfg(test)]
mod tests;

use super::{BotDef, BotKind, Plan, Step};
use redact::HONESTY_DISCLAIMER;
use runner::CommandRunner;
use std::path::{Path, PathBuf};

/// Exact old -> new preview of a single proposed setting or file change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewChange {
    pub item: String,
    pub field: String,
    pub old_value: String,
    pub new_value: String,
    pub requires_admin: bool,
    pub warning: Option<String>,
}

impl PreviewChange {
    pub fn format_line(&self) -> String {
        let admin = if self.requires_admin { " [admin]" } else { "" };
        format!(
            "{} :: {}: {} -> {}{}",
            self.item, self.field, self.old_value, self.new_value, admin
        )
    }
}

/// Capability token proving the caller is the dedicated Privacy bot (Balam).
/// Prevents any other bot kind or ordinary swarm worker from reaching system privacy actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivacyCapability {
    _private: (),
}

/// Error returned when a non-privacy bot tries to access the privacy engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnauthorizedBot(pub String);

impl PrivacyCapability {
    /// Grants a privacy capability token ONLY to BotKind::Privacy.
    pub fn for_bot(kind: BotKind) -> Result<Self, UnauthorizedBot> {
        if kind == BotKind::Privacy {
            Ok(Self { _private: () })
        } else {
            Err(UnauthorizedBot(kind.demon().to_string()))
        }
    }

    /// Grants a privacy capability token ONLY to an enabled BotDef of kind BotKind::Privacy.
    pub fn for_bot_def(bot: &BotDef) -> Result<Self, UnauthorizedBot> {
        if bot.kind == BotKind::Privacy && bot.enabled {
            Ok(Self { _private: () })
        } else {
            Err(UnauthorizedBot(bot.name.clone()))
        }
    }
}

/// Default backup journal folder for Balam next to Lillith's config or data dir.
pub fn default_journal_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local").join("share"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("lillith").join("privacy-undo")
}

/// Chat-box recipe for Balam when Ko types a job directly in the Bots chat input.
/// Performs a read-only audit and offers to save a redacted privacy report inside base.
pub fn plan_recipe(_folders: &[PathBuf], base: &Path, job: &str) -> Result<Plan, String> {
    let runner = runner::RealRunner;
    let net = mac::inspect_network(&runner, None);
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| base.to_path_buf());
    let rt = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let env = footprint::FootprintEnv::for_home(runner.platform(), home.clone(), rt);
    let fp_items = footprint::scan_footprint(&env);
    let fp_audit = fingerprint::inspect_fingerprinting(runner.platform(), &home);

    let mut report = String::new();
    report.push_str("# Balam Local Privacy Audit\n\n");
    report.push_str(&format!("> {HONESTY_DISCLAIMER}\n\n"));
    if !job.trim().is_empty() {
        report.push_str(&format!("Request: {}\n\n", redact::redact_macs(job.trim())));
    }
    report.push_str(&format!(
        "## 1. Hardware Address\n- Backend: {}\n",
        net.backend.summary()
    ));
    report.push_str(&format!("- Connections found: {}\n", net.connections.len()));
    report.push_str(&format!(
        "- Wi-Fi scan randomization: {}\n\n",
        net.scan_rand_enabled
    ));

    report.push_str("## 2. Footprint Cleanup\n");
    if fp_items.is_empty() {
        report.push_str("- No standard footprint items found.\n");
    } else {
        for it in &fp_items {
            report.push_str(&format!(
                "- {} ({} files, {} B)\n",
                it.label, it.file_count, it.size_bytes
            ));
        }
    }
    report.push_str("\n## 3. Anti-Fingerprinting & Telemetry\n");
    report.push_str(&format!("- Browsers detected: {}\n", fp_audit.browsers.len()));
    report.push_str(&format!(
        "- {}: {}\n\n",
        fp_audit.desktop_telemetry.label, fp_audit.desktop_telemetry.current_level
    ));
    report.push_str(&format!("{}\n", fingerprint::BLEND_IN_NOTE));

    let out_path = base.join("balam-privacy-audit.md");
    Ok(Plan {
        say: "Read-only privacy check done. Use Balam's Privacy Controls panel to apply any change with preview, Soul Contract click, and undo — or approve saving this redacted audit report.".into(),
        notes: vec![
            net.backend.summary().into(),
            format!("{} footprint item(s) found", fp_items.len()),
            format!("{} browser profile(s) detected", fp_audit.browsers.len()),
            HONESTY_DISCLAIMER.into(),
        ],
        steps: vec![Step::WriteFile {
            path: out_path,
            body: redact::redact_macs(&report),
        }],
    })
}

impl std::fmt::Display for UnauthorizedBot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "unauthorized: only the Privacy bot (Balam) may access privacy system actions, not {}",
            self.0
        )
    }
}

impl std::error::Error for UnauthorizedBot {}

/// Audits one privacy approval through the real Soul Contract: files the
/// exact action shown on the card, and records the approval (CONFIRM) only
/// when `click` is a primary mouse click bound to exactly that action.
/// Otherwise the request is dropped (DENY / refused) and `Err` is returned,
/// so nothing runs. The contract itself executes nothing here: the privacy
/// module runs the approved step afterwards.
pub fn approve_privacy_click(
    contract: &mut lillith_core::soul_contract::SoulContract,
    action: lillith_core::soul_contract::PendingAction,
    click: Option<&lillith_core::soul_contract::ClickConfirm>,
    what: &str,
) -> Result<(), String> {
    use lillith_core::soul_contract::{ClickConfirm, ContractError};
    let want = action.click_fingerprint();
    let id = contract.request(action.clone());
    let Some(c) = click else {
        contract.record_note("REFUSED-NEEDS-CLICK", &action, what);
        let _ = contract.deny(id);
        return Err(format!(
            "approval required: mouse click on the Soul Contract card is required ({what})"
        ));
    };
    if c.shown() != want {
        contract.record_note("REFUSED-CLICK-MISMATCH", &action, c.source());
        let _ = contract.deny(id);
        return Err(format!(
            "that click was for a different card; nothing ran ({what})"
        ));
    }
    contract.record_note("CLICKED", &action, &format!("{what} (via {})", c.source()));
    match contract.confirm_clicked(id, ClickConfirm::pointer_clicked(c.source(), c.shown())) {
        Ok(_) => Ok(()),
        Err(ContractError::NeedsClick(_, why)) => Err(format!("needs a mouse click: {why}")),
        Err(e) => Err(e.to_string()),
    }
}

/// The audit action for one privacy card: a sandbox-style approval record
/// (confirming it runs nothing) whose argv is exactly the card text shown.
pub fn privacy_card_action(
    title: &str,
    summary: &str,
    detail: &str,
) -> lillith_core::soul_contract::PendingAction {
    lillith_core::soul_contract::PendingAction::SandboxRun {
        argv: vec![title.to_string(), summary.to_string(), detail.to_string()],
        job: format!("privacy bot (Balam): {summary}"),
        card: "balam-privacy-contract".to_string(),
    }
}
