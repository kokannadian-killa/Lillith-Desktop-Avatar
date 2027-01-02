//! Forge tab: a local app-building workspace (slice 3: one Rust CLI
//! template). Create a project, add files (drop or "Add files"), ask the
//! local model for changes, view and comment on each change, build, test,
//! fix, package, stop, and make helper tools.
//!
//! Builds and tests run only in the existing bwrap sandbox from
//! `lillith_learn::workers::build` (no network, only the project folder
//! writable), and only after a primary mouse click on the Approve button
//! of the card that shows the exact command. No sandbox, no run.

use super::{SettingsTab, Shared};
use crate::chrome;
use crate::task::Task;
#[cfg(target_os = "linux")]
use lillith_core::access::commands;
use lillith_core::forge::workspace::{self, line_diff};
#[cfg(target_os = "linux")]
use lillith_core::forge::RUN_TIMEOUT;
use lillith_core::forge::{
    approve_click, Cancel, Card, ForgeApproval, ForgeProject, LocalModel, RunOutput, SandboxRunner,
    Step, Template,
};
use lillith_core::soul_contract::ClickConfirm;
#[cfg(target_os = "linux")]
use lillith_learn::workers::build as sbx;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Budgets for Forge builds: cargo needs more memory and time than the
/// practice defaults.
#[cfg(target_os = "linux")]
fn forge_budgets() -> sbx::BuildBudgets {
    sbx::BuildBudgets {
        compile_wall: Duration::from_secs(300),
        run_wall: Duration::from_secs(300),
        memory_bytes: 2 * 1024 * 1024 * 1024,
        cpu_s: 280,
        scratch_bytes: 512 * 1024 * 1024,
        fsize_bytes: 128 * 1024 * 1024,
        ..Default::default()
    }
}

/// The sandbox runner: reuses the public sandbox argv builder.
#[derive(Default)]
pub struct BwrapRunner {
    cancel_file: PathBuf,
}

impl BwrapRunner {
    /// Uses the tab's one cancel file, so Stop reaches the run and the
    /// approved command matches the one on the card.
    pub fn with_cancel_file(cancel_file: PathBuf) -> Self {
        Self { cancel_file }
    }

    pub fn new() -> Self {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        Self::with_cancel_file(
            std::env::temp_dir().join(format!("lillith-forge-cancel-{}-{n}", std::process::id())),
        )
    }

    #[cfg(target_os = "linux")]
    fn tools() -> Result<sbx::SandboxTools, String> {
        sbx::SandboxTools::from_found(sbx::FoundTools::detect()).map_err(|e| {
            format!("The sandbox can't run here ({e:?}); Forge refuses to build without it.")
        })
    }

    /// Stop wrapper: runs the sandbox argv and kills its process group
    /// when the cancel file appears (the tab's Stop button).
    #[cfg(target_os = "linux")]
    fn wrap(&self, argv: Vec<String>) -> Vec<String> {
        let script = "c=$1; shift; \"$@\" & p=$!; \
            while kill -0 \"$p\" 2>/dev/null; do \
            if [ -e \"$c\" ]; then kill -s KILL -- -$$ 2>/dev/null; exit 143; fi; \
            sleep 0.2; done; wait \"$p\"";
        let mut a = vec![
            "/bin/sh".to_string(),
            "-c".to_string(),
            script.to_string(),
            "forge-stop".to_string(),
            self.cancel_file.display().to_string(),
        ];
        a.extend(argv);
        a
    }

    #[cfg(target_os = "linux")]
    fn cargo_and_rustc(t: &sbx::SandboxTools) -> Result<(String, String, String), String> {
        let r = t
            .rust
            .as_ref()
            .ok_or("No Rust toolchain (cargo, rustc and cc) was found; Forge can't build.")?;
        let in_usr = r.sysroot.starts_with("/usr");
        let map = |p: PathBuf| -> String {
            if in_usr {
                p.display().to_string()
            } else {
                match p.strip_prefix(&r.sysroot) {
                    Ok(rel) => Path::new(sbx::RUST_MOUNT).join(rel).display().to_string(),
                    Err(_) => p.display().to_string(),
                }
            }
        };
        let cargo_host = if Path::new("/usr/bin/cargo").is_file() && in_usr {
            PathBuf::from("/usr/bin/cargo")
        } else if r.sysroot.join("bin/cargo").is_file() {
            r.sysroot.join("bin/cargo")
        } else if Path::new("/usr/bin/cargo").is_file() {
            PathBuf::from("/usr/bin/cargo")
        } else {
            return Err("cargo was not found; Forge can't build.".into());
        };
        let cargo = if cargo_host.starts_with(&r.sysroot) || cargo_host.starts_with("/usr") {
            map(cargo_host)
        } else {
            cargo_host.display().to_string()
        };
        Ok((cargo, map(r.rustc.clone()), r.linker.display().to_string()))
    }

    #[cfg(target_os = "linux")]
    fn inner(&self, cmd: &str) -> Result<Vec<String>, String> {
        let t = Self::tools()?;
        let (cargo, rustc, linker) = Self::cargo_and_rustc(&t)?;
        Ok(vec![
            "/usr/bin/env".into(),
            "CARGO_HOME=/tmp/cargo-home".into(),
            "CARGO_TARGET_DIR=/work/target".into(),
            "CARGO_NET_OFFLINE=true".into(),
            format!("RUSTC={rustc}"),
            // The resolved compiler: /usr/bin/cc goes through
            // /etc/alternatives, which is not in the sandbox.
            format!("CARGO_BUILD_RUSTFLAGS=-C linker={linker}"),
            cargo,
            cmd.into(),
            "--offline".into(),
            "-j".into(),
            "1".into(),
        ])
    }

    #[cfg(target_os = "linux")]
    fn sandbox(&self, project: &Path, inner: &[String]) -> Result<Vec<String>, String> {
        let t = Self::tools()?;
        let extra = t
            .rust
            .as_ref()
            .map(|r| r.sysroot.clone())
            .filter(|s| !s.starts_with("/usr"));
        Ok(sbx::sandbox_argv(
            &t,
            project,
            &forge_budgets(),
            sbx::BuildStep::Compile,
            inner,
            extra.as_deref(),
        ))
    }
}

#[cfg(target_os = "linux")]
impl SandboxRunner for BwrapRunner {
    fn available(&self) -> Result<(), String> {
        let t = Self::tools()?;
        Self::cargo_and_rustc(&t).map(|_| ())
    }

    fn planned_argv(&self, project: &Path, inner: &[String]) -> Result<Vec<String>, String> {
        Ok(self.wrap(self.sandbox(project, inner)?))
    }

    fn run(
        &mut self,
        project: &Path,
        inner: &[String],
        cancel: &Cancel,
        sink: &mut dyn FnMut(&str),
    ) -> Result<RunOutput, String> {
        let argv = self.wrap(self.sandbox(project, inner)?);
        let _ = std::fs::remove_file(&self.cancel_file);
        // Watcher: Stop all or the safeword (in this or another Lillith
        // process) ends the run even while the window is not repainting.
        let watch_done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let watcher = {
            let done = watch_done.clone();
            let file = self.cancel_file.clone();
            let cancel = cancel.clone();
            let hush = lillith_core::access::kill_switch::hush_epoch();
            std::thread::spawn(move || {
                while !done.load(std::sync::atomic::Ordering::SeqCst) {
                    if cancel.is_cancelled()
                        || lillith_core::access::stop_session::disarmed()
                        || lillith_core::access::kill_switch::hush_epoch() != hush
                    {
                        let _ = std::fs::write(&file, b"stop");
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            })
        };
        let mut cmd = lillith_core::proc::command(&argv[0]);
        cmd.args(&argv[1..]);
        let ids = sbx::ScrubIds::detect(project);
        let mut scrub = sbx::StreamScrubber::new(ids.clone());
        let mut shown = String::new();
        let out = {
            let mut line_sink = |line: &str| {
                let s = scrub.push(&format!("{line}\n"));
                if !s.is_empty() {
                    shown.push_str(&s);
                    sink(&s);
                }
            };
            commands::run_child_streaming(
                cmd,
                RUN_TIMEOUT + Duration::from_secs(10),
                256 * 1024,
                &mut line_sink,
            )
        };
        watch_done.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = watcher.join();
        let stopped_by_button = self.cancel_file.exists() || cancel.is_cancelled();
        let _ = std::fs::remove_file(&self.cancel_file);
        let out = out.map_err(|e| format!("could not start the sandbox: {e}"))?;
        let rest = scrub.finish(false);
        if !rest.is_empty() {
            shown.push_str(&rest);
            sink(&rest);
        }
        let ok = out.trim_end().ends_with("[exit 0]") && !stopped_by_button;
        let stopped = stopped_by_button || commands::was_stopped(&out);
        // The status line run_child adds is kept; the full text is scrubbed again
        // in case a streamed piece was cut.
        let _ = shown;
        Ok(RunOutput {
            ok,
            stopped,
            text: sbx::scrub_output(&out, &ids, false),
        })
    }

    fn build_inner(&self) -> Result<Vec<String>, String> {
        self.inner("build")
    }
    fn test_inner(&self) -> Result<Vec<String>, String> {
        self.inner("test")
    }
}

#[cfg(not(target_os = "linux"))]
impl SandboxRunner for BwrapRunner {
    fn available(&self) -> Result<(), String> {
        Err(
            "Forge builds need the Linux sandbox (bwrap); on this system Forge refuses to build."
                .into(),
        )
    }
    fn planned_argv(&self, _p: &Path, _i: &[String]) -> Result<Vec<String>, String> {
        self.available().map(|_| Vec::new())
    }
    fn run(
        &mut self,
        _p: &Path,
        _i: &[String],
        _c: &Cancel,
        _s: &mut dyn FnMut(&str),
    ) -> Result<RunOutput, String> {
        self.available().map(|_| RunOutput::default())
    }
    fn build_inner(&self) -> Result<Vec<String>, String> {
        self.available().map(|_| Vec::new())
    }
    fn test_inner(&self) -> Result<Vec<String>, String> {
        self.available().map(|_| Vec::new())
    }
}

/// The local model on loopback, from `[llm]` in config.toml.
pub struct LoopbackModel {
    pub config_path: PathBuf,
}

impl LoopbackModel {
    pub fn check(&self) -> Result<(), String> {
        let cfg = lillith_setup::config::load(&self.config_path)
            .map_err(|e| format!("The local model settings can't be read ({e})."))?;
        let url = match cfg.backend {
            lillith_setup::config::Backend::LlamaServer => cfg.server(),
            lillith_setup::config::Backend::Ollama => cfg.ollama(),
        };
        url.map(|_| ())
            .map_err(|e| format!("The local model address isn't a loopback address ({e})."))
    }
}

impl LocalModel for LoopbackModel {
    fn complete(&mut self, system: &str, prompt: &str) -> Result<String, String> {
        let cfg = lillith_setup::config::load(&self.config_path).map_err(|e| e.to_string())?;
        let opts = lillith_setup::check::ChatTestOptions {
            connect_timeout: Duration::from_secs(2),
            timeout: Duration::from_secs(300),
            max_tokens: 3000,
            system_prompt: Some(system.to_string()),
        };
        lillith_setup::check::test_chat_with(&cfg, prompt, &opts)
            .map_err(|e| format!("The local model isn't available ({e})."))
    }
}

/// What a background job returns.
enum Done {
    Project(Result<ForgeProject, String>),
    Changed(Result<usize, String>, ForgeProject),
    Ran(Result<RunOutput, String>, ForgeProject, Step),
    Packaged(Result<PathBuf, String>, ForgeProject),
}

#[derive(Clone)]
enum CardKind {
    Run(Step),
    Overwrite,
}

/// The plain-wording lines of the overwrite card: the project folder,
/// each file that would be replaced, and that the dropped originals are
/// kept. Not a command, and never shown as one.
fn overwrite_card_lines(root: &str, names: &[String]) -> Vec<String> {
    let mut lines = vec![format!("Project folder: {root}")];
    lines.extend(names.iter().map(|n| format!("Will be replaced: {n}")));
    lines.push("The originals you dropped or added are kept.".into());
    lines
}

/// The Forge tab.
pub struct ForgeTab {
    projects_root: PathBuf,
    config_path: PathBuf,
    name: String,
    project: Option<ForgeProject>,
    request: String,
    tool_request: String,
    selected: Option<String>,
    note_edit: String,
    log: Arc<Mutex<Vec<String>>>,
    stream: Option<Receiver<String>>,
    live: Vec<String>,
    job: Option<Task<Done>>,
    cancel: Cancel,
    runner_cancel_file: PathBuf,
    /// Safeword (hush) epoch when the running job started.
    hush_at_start: u64,
    card: Option<(CardKind, Card)>,
    pending_overwrite: Vec<(PathBuf, String)>,
    overwrite_ok: Vec<String>,
    status: String,
    fix_attempts: u32,
    dialog: Option<Task<Option<Vec<PathBuf>>>>,
    sandbox_state: Result<(), String>,
    model_state: Result<(), String>,
}

impl ForgeTab {
    pub fn new(shared: &Shared) -> Self {
        let root = lillith_core::config::Config::load(&shared.config_path)
            .ok()
            .and_then(|c| c.build.resolved_projects_dir())
            .unwrap_or_else(|| std::env::temp_dir().join("lillith-builds"))
            .join("forge");
        let runner = BwrapRunner::new();
        let sandbox_state = runner.available();
        let model_state = LoopbackModel {
            config_path: shared.config_path.clone(),
        }
        .check();
        Self {
            projects_root: root,
            config_path: shared.config_path.clone(),
            name: String::new(),
            project: None,
            request: String::new(),
            tool_request: String::new(),
            selected: None,
            note_edit: String::new(),
            log: Arc::new(Mutex::new(Vec::new())),
            stream: None,
            live: Vec::new(),
            job: None,
            cancel: Cancel::new(),
            runner_cancel_file: runner.cancel_file.clone(),
            hush_at_start: lillith_core::access::kill_switch::hush_epoch(),
            card: None,
            pending_overwrite: Vec::new(),
            overwrite_ok: Vec::new(),
            status: String::new(),
            fix_attempts: 0,
            dialog: None,
            sandbox_state,
            model_state,
        }
    }

    fn busy(&self) -> bool {
        self.job.is_some()
    }

    fn say(&mut self, s: impl Into<String>) {
        let s = s.into();
        self.status = s.clone();
        self.live.push(s);
    }

    fn stopped_globally() -> bool {
        lillith_core::access::stop_session::disarmed()
    }

    /// Why an action can't run now, if it can't.
    fn blocked(
        &self,
        needs_project: bool,
        needs_sandbox: bool,
        needs_model: bool,
    ) -> Option<String> {
        if self.busy() {
            return Some("Wait for the current job to finish, or press Stop.".into());
        }
        if Self::stopped_globally() {
            return Some("Stopped by the kill switch; re-arm first.".into());
        }
        if needs_project && self.project.is_none() {
            return Some("Create or open a project first.".into());
        }
        if needs_sandbox {
            if let Err(e) = &self.sandbox_state {
                return Some(e.clone());
            }
        }
        if needs_model {
            if let Err(e) = &self.model_state {
                return Some(e.clone());
            }
        }
        None
    }

    fn take_project(&mut self) -> ForgeProject {
        self.project.take().expect("project")
    }

    fn start_model_job(
        &mut self,
        ctx: &egui::Context,
        f: impl FnOnce(&mut ForgeProject, &mut dyn LocalModel) -> Result<usize, String> + Send + 'static,
    ) {
        let mut p = self.take_project();
        let mut m = LoopbackModel {
            config_path: self.config_path.clone(),
        };
        self.job = Some(Task::spawn(ctx, "forge-model", move || {
            let r = f(&mut p, &mut m);
            Done::Changed(r, p)
        }));
    }

    fn add_files(&mut self, files: Vec<PathBuf>) {
        let Some(p) = self.project.as_ref() else {
            self.say("Create or open a project first.");
            return;
        };
        let root = p.root.clone();
        let hash = p.source_hash().unwrap_or_default();
        let ok = self.overwrite_ok.clone();
        let rep = workspace::import_files(&root, "", &files, &move |r| ok.iter().any(|x| x == r));
        self.overwrite_ok.clear();
        if let Some(p) = self.project.as_mut() {
            for rel in &rep.copied {
                let after = std::fs::read(root.join(rel))
                    .map(|b| String::from_utf8_lossy(&b).into_owned())
                    .unwrap_or_default();
                p.changes.push(workspace::Change {
                    file: rel.clone(),
                    before: String::new(),
                    after,
                    comment: "copied into the project from a dropped or added file; the original was kept".into(),
                    note: String::new(),
                });
            }
        }
        let mut msg = format!("Copied {} file(s); originals kept.", rep.copied.len());
        for r in &rep.refused {
            msg.push_str(&format!(" Refused: {r}."));
        }
        if !rep.needs_overwrite.is_empty() {
            let names: Vec<String> = rep.needs_overwrite.iter().map(|(_, r)| r.clone()).collect();
            self.pending_overwrite = rep.needs_overwrite.clone();
            // Plain wording, not a command: the project folder, then each
            // file that would be replaced. The approval is bound to this
            // list and the source hash through the card fingerprint.
            let root = self
                .project
                .as_ref()
                .map(|p| p.root.display().to_string())
                .unwrap_or_default();
            let argv = overwrite_card_lines(&root, &names);
            self.card = Some((
                CardKind::Overwrite,
                Card {
                    step: Step::Build,
                    argv,
                    source_hash: hash,
                },
            ));
            msg.push_str(&format!(
                " Already exist: {}. Approve to overwrite.",
                names.join(", ")
            ));
        }
        self.say(msg);
    }

    fn runner(&self) -> BwrapRunner {
        BwrapRunner::with_cancel_file(self.runner_cancel_file.clone())
    }

    /// Ends a running build: Stop, Stop all, the safeword, or closing.
    fn stop_running(&mut self, why: &str) {
        self.cancel.cancel();
        let _ = std::fs::write(&self.runner_cancel_file, b"stop");
        self.card = None;
        self.say(why);
    }

    fn propose(&mut self, step: Step) {
        let runner = self.runner();
        let Some(p) = self.project.as_ref() else {
            return;
        };
        match p.card(&runner, step) {
            Ok(c) => self.card = Some((CardKind::Run(step), c)),
            Err(e) => self.say(e),
        }
    }

    /// Runs an approved step in the background.
    fn run_step(&mut self, ctx: &egui::Context, step: Step, mut approval: ForgeApproval) {
        let mut p = self.take_project();
        let mut runner = self.runner();
        self.cancel = Cancel::new();
        self.hush_at_start = lillith_core::access::kill_switch::hush_epoch();
        let cancel = self.cancel.clone();
        let (tx, rx) = channel();
        self.stream = Some(rx);
        let repaint = ctx.clone();
        self.job = Some(Task::spawn(ctx, "forge-run", move || {
            let mut sink = |s: &str| {
                let _ = tx.send(s.to_string());
                repaint.request_repaint();
            };
            let r = p.run_approved(&mut runner, step, &mut approval, &cancel, &mut sink);
            Done::Ran(r, p, step)
        }));
    }

    /// The Approve button: senses clicks but can't take focus, so only a
    /// primary mouse click approves, never Tab + Enter or Space.
    fn approve_button(ui: &mut egui::Ui) -> egui::Response {
        let galley = ui.painter().layout_no_wrap(
            "Approve".into(),
            egui::FontId::proportional(14.0),
            egui::Color32::WHITE,
        );
        let size = galley.size() + egui::vec2(24.0, 10.0);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let r = ui.interact(rect, ui.id().with("forge-approve"), egui::Sense::CLICK);
        ui.painter()
            .rect_filled(rect, 4.0, egui::Color32::from_rgb(120, 20, 30));
        ui.painter().galley(
            rect.min + egui::vec2(12.0, 5.0),
            galley,
            egui::Color32::WHITE,
        );
        r
    }

    fn show_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some((kind, card)) = self.card.clone() else {
            return;
        };
        let mut approve = false;
        let mut decline = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            let title = match &kind {
                CardKind::Run(s) => format!("Approve {}?", s.word()),
                CardKind::Overwrite => "Overwrite existing files?".into(),
            };
            ui.label(egui::RichText::new(title).strong());
            match &kind {
                CardKind::Overwrite => {
                    ui.label("These files already exist in the project and will be replaced by copies (your originals stay as they are):");
                    for line in &card.argv {
                        ui.label(workspace::show_safe(line));
                    }
                }
                CardKind::Run(_) => {
                    ui.label("Exact command:");
                    chrome::code_block(ui, &card.command_line());
                }
            }
            // What changed since the project was opened, with the reason,
            // shown before Ko approves the build or test.
            if let (CardKind::Run(_), Some(p)) = (&kind, self.project.as_ref()) {
                if !p.changes.is_empty() {
                    ui.label("Changed files and why:");
                    let mut seen: Vec<&str> = Vec::new();
                    for ch in p.changes.iter().rev() {
                        if seen.contains(&ch.file.as_str()) {
                            continue;
                        }
                        seen.push(&ch.file);
                        let why = if ch.comment.trim().is_empty() {
                            "(no comment)"
                        } else {
                            ch.comment.as_str()
                        };
                        ui.label(workspace::show_safe(&format!("{}: {}", ch.file, why)));
                    }
                }
            }
            ui.label(format!("Project source hash: {}", card.source_hash));
            ui.label("Runs only in the sandbox: no network, only the project folder is writable. One use; any change needs a new click.");
            ui.horizontal(|ui| {
                let b = Self::approve_button(ui);
                if b.clicked_by(egui::PointerButton::Primary) {
                    // The only place a Forge approval is created: a primary
                    // mouse click on this non-focusable Approve button.
                    let click = ClickConfirm::pointer_clicked("settings forge card", card.fingerprint());
                    match &kind {
                        CardKind::Run(step) => match approve_click(&click, &card) {
                            Ok(a) => {
                                self.card = None;
                                self.run_step(ctx, *step, a);
                            }
                            Err(e) => self.status = e,
                        },
                        CardKind::Overwrite => {
                            // Bound to exactly what the card showed: the
                            // same file list, project folder and hash.
                            let names: Vec<String> = self
                                .pending_overwrite
                                .iter()
                                .map(|(_, r)| r.clone())
                                .collect();
                            let root = self
                                .project
                                .as_ref()
                                .map(|p| p.root.display().to_string())
                                .unwrap_or_default();
                            let now = self
                                .project
                                .as_ref()
                                .and_then(|p| p.source_hash().ok())
                                .unwrap_or_default();
                            let shown = Card {
                                step: card.step,
                                argv: overwrite_card_lines(&root, &names),
                                source_hash: now,
                            };
                            if click.shown() != card.fingerprint()
                                || shown.fingerprint() != card.fingerprint()
                            {
                                self.status =
                                    "The files or the project changed since this card was shown; nothing was replaced. Add the files again."
                                        .into();
                            } else {
                                approve = true;
                            }
                        }
                    }
                }
                if ui.button("Decline").clicked() {
                    decline = true;
                }
            });
        });
        if approve {
            let files: Vec<PathBuf> = self
                .pending_overwrite
                .iter()
                .map(|(s, _)| s.clone())
                .collect();
            self.overwrite_ok = self
                .pending_overwrite
                .iter()
                .map(|(_, r)| r.clone())
                .collect();
            self.pending_overwrite.clear();
            self.card = None;
            self.add_files(files);
        }
        if decline {
            self.card = None;
            self.pending_overwrite.clear();
            self.say("Declined; nothing ran.");
        }
    }

    fn poll(&mut self) {
        if self.busy()
            && (Self::stopped_globally()
                || lillith_core::access::kill_switch::hush_epoch() != self.hush_at_start)
            && !self.cancel.is_cancelled()
        {
            self.stop_running("Stopped by Stop all or the safeword.");
        }
        if let Some(rx) = &self.stream {
            let lines: Vec<String> = rx.try_iter().collect();
            for l in lines {
                self.live.push(l.trim_end().to_string());
            }
        }
        if let Some(d) = self.dialog.as_mut().and_then(|d| d.poll()) {
            self.dialog = None;
            if let Some(files) = d {
                self.add_files(files);
            }
        }
        let Some(done) = self.job.as_mut().and_then(|j| j.poll()) else {
            return;
        };
        self.job = None;
        self.stream = None;
        match done {
            Done::Project(Ok(p)) => {
                self.say(format!("Project {} ready.", p.name));
                self.project = Some(p);
            }
            Done::Project(Err(e)) => self.say(e),
            Done::Changed(r, p) => {
                self.project = Some(p);
                match r {
                    Ok(n) => self.say(format!("{n} file change(s) written.")),
                    Err(e) => self.say(e),
                }
            }
            Done::Packaged(r, p) => {
                self.project = Some(p);
                match r {
                    Ok(path) => self.say(format!("Packaged into {}", path.display())),
                    Err(e) => self.say(e),
                }
            }
            Done::Ran(r, p, step) => {
                self.project = Some(p);
                match r {
                    Ok(o) if o.stopped => self.say(format!("{} stopped.", step.word())),
                    Ok(o) if o.ok => {
                        self.say(format!("{} ok.", step.word()));
                        self.fix_attempts = 0;
                    }
                    Ok(o) => {
                        let tail: String = o
                            .text
                            .chars()
                            .rev()
                            .take(600)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect();
                        self.say(format!("{} failed: {tail}", step.word()));
                    }
                    Err(e) => self.say(e),
                }
            }
        }
    }

    fn button(ui: &mut egui::Ui, label: &str, why: Option<&String>) -> bool {
        let r = ui
            .add_enabled(why.is_none(), egui::Button::new(label))
            .on_disabled_hover_text(why.cloned().unwrap_or_default());
        let _ = why;
        r.clicked()
    }
}

#[cfg(feature = "file-dialog")]
fn pick_files(ctx: &egui::Context) -> Option<Task<Option<Vec<PathBuf>>>> {
    Some(Task::spawn(ctx, "forge-add-files", || {
        rfd::FileDialog::new()
            .set_title("Add files to the Forge project")
            .pick_files()
    }))
}

#[cfg(not(feature = "file-dialog"))]
fn pick_files(_ctx: &egui::Context) -> Option<Task<Option<Vec<PathBuf>>>> {
    None
}

impl SettingsTab for ForgeTab {
    fn id(&self) -> &str {
        "forge"
    }
    fn title(&self) -> &str {
        "Forge"
    }
    fn rune(&self) -> usize {
        11
    }
    fn busy(&self) -> bool {
        self.busy()
    }
    fn tick(&mut self, _ctx: &egui::Context, _shared: &mut Shared) {
        self.poll();
    }

    fn ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        self.poll();
        let ctx = ui.ctx().clone();
        chrome::section(
            ui,
            "Forge",
            Some("local, sandbox, click to approve"),
            |ui| {
                ui.label("Build apps locally. Builds and tests run only in the sandbox after you click Approve on the card.");
            },
        );
        if let Err(e) = &self.sandbox_state {
            ui.colored_label(egui::Color32::LIGHT_RED, e.clone());
        }
        if let Err(e) = &self.model_state {
            ui.colored_label(egui::Color32::LIGHT_RED, e.clone());
        }

        // Project
        ui.horizontal(|ui| {
            ui.label("Project name:");
            ui.text_edit_singleline(&mut self.name);
            let why = self.blocked(false, false, false);
            if Self::button(ui, "Create project", why.as_ref()) {
                let root = self.projects_root.clone();
                let name = self.name.trim().to_string();
                self.job = Some(Task::spawn(&ctx, "forge-create", move || {
                    Done::Project(ForgeProject::create(&root, &name, Template::RustCli))
                }));
            }
            if Self::button(ui, "Open project", why.as_ref()) {
                let root = self.projects_root.join(self.name.trim());
                let name = self.name.trim().to_string();
                self.project = ForgeProject::open(root, &name)
                    .ok()
                    .filter(|p| p.root.is_dir());
                if self.project.is_none() {
                    self.status = "No such project.".into();
                }
            }
        });
        ui.label(format!("Projects folder: {}", self.projects_root.display()));

        // Files: drop or Add files
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() && self.project.is_some() {
            self.add_files(dropped);
        }
        ui.horizontal(|ui| {
            let why = self.blocked(true, false, false).or_else(|| {
                cfg!(not(feature = "file-dialog"))
                    .then(|| "This build has no file dialog; drop files instead.".to_string())
            });
            if Self::button(ui, "Add files", why.as_ref()) {
                match pick_files(&ctx) {
                    Some(t) => self.dialog = Some(t),
                    None => self.say("This build has no file dialog; drop files instead."),
                }
            }
            ui.label("or drop files here (copies; originals are kept)");
        });

        // Ask for changes
        ui.label("Ask for changes:");
        ui.text_edit_multiline(&mut self.request);
        let why = self.blocked(true, false, true);
        if Self::button(ui, "Ask for changes", why.as_ref()) {
            let req = self.request.clone();
            self.start_model_job(&ctx, move |p, m| p.ask_changes(m, &req));
        }

        // Build / test / fix / package / stop / tool
        ui.horizontal(|ui| {
            let why = self.blocked(true, true, false);
            if Self::button(ui, "Build", why.as_ref()) {
                self.propose(Step::Build);
            }
            if Self::button(ui, "Test", why.as_ref()) {
                self.propose(Step::Test);
            }
            let fix_why = self.blocked(true, false, true).or_else(|| {
                let cap = self.project.as_ref().map(|p| p.fix_cap).unwrap_or(0);
                (self.fix_attempts >= cap).then(|| format!("Fix limit reached ({cap})."))
            });
            if Self::button(ui, "Fix", fix_why.as_ref()) {
                self.fix_attempts += 1;
                let out = self.status.clone();
                let n = self.fix_attempts;
                self.start_model_job(&ctx, move |p, m| p.fix_once(m, &out, n));
            }
            let why = self.blocked(true, false, false);
            if Self::button(ui, "Package", why.as_ref()) {
                let mut p = self.take_project();
                self.job = Some(Task::spawn(&ctx, "forge-package", move || {
                    let r = p.package();
                    Done::Packaged(r, p)
                }));
            }
            let stop_why = (!self.busy()).then(|| "Nothing is running.".to_string());
            if Self::button(ui, "Stop", stop_why.as_ref()) {
                self.stop_running("Stopping…");
            }
        });
        ui.horizontal(|ui| {
            ui.label("Helper tool:");
            ui.text_edit_singleline(&mut self.tool_request);
            let why = self.blocked(true, false, true);
            if Self::button(ui, "Make helper tool", why.as_ref()) {
                let req = self.tool_request.clone();
                self.start_model_job(&ctx, move |p, m| p.make_tool(m, &req));
            }
            ui.label("(saved under tools/, never run automatically)");
        });

        self.show_card(ui, &ctx);

        if !self.status.is_empty() {
            ui.label(workspace::show_safe(&self.status));
        }

        // Files and changes beside the code
        let mut pending_note: Option<(String, String)> = None;
        if let Some(p) = self.project.as_ref() {
            let files = workspace::source_files(&p.root).unwrap_or_default();
            ui.columns(2, |c| {
                c[0].label("Files");
                for f in &files {
                    if c[0]
                        .selectable_label(self.selected.as_deref() == Some(f), f)
                        .clicked()
                    {
                        self.selected = Some(f.clone());
                        self.note_edit = p
                            .changes
                            .iter()
                            .rev()
                            .find(|ch| ch.file == *f)
                            .map(|ch| ch.note.clone())
                            .unwrap_or_default();
                    }
                }
                if let Some(sel) = self.selected.clone() {
                    let code = std::fs::read_to_string(p.root.join(&sel)).unwrap_or_default();
                    c[1].label(sel.to_string());
                    egui::ScrollArea::vertical()
                        .id_salt("forge-code")
                        .max_height(260.0)
                        .show(&mut c[1], |ui| {
                            chrome::code_block(ui, &code);
                        });
                }
            });
            if let Some(sel) = self.selected.clone() {
                ui.label("Changes to this file:");
                let changes: Vec<_> = p
                    .changes
                    .iter()
                    .filter(|c| c.file == sel)
                    .cloned()
                    .collect();
                for ch in changes.iter().rev().take(5) {
                    ui.label(format!("Comment: {}", workspace::show_safe(&ch.comment)));
                    egui::ScrollArea::vertical()
                        .id_salt(format!("forge-diff-{}", ch.comment.len()))
                        .max_height(160.0)
                        .show(ui, |ui| {
                            chrome::code_block(ui, &line_diff(&ch.before, &ch.after));
                        });
                }
                let mut save_note = false;
                ui.horizontal(|ui| {
                    ui.label("Your note for the next fix:");
                    ui.text_edit_singleline(&mut self.note_edit);
                    save_note = ui.button("Save note").clicked();
                });
                if save_note {
                    pending_note = Some((sel.clone(), self.note_edit.clone()));
                }
            }
            let tools = lillith_core::forge::tool_forge::list_tools(&p.root);
            if !tools.is_empty() {
                ui.label(format!("Helper tools (not run): {}", tools.join(", ")));
            }
        }

        if let Some((f, n)) = pending_note {
            if let Some(p) = self.project.as_mut() {
                p.set_note(&f, &n);
            }
        }

        ui.separator();
        ui.label("Log");
        egui::ScrollArea::vertical()
            .id_salt("forge-log")
            .max_height(200.0)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for l in self.live.iter().rev().take(400).rev() {
                    ui.monospace(workspace::show_safe(l));
                }
            });
        let _ = shared;
        let _ = &self.log;
    }
}

impl Drop for ForgeTab {
    /// Closing the settings window or quitting ends a running build.
    fn drop(&mut self) {
        self.cancel.cancel();
        let _ = std::fs::write(&self.runner_cancel_file, b"stop");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lillith_core::forge::workspace::source_hash;
    #[cfg(not(target_os = "linux"))]
    use lillith_learn::workers::build as sbx;

    struct Scripted(Vec<String>, Vec<String>);
    impl LocalModel for Scripted {
        fn complete(&mut self, _s: &str, prompt: &str) -> Result<String, String> {
            self.1.push(prompt.to_string());
            if self.0.is_empty() {
                Err("script exhausted".into())
            } else {
                Ok(self.0.remove(0))
            }
        }
    }

    fn approve(p: &ForgeProject, r: &BwrapRunner, step: Step) -> (Card, ForgeApproval) {
        let card = p.card(r, step).unwrap();
        // Stands in for the Approve button click (tests only).
        let click = ClickConfirm::pointer_clicked("forge test", card.fingerprint());
        let a = approve_click(&click, &card).unwrap();
        (card, a)
    }

    #[test]
    fn forge_output_scrub_hides_planted_identifiers() {
        let ids = sbx::ScrubIds {
            project: Some("/home/ko/Projects/lillith-builds/forge/demo".into()),
            home: Some("/home/ko".into()),
            hostname: Some("ko-laptop".into()),
            username: Some("ko".into()),
        };
        let text = "error[E0425]: x\n --> /home/ko/Projects/lillith-builds/forge/demo/src/main.rs:4:5\n host ko-laptop user ko; /home/kofi token tokio Kotlin";
        let mut sc = sbx::StreamScrubber::new(ids.clone());
        let mut streamed = String::new();
        for ch in text.chars() {
            streamed.push_str(&sc.push(&ch.to_string()));
        }
        streamed.push_str(&sc.finish(false));
        for out in [sbx::scrub_output(text, &ids, false), streamed] {
            assert!(out.contains("/work/src/main.rs:4:5"), "{out}");
            assert!(!out.contains("/home/ko/"), "{out}");
            assert!(!out.contains("ko-laptop"), "{out}");
            assert!(!out.contains("user ko"), "{out}");
            assert!(out.contains("/home/kofi token tokio Kotlin"), "{out}");
        }
    }

    #[test]
    fn real_sandbox_end_to_end_broken_then_fixed_then_packaged() {
        let mut runner = BwrapRunner::new();
        if let Err(e) = runner.available() {
            eprintln!("SKIP real_sandbox_end_to_end_broken_then_fixed_then_packaged: {e}");
            return;
        }
        let root = std::env::temp_dir().join(format!("lillith-forge-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut p = ForgeProject::create(&root, "e2e", Template::RustCli).unwrap();
        let broken = "=== FILE: src/lib.rs ===\n=== COMMENT: adds add (broken on purpose) ===\n//! Library of the app; main.rs calls into it.\n\npub fn greet(name: &str) -> String {\n    format!(\"Hello, {name}!\")\n}\n\npub fn add(a: i32, b: i32) -> i32 {\n    a - b\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn adds() {\n        assert_eq!(super::add(2, 3), 5);\n    }\n}\n=== END ===\n";
        let fixed = "=== FILE: src/lib.rs ===\n=== COMMENT: add should add, not subtract ===\n//! Library of the app; main.rs calls into it.\n\npub fn greet(name: &str) -> String {\n    format!(\"Hello, {name}!\")\n}\n\npub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn adds() {\n        assert_eq!(super::add(2, 3), 5);\n    }\n}\n=== END ===\n";
        let mut model = Scripted(vec![broken.into(), fixed.into()], Vec::new());
        p.ask_changes(&mut model, "add an add function").unwrap();
        assert!(p
            .changes
            .last()
            .unwrap()
            .comment
            .contains("broken on purpose"));
        let cancel = Cancel::new();

        let (_, mut a) = approve(&p, &runner, Step::Build);
        let mut log = String::new();
        let b = p
            .run_approved(&mut runner, Step::Build, &mut a, &cancel, &mut |s| {
                log.push_str(s)
            })
            .unwrap();
        assert!(b.ok, "build: {}", b.text);

        let (card, mut a) = approve(&p, &runner, Step::Test);
        assert!(
            card.command_line().contains("test --offline"),
            "{}",
            card.command_line()
        );
        let t = p
            .run_approved(&mut runner, Step::Test, &mut a, &cancel, &mut |_| {})
            .unwrap();
        assert!(!t.ok, "broken version must fail its test: {}", t.text);
        assert!(t.text.contains("adds"), "{}", t.text);

        // The stale approval can't be reused after the fix changes sources.
        p.fix_once(&mut model, &t.text, 1).unwrap();
        let reuse = p.run_approved(&mut runner, Step::Test, &mut a, &cancel, &mut |_| {});
        assert!(reuse.is_err());

        let (_, mut a) = approve(&p, &runner, Step::Test);
        let t = p
            .run_approved(&mut runner, Step::Test, &mut a, &cancel, &mut |_| {})
            .unwrap();
        assert!(t.ok, "fixed version must pass: {}", t.text);

        let out = p.package().unwrap();
        assert!(out.join("e2e").is_file());
        assert!(out.join("FILES.txt").is_file());

        // No host identifiers in Forge output.
        let all = format!("{}{}{}", b.text, t.text, log);
        if let Some(h) = std::env::var_os("HOME") {
            let h = h.to_string_lossy().into_owned();
            if h.len() > 1 {
                assert!(!all.contains(&h), "home leaked: {all}");
            }
        }
        assert!(
            !all.contains(&*root.to_string_lossy()),
            "project path leaked: {all}"
        );
        let _ = source_hash(&p.root).unwrap();
        eprintln!("RAN-BWRAP real_sandbox_end_to_end_broken_then_fixed_then_packaged");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stop_kills_a_running_sandbox_command() {
        let mut runner = BwrapRunner::new();
        if let Err(e) = runner.available() {
            eprintln!("SKIP stop_kills_a_running_sandbox_command: {e}");
            return;
        }
        let root = std::env::temp_dir().join(format!("lillith-forge-stop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let cancel = Cancel::new();
        let file = runner.cancel_file.clone();
        let t0 = std::time::Instant::now();
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_secs(2));
                let _ = std::fs::write(&file, b"stop");
            });
            let out = runner
                .run(
                    &root,
                    &["/bin/sleep".into(), "120".into()],
                    &cancel,
                    &mut |_| {},
                )
                .unwrap();
            assert!(out.stopped && !out.ok, "{out:?}");
        });
        assert!(t0.elapsed() < Duration::from_secs(30), "stop took too long");
        eprintln!("RAN-BWRAP stop_kills_a_running_sandbox_command");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn forge_overwrite_card_uses_plain_wording_bound_to_files_and_hash() {
        let base = std::env::temp_dir().join(format!(
            "lillith-forge-overwrite-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let root = base.join("proj");
        let p = ForgeProject::create(&root, "proj", Template::RustCli).unwrap();
        let project_root = p.root.clone();
        std::fs::write(project_root.join("notes.txt"), "old").unwrap();
        let drop_dir = base.join("dropped");
        std::fs::create_dir_all(&drop_dir).unwrap();
        let dropped = drop_dir.join("notes.txt");
        std::fs::write(&dropped, "new").unwrap();

        let runner = BwrapRunner::new();
        let mut tab = ForgeTab {
            projects_root: base.clone(),
            config_path: base.join("config.toml"),
            name: String::new(),
            project: Some(p),
            request: String::new(),
            tool_request: String::new(),
            selected: None,
            note_edit: String::new(),
            log: Arc::new(Mutex::new(Vec::new())),
            stream: None,
            live: Vec::new(),
            job: None,
            cancel: Cancel::new(),
            runner_cancel_file: runner.cancel_file.clone(),
            hush_at_start: 0,
            card: None,
            pending_overwrite: Vec::new(),
            overwrite_ok: Vec::new(),
            status: String::new(),
            fix_attempts: 0,
            dialog: None,
            sandbox_state: Ok(()),
            model_state: Ok(()),
        };
        tab.add_files(vec![dropped.clone()]);
        let (kind, card) = tab.card.clone().expect("overwrite card");
        assert!(matches!(kind, CardKind::Overwrite));
        assert!(
            !card.argv.iter().any(|a| a.contains("copy-overwrite")),
            "{:?}",
            card.argv
        );
        assert_eq!(
            card.argv[0],
            format!("Project folder: {}", project_root.display())
        );
        assert!(card.argv.iter().any(|a| a == "Will be replaced: notes.txt"));
        assert!(card
            .argv
            .iter()
            .any(|a| a.contains("originals") && a.contains("kept")));
        // Nothing was replaced before a click, and the original is kept.
        assert_eq!(
            std::fs::read_to_string(project_root.join("notes.txt")).unwrap(),
            "old"
        );
        assert_eq!(std::fs::read_to_string(&dropped).unwrap(), "new");

        // Bound to the file list, the folder and the hash.
        let same = Card {
            step: card.step,
            argv: overwrite_card_lines(&project_root.display().to_string(), &["notes.txt".into()]),
            source_hash: card.source_hash.clone(),
        };
        assert_eq!(same.fingerprint(), card.fingerprint());
        let other_file = Card {
            argv: overwrite_card_lines(&project_root.display().to_string(), &["other.txt".into()]),
            ..same.clone()
        };
        assert_ne!(other_file.fingerprint(), card.fingerprint());
        let other_hash = Card {
            source_hash: "changed".into(),
            ..same.clone()
        };
        assert_ne!(other_hash.fingerprint(), card.fingerprint());

        // A click minted for a different card does not approve this one.
        let wrong = ClickConfirm::pointer_clicked("forge test", other_file.fingerprint());
        assert_ne!(wrong.shown(), card.fingerprint());
        let right = ClickConfirm::pointer_clicked("forge test", card.fingerprint());
        assert_eq!(right.shown(), card.fingerprint());
    }
}
