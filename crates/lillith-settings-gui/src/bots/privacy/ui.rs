//! Interactive egui screen for the Privacy bot (Balam) inside the Bots tab.
//!
//! Every mutating action goes through a read-only check, an exact old -> new
//! preview, and a mouse-only Soul Contract card (soul_contract_popup for
//! settings/network/metadata/undo, deletion_contract_popup for signed-list
//! footprint cleanup with typed phrase + click for permanent history clearing).

use super::fingerprint::{
    apply_fingerprint_plan, inspect_fingerprinting, plan_fingerprint_changes, FingerprintAudit,
    FingerprintOptions, FingerprintPlan, BLEND_IN_NOTE,
};
use super::footprint::{
    execute_footprint_cleanup, plan_footprint_cleanup, scan_footprint, FootprintEnv, FootprintItem,
    FootprintPlan,
};
use super::mac::{
    apply_mac_plan, inspect_network, plan_mac_changes, MacApplyOutcome, MacChangePlan, MacError,
    MacMode, MacPlanOptions, NetworkAudit,
};
use super::metadata::{
    apply_metadata_clean, inspect_metadata, plan_metadata_clean, MetadataPlan, MetadataReport,
};
use super::redact::{redact_macs, HONESTY_DISCLAIMER};
use super::runner::{CommandRunner, RealRunner};
use super::undo::{BackupJournal, JournalState, UndoError, UndoReport};
use super::{default_journal_dir, PrivacyCapability};
use egui::{Id, RichText};
use lillith_core::access::deletion::DeleteMode;
use lillith_core::soul_contract::{card_safe, ClickConfirm, SoulContract};
use lillith_theme::egui_contract::{soul_contract_popup, ContractChoice, ContractView, Initiator};
use lillith_theme::egui_deletion::{
    deletion_contract_popup, DeletionChoice, DeletionState, DeletionView,
};
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PRIVACY_CARD_ID: &str = "balam-privacy-contract";
const PRIVACY_DELETE_CARD_ID: &str = "balam-privacy-delete-contract";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SubTab {
    #[default]
    HardwareAddress,
    FootprintAndMetadata,
    Fingerprinting,
    Undo,
}

enum PendingCard {
    Mac(MacChangePlan),
    Metadata(MetadataPlan),
    Fingerprint(FingerprintPlan),
    Undo(PathBuf, BackupJournal),
}

/// The exact argument-list commands a MAC plan runs (and what undo restores).
fn mac_command_lines(p: &MacChangePlan) -> Vec<String> {
    let prefix = if p.use_admin_for_nmcli {
        "pkexec nmcli"
    } else {
        "nmcli"
    };
    let mut out = Vec::new();
    for (key, old, new) in &p.nm_modifications {
        out.push(format!(
            "{prefix} connection modify {} {key} {new}    (original {key}: {})",
            p.connection_uuid,
            if old.is_empty() {
                "default"
            } else {
                old.as_str()
            }
        ));
    }
    if let Some((path, _)) = &p.write_scan_conf {
        out.push(format!("write {}", path.display()));
    }
    if p.was_active {
        out.push(format!("{prefix} connection down {}", p.connection_uuid));
        out.push(format!("{prefix} connection up {}", p.connection_uuid));
    }
    out.push("Undo: Undo / Backups restores every original value above.".into());
    out
}

impl PendingCard {
    /// Exactly what the Soul Contract card shows: (title, summary, detail).
    fn card_text(&self) -> (&'static str, String, String) {
        match self {
            PendingCard::Mac(p) => {
                let mut d = String::new();
                for c in &p.changes {
                    d.push_str(&c.format_line());
                    d.push('\n');
                }
                d.push_str("\nExact commands:\n");
                for line in mac_command_lines(p) {
                    d.push_str(&line);
                    d.push('\n');
                }
                d.push('\n');
                for w in &p.warnings {
                    d.push_str(&format!("Warning: {w}\n"));
                }
                d.push_str(&format!("\n{}\n", p.disclaimer));
                (
                    "Balam — Hardware Address Privacy",
                    format!(
                        "Apply {} change(s) to {}",
                        p.changes.len(),
                        p.connection_name
                    ),
                    d,
                )
            }
            PendingCard::Metadata(p) => (
                "Balam — Clean File Metadata",
                format!("Write cleaned copy to {}", p.report.destination.display()),
                format!(
                    "{}\n\nOriginal file is left untouched.",
                    p.change.format_line()
                ),
            ),
            PendingCard::Fingerprint(p) => {
                let mut d = String::new();
                for c in &p.changes {
                    d.push_str(&c.format_line());
                    d.push('\n');
                }
                for w in &p.breakage_warnings {
                    d.push_str(&format!("\nNote: {w}"));
                }
                d.push_str(&format!("\n\n{}\n\n{}", p.blend_in_note, p.disclaimer));
                (
                    "Balam — Anti-Fingerprinting & Telemetry",
                    format!(
                        "Apply {} privacy setting(s) with backup & undo",
                        p.changes.len()
                    ),
                    d,
                )
            }
            PendingCard::Undo(_, j) => (
                "Balam — One-Click Undo",
                format!("Restore backup {} ({})", j.id, j.job_label),
                format!("Will restore {} backed-up item(s).", j.entries.len()),
            ),
        }
    }

    /// The audit action bound to exactly the card text shown.
    fn approval_action(&self) -> lillith_core::soul_contract::PendingAction {
        let (title, summary, detail) = self.card_text();
        super::privacy_card_action(title, &summary, &detail)
    }
}

/// Interactive state for Balam's Privacy Controls panel.
pub struct PrivacyPanel {
    tab: SubTab,
    status: Vec<String>,
    journal_dir: PathBuf,
    // 1. Hardware address
    net_audit: Option<NetworkAudit>,
    selected_uuid: String,
    mac_mode: MacMode,
    scan_rand: bool,
    suppress_dhcp_host: bool,
    ipv6_privacy: bool,
    use_admin_nmcli: bool,
    // 2. Footprint + Metadata
    fp_items: Vec<FootprintItem>,
    fp_selected: HashSet<String>,
    pending_delete: Option<FootprintPlan>,
    delete_state: DeletionState,
    meta_source: String,
    meta_dest: String,
    meta_report: Option<MetadataReport>,
    // 3. Anti-fingerprinting
    fg_audit: Option<FingerprintAudit>,
    fg_profile_dir: Option<PathBuf>,
    fg_tracking: bool,
    fg_webrtc: bool,
    fg_https_only: bool,
    fg_rfp: bool,
    fg_kde_telemetry: bool,
    // 4. Undo
    journals: Vec<(PathBuf, BackupJournal)>,
    // Active Soul Contract card
    pending_card: Option<PendingCard>,
    /// A network change or undo running off the window's thread.
    job: Option<Receiver<JobDone>>,
}

/// Result of a change that ran off the window's thread.
enum JobDone {
    Mac(Result<MacApplyOutcome, MacError>),
    Undo(Result<UndoReport, UndoError>),
}

impl Default for PrivacyPanel {
    fn default() -> Self {
        Self {
            tab: SubTab::HardwareAddress,
            status: Vec::new(),
            journal_dir: default_journal_dir(),
            net_audit: None,
            selected_uuid: String::new(),
            mac_mode: MacMode::StablePerNetwork,
            scan_rand: true,
            suppress_dhcp_host: true,
            ipv6_privacy: true,
            use_admin_nmcli: false,
            fp_items: Vec::new(),
            fp_selected: HashSet::new(),
            pending_delete: None,
            delete_state: DeletionState::default(),
            meta_source: String::new(),
            meta_dest: String::new(),
            meta_report: None,
            fg_audit: None,
            fg_profile_dir: None,
            fg_tracking: true,
            fg_webrtc: true,
            fg_https_only: true,
            fg_rfp: false,
            fg_kde_telemetry: true,
            journals: Vec::new(),
            pending_card: None,
            job: None,
        }
    }
}

impl PrivacyPanel {
    fn log(&mut self, msg: impl AsRef<str>) {
        self.status.push(redact_macs(msg.as_ref()));
        if self.status.len() > 60 {
            let drop_n = self.status.len() - 60;
            self.status.drain(..drop_n);
        }
    }

    fn current_env(&self) -> FootprintEnv {
        let runner = RealRunner;
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let rt = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        FootprintEnv::for_home(runner.platform(), home, rt)
    }

    fn fresh_journal_id(prefix: &str) -> String {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        format!("{prefix}-{ms}")
    }

    fn refresh_journals(&mut self) {
        match BackupJournal::list_undoable(&self.journal_dir) {
            Ok(list) => self.journals = list,
            Err(e) => self.log(format!("undo list error: {e}")),
        }
    }

    /// Draws Balam's Privacy Controls panel. Requires a valid PrivacyCapability token
    /// so no other bot kind can render or invoke privacy system controls.
    pub fn ui(&mut self, ui: &mut egui::Ui, _cap: PrivacyCapability, audit_log: Option<PathBuf>) {
        self.poll_job(ui.ctx());
        ui.separator();
        ui.label(
            RichText::new("Balam — Local Privacy Controls (your machine only)")
                .strong()
                .color(c32(pal::TEXT)),
        );
        ui.label(
            RichText::new(HONESTY_DISCLAIMER)
                .small()
                .color(c32(pal::TEXT_DIM)),
        );
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut self.tab,
                SubTab::HardwareAddress,
                "1. Hardware Address",
            );
            ui.selectable_value(
                &mut self.tab,
                SubTab::FootprintAndMetadata,
                "2. Footprint & Metadata",
            );
            ui.selectable_value(
                &mut self.tab,
                SubTab::Fingerprinting,
                "3. Anti-Fingerprinting",
            );
            if ui
                .selectable_value(&mut self.tab, SubTab::Undo, "Undo / Backups")
                .clicked()
            {
                self.refresh_journals();
            }
        });
        ui.add_space(4.0);

        match self.tab {
            SubTab::HardwareAddress => self.hardware_ui(ui),
            SubTab::FootprintAndMetadata => self.footprint_ui(ui),
            SubTab::Fingerprinting => self.fingerprinting_ui(ui),
            SubTab::Undo => self.undo_ui(ui),
        }

        if !self.status.is_empty() {
            ui.add_space(4.0);
            ui.label(
                RichText::new("Privacy log (MACs redacted):")
                    .small()
                    .color(c32(pal::TEXT_DIM)),
            );
            egui::ScrollArea::vertical()
                .id_salt("balam-privacy-log")
                .max_height(80.0)
                .show(ui, |ui| {
                    for line in &self.status {
                        ui.label(RichText::new(line).small().color(c32(pal::TEXT_MUTE)));
                    }
                });
        }

        self.show_pending_cards(ui, audit_log);
    }

    fn hardware_ui(&mut self, ui: &mut egui::Ui) {
        if ui.button("Check network state (read-only)").clicked() {
            let runner = RealRunner;
            let audit = inspect_network(&runner, None);
            if self.selected_uuid.is_empty() {
                if let Some(first) = audit.connections.first() {
                    self.selected_uuid = first.uuid.clone();
                }
            }
            self.log(format!(
                "checked network: {} ({} connection(s))",
                audit.backend.summary(),
                audit.connections.len()
            ));
            self.net_audit = Some(audit);
        }

        let Some(audit) = self.net_audit.clone() else {
            ui.label(
                RichText::new(
                    "Click 'Check network state' to inspect your local NetworkManager profiles.",
                )
                .small()
                .color(c32(pal::TEXT_DIM)),
            );
            return;
        };

        ui.label(
            RichText::new(audit.backend.summary())
                .small()
                .color(c32(pal::TEXT)),
        );
        if !audit.backend.is_supported() {
            return;
        }
        if audit.connections.is_empty() {
            ui.label(RichText::new("No Wi-Fi or Ethernet profiles found.").small());
            return;
        }

        for c in &audit.connections {
            let label = format!(
                "{} ({}, MAC={}, DHCP-host={}, IPv6-priv={})",
                c.name,
                if c.active { "active" } else { "saved" },
                c.cloned_mac_mode,
                c.dhcp_send_hostname_v4,
                c.ipv6_privacy
            );
            ui.radio_value(&mut self.selected_uuid, c.uuid.clone(), label);
        }

        ui.horizontal(|ui| {
            ui.radio_value(
                &mut self.mac_mode,
                MacMode::StablePerNetwork,
                MacMode::StablePerNetwork.label(),
            );
            ui.radio_value(
                &mut self.mac_mode,
                MacMode::NewEveryConnection,
                MacMode::NewEveryConnection.label(),
            );
        });
        ui.checkbox(
            &mut self.scan_rand,
            "Randomize Wi-Fi scan MAC (requires admin prompt)",
        );
        ui.checkbox(
            &mut self.suppress_dhcp_host,
            "Stop sending hostname over DHCP (IPv4 & IPv6)",
        );
        ui.checkbox(
            &mut self.ipv6_privacy,
            "Enable IPv6 temporary privacy addresses (ip6-privacy=2)",
        );
        ui.checkbox(
            &mut self.use_admin_nmcli,
            "Run nmcli via pkexec admin prompt",
        );

        if ui
            .button("Preview & Approve hardware address changes")
            .clicked()
        {
            let mut opts = MacPlanOptions::recommended(self.selected_uuid.clone());
            opts.mode = self.mac_mode;
            opts.enable_scan_randomization = self.scan_rand;
            opts.suppress_dhcp_hostname = self.suppress_dhcp_host;
            opts.enable_ipv6_privacy = self.ipv6_privacy;
            opts.use_admin_for_nmcli = self.use_admin_nmcli;
            match plan_mac_changes(&audit, &opts) {
                Ok(plan) if plan.changes.is_empty() => {
                    self.log("All selected network privacy settings are already active.");
                }
                Ok(plan) => {
                    self.pending_card = Some(PendingCard::Mac(plan));
                }
                Err(e) => self.log(format!("MAC plan error: {e}")),
            }
        }
    }

    fn footprint_ui(&mut self, ui: &mut egui::Ui) {
        if ui.button("Scan digital footprint (read-only)").clicked() {
            let env = self.current_env();
            self.fp_items = scan_footprint(&env);
            self.fp_selected.clear();
            self.log(format!(
                "scanned footprint: {} item(s) found",
                self.fp_items.len()
            ));
        }

        for item in &self.fp_items {
            let mut checked = self.fp_selected.contains(&item.id);
            let tag = if !item.available_on_platform {
                " [unavailable]"
            } else if item.permanent_history {
                " [permanent history: phrase + click]"
            } else {
                ""
            };
            let text = format!(
                "{} — {} files, {} B{}",
                item.label, item.file_count, item.size_bytes, tag
            );
            ui.add_enabled_ui(item.available_on_platform, |ui| {
                if ui.checkbox(&mut checked, text).changed() {
                    if checked {
                        self.fp_selected.insert(item.id.clone());
                    } else {
                        self.fp_selected.remove(&item.id);
                    }
                }
            });
        }

        if ui
            .add_enabled(
                !self.fp_selected.is_empty(),
                egui::Button::new("Preview signed-list delete"),
            )
            .clicked()
        {
            let env = self.current_env();
            let picked: Vec<FootprintItem> = self
                .fp_items
                .iter()
                .filter(|i| self.fp_selected.contains(&i.id))
                .cloned()
                .collect();
            match plan_footprint_cleanup(&env, &picked) {
                Ok(plan) => {
                    self.delete_state = DeletionState {
                        typed: String::new(),
                        permanent: plan.requires_permanent_phrase,
                    };
                    self.pending_delete = Some(plan);
                }
                Err(e) => self.log(format!("cleanup plan refused: {e}")),
            }
        }

        ui.separator();
        ui.label(
            RichText::new("File Metadata Cleaner (writes cleaned copy, keeps original)").strong(),
        );
        ui.horizontal(|ui| {
            ui.label("Source file:");
            ui.text_edit_singleline(&mut self.meta_source);
        });
        ui.horizontal(|ui| {
            ui.label("Clean copy (optional):");
            ui.text_edit_singleline(&mut self.meta_dest);
        });
        if ui.button("Inspect metadata (read-only)").clicked()
            && !self.meta_source.trim().is_empty()
        {
            let runner = RealRunner;
            let src = PathBuf::from(self.meta_source.trim());
            let dst = if self.meta_dest.trim().is_empty() {
                None
            } else {
                Some(PathBuf::from(self.meta_dest.trim()))
            };
            match inspect_metadata(&src, dst.as_deref(), &runner) {
                Ok(rep) => {
                    self.log(format!(
                        "metadata scan {}: {} tag(s), {} B",
                        rep.source.display(),
                        rep.found_tags.len(),
                        rep.bytes_to_strip
                    ));
                    self.meta_report = Some(rep);
                }
                Err(e) => self.log(format!("metadata inspect error: {e}")),
            }
        }
        if let Some(rep) = self.meta_report.clone() {
            if let Some(note) = &rep.missing_tool_note {
                ui.label(RichText::new(note).small().color(c32(pal::BLOOD_NEON)));
            } else {
                ui.label(
                    RichText::new(format!(
                        "Found: {} ({} B) -> {}",
                        if rep.found_tags.is_empty() {
                            "none".into()
                        } else {
                            rep.found_tags.join(", ")
                        },
                        rep.bytes_to_strip,
                        rep.destination.display()
                    ))
                    .small(),
                );
                if ui.button("Preview & Approve clean copy").clicked() {
                    match plan_metadata_clean(rep) {
                        Ok(plan) => self.pending_card = Some(PendingCard::Metadata(plan)),
                        Err(e) => self.log(format!("metadata plan error: {e}")),
                    }
                }
            }
        }
    }

    fn fingerprinting_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new(BLEND_IN_NOTE)
                .small()
                .color(c32(pal::TEXT_DIM)),
        );
        if ui
            .button("Scan browsers & desktop telemetry (read-only)")
            .clicked()
        {
            let env = self.current_env();
            let audit = inspect_fingerprinting(env.platform, &env.home);
            if self.fg_profile_dir.is_none() {
                self.fg_profile_dir = audit
                    .browsers
                    .iter()
                    .find(|b| b.supported_for_write)
                    .map(|b| b.profile_dir.clone());
            }
            self.fg_kde_telemetry = audit.desktop_telemetry.available;
            self.log(format!(
                "fingerprinting scan: {} browser(s), KDE telemetry={}",
                audit.browsers.len(),
                audit.desktop_telemetry.current_level
            ));
            self.fg_audit = Some(audit);
        }

        let Some(audit) = self.fg_audit.clone() else {
            return;
        };

        for b in &audit.browsers {
            let label = format!(
                "{} ({}) — {}",
                b.family.label(),
                b.profile_name,
                if b.supported_for_write {
                    "user.js supported"
                } else {
                    "detected only"
                }
            );
            if b.supported_for_write {
                let selected = self.fg_profile_dir.as_ref() == Some(&b.profile_dir);
                if ui.radio(selected, label).clicked() {
                    self.fg_profile_dir = Some(b.profile_dir.clone());
                }
            } else {
                ui.label(RichText::new(label).small().color(c32(pal::TEXT_MUTE)));
            }
        }

        ui.horizontal(|ui| {
            if ui.button("Preset: Blend-In (Recommended)").clicked() {
                self.fg_tracking = true;
                self.fg_webrtc = true;
                self.fg_https_only = true;
                self.fg_rfp = false;
            }
            if ui
                .button("Preset: Strict (All + resistFingerprinting)")
                .clicked()
            {
                self.fg_tracking = true;
                self.fg_webrtc = true;
                self.fg_https_only = true;
                self.fg_rfp = true;
            }
        });

        ui.checkbox(
            &mut self.fg_tracking,
            "Tracking & social-tracking protection",
        );
        ui.checkbox(&mut self.fg_webrtc, "Limit WebRTC local IP leaks");
        ui.checkbox(&mut self.fg_https_only, "HTTPS-Only mode");
        ui.checkbox(
            &mut self.fg_rfp,
            "privacy.resistFingerprinting (may alter timezone, window size, video calls)",
        );
        ui.add_enabled_ui(audit.desktop_telemetry.available, |ui| {
            ui.checkbox(
                &mut self.fg_kde_telemetry,
                format!(
                    "Disable {} (current: {})",
                    audit.desktop_telemetry.label, audit.desktop_telemetry.current_level
                ),
            );
        });

        if ui
            .button("Preview & Approve anti-fingerprinting changes")
            .clicked()
        {
            let opts = FingerprintOptions {
                target_profile_dir: self.fg_profile_dir.clone(),
                tracking_protection: self.fg_tracking,
                webrtc_ip_limit: self.fg_webrtc,
                https_only: self.fg_https_only,
                resist_fingerprinting: self.fg_rfp,
                disable_kde_telemetry: self.fg_kde_telemetry && audit.desktop_telemetry.available,
            };
            match plan_fingerprint_changes(&audit, &opts) {
                Ok(plan) => self.pending_card = Some(PendingCard::Fingerprint(plan)),
                Err(e) => self.log(format!("anti-fingerprinting plan: {e}")),
            }
        }
    }

    fn undo_ui(&mut self, ui: &mut egui::Ui) {
        if ui.button("Refresh backups").clicked() {
            self.refresh_journals();
        }
        if self.journals.is_empty() {
            ui.label(
                RichText::new("No pending backups to undo.")
                    .small()
                    .color(c32(pal::TEXT_DIM)),
            );
            return;
        }
        let list = self.journals.clone();
        for (path, j) in list {
            ui.horizontal(|ui| {
                let tag = if j.state == JournalState::InProgress {
                    " [interrupted/crash recovery]"
                } else {
                    ""
                };
                ui.label(format!("{} — {}{}", j.id, j.job_label, tag));
                if ui.button("One-click Undo").clicked() {
                    self.pending_card = Some(PendingCard::Undo(path, j));
                }
            });
        }
    }

    /// Collects a finished background change (network change or undo).
    fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.job else { return };
        let done = match rx.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200));
                return;
            }
            Err(TryRecvError::Disconnected) => {
                self.job = None;
                self.log("the change stopped unexpectedly: check Undo / Backups");
                self.refresh_journals();
                return;
            }
        };
        self.job = None;
        match done {
            JobDone::Mac(Ok(MacApplyOutcome::Applied { journal_id, logs })) => {
                logs.iter().for_each(|l| self.log(l));
                self.log(format!("MAC privacy applied (undo id: {journal_id})"));
                self.net_audit = Some(inspect_network(&RealRunner, None));
            }
            JobDone::Mac(Ok(MacApplyOutcome::RolledBack {
                journal_id,
                reason,
                logs,
            })) => {
                logs.iter().for_each(|l| self.log(l));
                self.log(format!("MAC auto-rolled back ({journal_id}): {reason}"));
            }
            JobDone::Mac(Err(e)) => self.log(format!("MAC apply error: {e}")),
            JobDone::Undo(Ok(rep)) => self.log(format!(
                "undo {} restored {} item(s){}",
                rep.journal_id,
                rep.restored_items.len(),
                if rep.was_incomplete_crash {
                    " (recovered from interrupted run)"
                } else {
                    ""
                }
            )),
            JobDone::Undo(Err(e)) => self.log(format!("undo failed: {e}")),
        }
        self.refresh_journals();
    }

    fn show_pending_cards(&mut self, ui: &mut egui::Ui, audit_log: Option<PathBuf>) {
        // One change at a time: no card can be approved while one is running.
        if self.job.is_some() {
            return;
        }
        // 1. Standard Soul Contract card for MAC, Metadata, Fingerprinting, Undo
        if let Some(card) = &self.pending_card {
            let (title, summary, detail) = card.card_text();
            let safe_detail = card_safe(&redact_macs(&detail));
            let view = ContractView {
                title,
                summary: &summary,
                target: None,
                detail: Some(&safe_detail),
                busy: false,
                initiator: Initiator::Her,
                scroll_detail: true,
            };

            match soul_contract_popup(ui.ctx(), Id::new(PRIVACY_CARD_ID), &view) {
                Some(ContractChoice::Yes) => {
                    // Only minted here on primary pointer click of soul_contract_popup Yes.
                    if let Some(card) = self.pending_card.take() {
                        // Only minted here on primary pointer click of soul_contract_popup Yes,
                        // bound to the exact card text shown.
                        let click = ClickConfirm::pointer_clicked(
                            "settings privacy card",
                            card.approval_action().click_fingerprint(),
                        );
                        self.run_approved_card(card, click, audit_log.clone());
                    }
                }
                Some(ContractChoice::No) => {
                    self.pending_card = None;
                    self.log("declined: no changes made");
                }
                None => {}
            }
        }

        // 2. Signed-list Deletion Soul Contract card for Footprint Cleanup
        if let Some(plan) = self.pending_delete.clone() {
            if plan.requires_permanent_phrase {
                self.delete_state.permanent = true;
            }
            let listing = plan.manifest.listing();
            let totals = plan.manifest.totals();
            let phrase = plan.required_phrase.clone();
            let note = if plan.requires_permanent_phrase {
                Some("History cleanup is permanent: type the exact phrase and click SIGN.")
            } else {
                None
            };
            let view = DeletionView {
                listing: &listing,
                totals: &totals,
                phrase: &phrase,
                note,
            };
            match deletion_contract_popup(
                ui.ctx(),
                Id::new(PRIVACY_DELETE_CARD_ID),
                &view,
                &mut self.delete_state,
            ) {
                Some(DeletionChoice::Sign { typed, permanent }) => {
                    let mode = if plan.requires_permanent_phrase || permanent {
                        DeleteMode::Permanent
                    } else {
                        DeleteMode::Trash
                    };
                    let env = self.current_env();
                    let mut contract = SoulContract::new(audit_log.clone());
                    // Only minted here on primary pointer click of deletion_contract_popup SIGN.
                    let click = ClickConfirm::pointer_clicked(
                        "settings privacy delete card",
                        plan.manifest.fingerprint(),
                    );
                    let typed_opt = if mode == DeleteMode::Permanent {
                        Some(typed.as_str())
                    } else {
                        None
                    };
                    match execute_footprint_cleanup(
                        &env,
                        &plan,
                        mode,
                        typed_opt,
                        Some(click),
                        &mut contract,
                    ) {
                        Ok(out) => {
                            self.log(format!("footprint cleanup complete: {out}"));
                            self.fp_selected.clear();
                            self.fp_items = scan_footprint(&env);
                        }
                        Err(e) => self.log(format!("footprint cleanup refused/failed: {e}")),
                    }
                    self.pending_delete = None;
                }
                Some(DeletionChoice::Cancel) => {
                    self.pending_delete = None;
                    self.log("footprint cleanup cancelled");
                }
                None => {}
            }
        }
    }

    fn run_approved_card(
        &mut self,
        card: PendingCard,
        click: ClickConfirm,
        audit_log: Option<PathBuf>,
    ) {
        let mut contract = SoulContract::new(audit_log);
        if let Err(e) = super::approve_privacy_click(
            &mut contract,
            card.approval_action(),
            Some(&click),
            "privacy card",
        ) {
            self.log(format!("refused: {e}"));
            return;
        }
        match card {
            // Off the window's thread: an admin prompt or a reconnect can take a while, and
            // Stop all has to stay clickable meanwhile.
            PendingCard::Mac(plan) => {
                let (tx, rx) = channel();
                let dir = self.journal_dir.clone();
                std::thread::spawn(move || {
                    let id = Self::fresh_journal_id("mac");
                    let r = apply_mac_plan(&plan, Some(&click), &dir, &id, &RealRunner);
                    let _ = tx.send(JobDone::Mac(r));
                });
                self.job = Some(rx);
                self.log("changing network settings...");
            }
            PendingCard::Metadata(plan) => match apply_metadata_clean(&plan, Some(&click)) {
                Ok(out) => self.log(format!("wrote cleaned copy: {}", out.display())),
                Err(e) => self.log(format!("metadata clean error: {e}")),
            },
            PendingCard::Fingerprint(plan) => {
                let id = Self::fresh_journal_id("fingerprint");
                match apply_fingerprint_plan(&plan, Some(&click), &self.journal_dir, &id) {
                    Ok(jid) => {
                        self.log(format!("anti-fingerprinting applied (undo id: {jid})"));
                        let env = self.current_env();
                        self.fg_audit = Some(inspect_fingerprinting(env.platform, &env.home));
                        self.refresh_journals();
                    }
                    Err(e) => self.log(format!("anti-fingerprinting error: {e}")),
                }
            }
            PendingCard::Undo(_path, mut journal) => {
                let (tx, rx) = channel();
                let dir = self.journal_dir.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(JobDone::Undo(journal.restore(&dir, &RealRunner)));
                });
                self.job = Some(rx);
                self.log("restoring the backup...");
            }
        }
    }
}
