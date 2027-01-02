//! Root-level monitor panel of the Security section, wired to
//! `lillith_quantumsec::host`.
//!
//! Read-only by default. Every remedy, restore, undo and rebaseline shows
//! the exact command (or exact action) on the blood-seal card and runs only
//! after a primary-pointer click on YES. Remedies run only through
//! `HostDefense::apply` with a consent token sealed for that exact command
//! and a `ClickConfirm` bound to the plan fingerprint.

use crate::chrome;
use crate::task::Task;
use egui::{RichText, Ui};
use lillith_core::soul_contract::ClickConfirm;
use lillith_quantumsec::consent::ConsentLog;
use lillith_quantumsec::host::monitor::{self, MonitorHandle};
use lillith_quantumsec::host::remedy::QuarantineManifest;
use lillith_quantumsec::host::{
    AuditEntry, BaselineStatus, Finding, FindingKind, HostDefense, HostDefenseConfig, Remedy,
    RemedyApproval, RemedyPlan, Severity,
};
use lillith_theme::egui_blood_seal::lockdown_blood_seal;
use lillith_theme::egui_contract::ContractChoice;
use lillith_theme::palette as pal;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const SOURCE: &str = "settings-security-monitor";

/// Build the approval for a plan. Only a primary-pointer YES on the card
/// that showed this exact plan may produce one; anything else gives `None`
/// and the remedy is never applied.
pub fn approval_from_card(
    plan: &RemedyPlan,
    choice: Option<ContractChoice>,
    pointer_click: bool,
    log: &ConsentLog,
) -> Option<RemedyApproval> {
    if choice != Some(ContractChoice::Yes) || !pointer_click {
        return None;
    }
    let token = log.approve(&plan.proposal()).ok()?;
    Some(RemedyApproval {
        token,
        click: ClickConfirm::pointer_clicked(SOURCE, plan.fingerprint),
    })
}

/// Apply only when an approval exists. Without one, `apply` is still called
/// with `None` so the refusal is written to the audit log, and nothing runs.
pub fn apply_approved(
    hd: &mut HostDefense,
    plan: &RemedyPlan,
    approval: Option<RemedyApproval>,
) -> Result<String, String> {
    if approval.is_none() {
        let _ = hd.apply(plan, None);
        return Err("Not approved: nothing was run.".into());
    }
    hd.apply(plan, approval).map_err(|e| e.to_string())
}

/// Plain-words baseline status.
pub fn baseline_text(s: &BaselineStatus) -> (&'static str, String) {
    match s {
        BaselineStatus::Missing => ("NO BASELINE YET", "No baseline has been recorded. The first scan records one and reports nothing.".into()),
        BaselineStatus::Intact(_) => ("BASELINE INTACT", "The saved baseline matches its own hash.".into()),
        BaselineStatus::Damaged(why) => ("BASELINE DAMAGED", format!("The saved baseline is damaged or missing after it was made: {why}. It is never rebuilt silently; review, then use Rebaseline.")),
    }
}

/// Summary line for a finished scan. Never says clean when something could
/// not be checked or the baseline is damaged.
pub fn scan_summary(findings: &[Finding], first_run: bool) -> (&'static str, String) {
    if first_run {
        return (
            "BASELINE RECORDED",
            "First scan: the baseline was recorded. Run Scan now again to compare.".into(),
        );
    }
    let unchecked = findings
        .iter()
        .filter(|f| f.kind == FindingKind::CouldNotCheck)
        .count();
    let damaged = findings
        .iter()
        .any(|f| f.kind == FindingKind::BaselineDamaged);
    if damaged {
        return (
            "BASELINE DAMAGED",
            format!(
                "{} finding(s); the baseline is damaged, so results can't be trusted as complete.",
                findings.len()
            ),
        );
    }
    if unchecked > 0 {
        return (
            "COULDN'T CHECK EVERYTHING",
            format!(
                "{} finding(s), {unchecked} check(s) could not run. This is not a clean result.",
                findings.len()
            ),
        );
    }
    if findings.is_empty() {
        return (
            "NOTHING FLAGGED",
            "No changes from the baseline were found.".into(),
        );
    }
    ("FINDINGS", format!("{} finding(s).", findings.len()))
}

fn severity_color(s: Severity) -> pal::Rgba {
    match s {
        Severity::Info | Severity::Low => pal::TEXT,
        Severity::Medium => pal::WARN,
        Severity::High | Severity::Critical => pal::BAD,
    }
}

enum Pending {
    Remedy(Box<RemedyPlan>),
    Rebaseline,
}

enum Done {
    Scan(Result<(Vec<Finding>, bool), String>),
    Applied(Result<String, String>),
    Rebaselined(Result<String, String>),
    Refresh(Snapshot),
}

struct Snapshot {
    baseline: (&'static str, String),
    findings: Vec<Finding>,
    findings_unreadable: bool,
    quarantine: Vec<QuarantineManifest>,
    undo: Option<String>,
    audit: Vec<AuditEntry>,
    enabled: bool,
}

fn open() -> Result<HostDefense, String> {
    HostDefense::open_default().map_err(|e| format!("host defense unavailable: {e}"))
}

fn snapshot() -> Snapshot {
    let dir = lillith_quantumsec::host::default_dir();
    match (open(), dir) {
        (Ok(hd), Some(dir)) => {
            let fpath = dir.join("findings.json");
            let findings_unreadable = fpath.exists()
                && std::fs::read_to_string(&fpath)
                    .ok()
                    .and_then(|s| serde_json::from_str::<Vec<Finding>>(&s).ok())
                    .is_none();
            Snapshot {
                baseline: baseline_text(&hd.baseline_status()),
                findings: HostDefense::last_findings(&dir),
                findings_unreadable,
                quarantine: hd.quarantine_list(),
                undo: hd.last_undoable(),
                audit: hd.audit_tail(20),
                enabled: HostDefenseConfig::load(&dir).enabled,
            }
        }
        _ => Snapshot {
            baseline: (
                "COULDN'T CHECK",
                "The host-defense data folder could not be opened.".into(),
            ),
            findings: Vec::new(),
            findings_unreadable: true,
            quarantine: Vec::new(),
            undo: None,
            audit: Vec::new(),
            enabled: false,
        },
    }
}

pub struct MonitorUi {
    loaded: bool,
    snap: Option<Snapshot>,
    enabled: bool,
    handle: Option<MonitorHandle>,
    new_from_monitor: Arc<Mutex<Vec<Finding>>>,
    monitor_note: Option<String>,
    scan_job: Option<Task<Done>>,
    action_job: Option<Task<Done>>,
    refresh_job: Option<Task<Done>>,
    scan_result: Option<(&'static str, String)>,
    findings: Vec<Finding>,
    message: Option<String>,
    pending: Option<Pending>,
    pending_error: Option<String>,
    reviewed: bool,
}

impl MonitorUi {
    pub fn new() -> Self {
        Self {
            loaded: false,
            snap: None,
            enabled: false,
            handle: None,
            new_from_monitor: Arc::new(Mutex::new(Vec::new())),
            monitor_note: None,
            scan_job: None,
            action_job: None,
            refresh_job: None,
            scan_result: None,
            findings: Vec::new(),
            message: None,
            pending: None,
            pending_error: None,
            reviewed: false,
        }
    }

    pub fn busy(&self) -> bool {
        self.scan_job.is_some() || self.action_job.is_some() || self.refresh_job.is_some()
    }

    pub fn poll(&mut self) {
        for slot in [
            &mut self.scan_job,
            &mut self.action_job,
            &mut self.refresh_job,
        ] {
            if let Some(d) = slot.as_mut().and_then(Task::poll) {
                *slot = None;
                match d {
                    Done::Scan(Ok((f, first))) => {
                        self.scan_result = Some(scan_summary(&f, first));
                        self.findings = f;
                        self.reviewed = true;
                    }
                    Done::Scan(Err(e)) => {
                        self.scan_result = Some(("COULDN'T CHECK", e));
                    }
                    Done::Applied(r) => {
                        self.message = Some(match r {
                            Ok(s) => format!("Done: {s}"),
                            Err(e) => format!("Not done: {e}"),
                        });
                    }
                    Done::Rebaselined(r) => {
                        self.message = Some(match r {
                            Ok(s) => s,
                            Err(e) => format!("Rebaseline failed: {e}"),
                        });
                    }
                    Done::Refresh(s) => {
                        if !self.loaded {
                            self.enabled = s.enabled;
                        }
                        if self.findings.is_empty() && self.scan_result.is_none() {
                            self.findings = s.findings.clone();
                        }
                        self.snap = Some(s);
                        self.loaded = true;
                    }
                }
            }
        }
        if let Ok(mut v) = self.new_from_monitor.lock() {
            if !v.is_empty() {
                self.message = Some(format!(
                    "Monitor: {} new finding(s). Press Scan now to review.",
                    v.len()
                ));
                v.clear();
            }
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        if self.refresh_job.is_none() {
            self.refresh_job = Some(Task::spawn(ctx, "security-monitor-refresh", || {
                Done::Refresh(snapshot())
            }));
        }
    }

    fn start_monitor(&mut self) {
        if self.handle.is_some() {
            return;
        }
        match open() {
            Ok(mut hd) => {
                hd.cfg.enabled = true;
                let sink = Arc::clone(&self.new_from_monitor);
                self.handle = monitor::spawn(hd, move |f| {
                    if let Ok(mut v) = sink.lock() {
                        v.push(f.clone());
                    }
                });
                self.monitor_note = Some(if self.handle.is_some() {
                    "Monitor running in this window.".into()
                } else {
                    "Monitor did not start.".into()
                });
            }
            Err(e) => self.monitor_note = Some(e),
        }
    }

    fn set_enabled(&mut self, on: bool) {
        let Some(dir) = lillith_quantumsec::host::default_dir() else {
            self.monitor_note = Some("No Biotek home: the setting could not be saved.".into());
            return;
        };
        let mut cfg = HostDefenseConfig::load(&dir);
        cfg.enabled = on;
        match cfg.save(&dir) {
            Ok(()) => {
                self.enabled = on;
                if on {
                    self.start_monitor();
                } else {
                    if let Some(h) = self.handle.take() {
                        h.stop();
                    }
                    self.monitor_note = Some("Monitor off.".into());
                }
            }
            Err(e) => self.monitor_note = Some(format!("Could not save the monitor setting: {e}")),
        }
    }

    fn propose(&mut self, remedy: Remedy) {
        if self.pending.is_some() {
            return;
        }
        match open().and_then(|hd| hd.plan(&remedy).map_err(|e| e.to_string())) {
            Ok(p) => self.pending = Some(Pending::Remedy(Box::new(p))),
            Err(e) => self.message = Some(format!("Could not prepare the fix: {e}")),
        }
    }

    fn card(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.pending else { return };
        let (summary, detail, banner) = match p {
            Pending::Remedy(plan) => (plan.summary.clone(), plan.detail_block(), "REAL COMMANDS — review carefully"),
            Pending::Rebaseline => (
                "Record a new baseline".to_string(),
                "Replaces the saved baseline in ~/.biotek/quantumsec/host-defense with the current state of this computer.\nNo other file is changed. Do this only after you reviewed the findings.".to_string(),
                "REAL COMMANDS — review carefully",
            ),
        };
        let choice = lockdown_blood_seal(
            ctx,
            egui::Id::new(("security-monitor-seal", &detail)),
            &summary,
            &detail,
            banner,
        );
        let Some(choice) = choice else { return };
        // The blood seal returns Yes only for a primary-pointer click.
        let pointer = choice == ContractChoice::Yes;
        let pending = self.pending.take().unwrap();
        if choice != ContractChoice::Yes {
            self.message = Some("Cancelled: nothing was run.".into());
            return;
        }
        match pending {
            Pending::Remedy(plan) => {
                self.action_job = Some(Task::spawn(ctx, "security-monitor-apply", move || {
                    let r = (|| {
                        let mut hd = open()?;
                        let log = ConsentLog::open_default().map_err(|e| e.to_string())?;
                        let approval = approval_from_card(&plan, Some(choice), pointer, &log);
                        apply_approved(&mut hd, &plan, approval)
                    })();
                    Done::Applied(r)
                }));
            }
            Pending::Rebaseline => {
                if !pointer {
                    self.message = Some("Cancelled: nothing was run.".into());
                    return;
                }
                self.action_job = Some(Task::spawn(ctx, "security-monitor-rebaseline", || {
                    let r = open().map(|mut hd| {
                        hd.rebaseline();
                        "A new baseline was recorded.".to_string()
                    });
                    Done::Rebaselined(r)
                }));
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll();
        if !self.loaded && self.refresh_job.is_none() {
            // Cheap read of saved state only; no scan.
            self.refresh(ui.ctx());
        }
        chrome::section(ui, "Root-level monitor", Some("opt-in, local only"), |ui| {
            if cfg!(windows) {
                chrome::chip(ui, "NOT AVAILABLE", pal::WARN, true);
                ui.label("Not available on Windows: the root-level monitor reads Linux/Arch system files.");
                return;
            }
            let mut on = self.enabled;
            if ui
                .checkbox(
                    &mut on,
                    "Watch for root-level changes in the background (off by default)",
                )
                .changed()
            {
                self.set_enabled(on);
            }
            if self.enabled
                && self.handle.is_none()
                && chrome::stone_button(ui, "Start monitor for this session").clicked()
            {
                self.start_monitor();
            }
            if let Some(n) = &self.monitor_note {
                chrome::hint(ui, n);
            }
            ui.horizontal(|ui| {
                if self.scan_job.is_none() && chrome::stone_button(ui, "Scan now").clicked() {
                    self.scan_job = Some(Task::spawn(&ctx, "security-monitor-scan", || {
                        let r = open().map(|mut hd| {
                            let first = matches!(hd.baseline_status(), BaselineStatus::Missing);
                            let f = hd.scan(true);
                            (f, first)
                        });
                        Done::Scan(r)
                    }));
                }
                if self.scan_job.is_some() {
                    ui.label("Scanning…");
                }
                if chrome::stone_button(ui, "Refresh saved state").clicked() {
                    self.refresh(&ctx);
                }
            });
            match &self.scan_result {
                Some((label, text)) => {
                    let c = if *label == "NOTHING FLAGGED" {
                        pal::OK
                    } else if *label == "FINDINGS" || *label == "BASELINE RECORDED" {
                        pal::TEXT
                    } else {
                        pal::WARN
                    };
                    chrome::chip(ui, label, c, true);
                    ui.label(text);
                }
                None => {
                    chrome::hint(ui, "No scan in this session. Findings below are from the last saved scan, if any.");
                }
            }

            if let Some(s) = &self.snap {
                chrome::chip(
                    ui,
                    s.baseline.0,
                    if s.baseline.0 == "BASELINE INTACT" {
                        pal::OK
                    } else {
                        pal::WARN
                    },
                    true,
                );
                ui.label(&s.baseline.1);
                if s.findings_unreadable {
                    chrome::chip(ui, "COULDN'T CHECK", pal::WARN, true);
                    ui.label("The saved findings file could not be read.");
                }
            }

            ui.add_space(4.0);
            ui.label(RichText::new("Findings").strong());
            if self.findings.is_empty() && self.scan_result.is_none() {
                chrome::hint(ui, "None saved.");
            }
            let mut want: Option<Remedy> = None;
            for f in &self.findings {
                ui.horizontal(|ui| {
                    chrome::chip(ui, f.severity.label(), severity_color(f.severity), true);
                    ui.label(RichText::new(&f.title).strong());
                });
                ui.label(&f.explain);
                chrome::hint(ui, &format!("{:?}: {}", f.kind, f.subject));
                if f.kind == FindingKind::CouldNotCheck {
                    chrome::chip(ui, "COULDN'T CHECK", pal::WARN, true);
                }
                ui.horizontal_wrapped(|ui| {
                    for r in &f.remedies {
                        if self.pending.is_none()
                            && self.action_job.is_none()
                            && chrome::stone_button(ui, &r.button()).clicked()
                        {
                            want = Some(r.clone());
                        }
                    }
                });
                ui.add_space(4.0);
            }

            ui.label(RichText::new("Quarantine").strong());
            let mut restore: Option<String> = None;
            match &self.snap {
                Some(s) if s.quarantine.is_empty() => {
                    chrome::hint(ui, "Nothing in quarantine.");
                }
                Some(s) => {
                    for q in &s.quarantine {
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "{} → {}{}",
                                q.id,
                                q.original.display(),
                                if q.restored { " (restored)" } else { "" }
                            ));
                            if !q.restored
                                && self.pending.is_none()
                                && chrome::stone_button(ui, "Restore").clicked()
                            {
                                restore = Some(q.id.clone());
                            }
                        });
                    }
                    chrome::hint(ui, "Permanent deletion is not done here; it stays with the signed delete in chat.");
                }
                None => {
                    chrome::hint(ui, "Loading…");
                }
            }

            ui.label(RichText::new("Undo").strong());
            let mut undo = false;
            match self.snap.as_ref().and_then(|s| s.undo.clone()) {
                Some(u) => {
                    ui.horizontal(|ui| {
                        ui.label(format!("Last fix that can be undone: {u}"));
                        if self.pending.is_none()
                            && chrome::stone_button(ui, "Undo last fix").clicked()
                        {
                            undo = true;
                        }
                    });
                }
                None => {
                    chrome::hint(ui, "Nothing to undo.");
                }
            }

            ui.horizontal(|ui| {
                let can = self.reviewed && self.pending.is_none();
                if ui
                    .add_enabled(can, egui::Button::new("Rebaseline…"))
                    .clicked()
                {
                    self.pending = Some(Pending::Rebaseline);
                }
                if !self.reviewed {
                    chrome::hint(
                        ui,
                        "Run Scan now and review the findings before rebaselining.",
                    );
                }
            });

            ui.label(RichText::new("Audit log (latest)").strong());
            match &self.snap {
                Some(s) if s.audit.is_empty() => {
                    chrome::hint(ui, "No audit entries.");
                }
                Some(s) => {
                    let mut t = String::new();
                    for a in &s.audit {
                        t.push_str(&format!(
                            "{} {} {} {} {}\n",
                            a.unix, a.event, a.summary, a.command, a.result
                        ));
                    }
                    chrome::code_block(ui, &t);
                }
                None => {
                    chrome::hint(ui, "Loading…");
                }
            }
            if let Some(m) = &self.message {
                ui.label(m);
            }
            if let Some(e) = &self.pending_error {
                ui.label(e);
            }
            if let Some(r) = want {
                self.propose(r);
            }
            if let Some(id) = restore {
                self.propose(Remedy::RestoreQuarantine { id });
            }
            if undo {
                self.propose(Remedy::UndoLast);
            }
        });
        let had_action = self.action_job.is_some();
        self.card(ui.ctx());
        if had_action && self.action_job.is_none() {
            self.refresh(ui.ctx());
        }
        let _ = PathBuf::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(kind: FindingKind) -> Finding {
        Finding::new(kind, Severity::Low, "x", "t", "e", Vec::new())
    }

    #[test]
    fn unchecked_or_damaged_never_reads_clean() {
        assert_eq!(
            scan_summary(&[finding(FindingKind::CouldNotCheck)], false).0,
            "COULDN'T CHECK EVERYTHING"
        );
        assert_eq!(
            scan_summary(&[finding(FindingKind::BaselineDamaged)], false).0,
            "BASELINE DAMAGED"
        );
        assert_eq!(scan_summary(&[], false).0, "NOTHING FLAGGED");
        assert_eq!(scan_summary(&[], true).0, "BASELINE RECORDED");
        assert_eq!(
            baseline_text(&BaselineStatus::Damaged("bad".into())).0,
            "BASELINE DAMAGED"
        );
    }

    #[test]
    fn no_approval_without_pointer_yes() {
        let dir = std::env::temp_dir().join(format!("lillith-sec-approval-{}", std::process::id()));
        let log = ConsentLog::open_in(dir.clone()).unwrap();
        let plan = RemedyPlan {
            id: "p-1".into(),
            remedy: Remedy::UndoLast,
            summary: "s".into(),
            steps: Vec::new(),
            undo: Vec::new(),
            elevated: false,
            tier_label: "confirm".into(),
            fingerprint: 7,
            staged: Vec::new(),
            prepare_dirs: Vec::new(),
            quarantine: None,
        };
        assert!(approval_from_card(&plan, None, false, &log).is_none());
        assert!(approval_from_card(&plan, Some(ContractChoice::No), true, &log).is_none());
        assert!(approval_from_card(&plan, Some(ContractChoice::Yes), false, &log).is_none());
        let a = approval_from_card(&plan, Some(ContractChoice::Yes), true, &log)
            .expect("pointer yes approves");
        assert_eq!(a.click.shown(), 7);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
