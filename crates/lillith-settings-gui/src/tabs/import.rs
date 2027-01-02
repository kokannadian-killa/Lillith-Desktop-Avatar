//! Pose Builder: import Ko's own videos as poses.
//!
//! Drop a video (`.mp4 .gif .webm .mov`, any size; only its path is used)
//! or pick one with Browse. **Start import** raises a Soul Contract card
//! showing the exact pipeline command (mouse-click Yes only; audited
//! `CONFIRM` / `DENY`). The pipeline (`tools/video-pipeline/user_import.py`,
//! see [`crate::video_import`]) runs as a child process into
//! `<data>/lillith/import-staging/<job>/`, streaming a progress bar; Cancel
//! signals it (SIGTERM / CTRL_BREAK) and removes the staging folder.
//!
//! Each proposed clip gets a card: its preview (PNG, or ▶ Play decodes the
//! MP4 in-app), the QA result, an editable name and Approve / Reject.
//! Approve is a file write, so it has its own Soul Contract card; it copies
//! the clip add-only into `<data>/lillith/user-clips/` and adds it to
//! `user_manifest.toml` ([`lillith_anim::user_clips::install_candidate`]: a
//! taken name gets a `_2` suffix, nothing is ever overwritten). The overlay
//! and the Poses lists merge those with the built-in set.

use super::{SettingsTab, Shared};
use crate::chrome;
use crate::task::Task;
use crate::video_import::{
    self as vi, Candidate, CreateCmd, Event, ImportCmd, Job, JobMsg, Matte, Outcome,
    SelfServeProposal,
};
use egui::RichText;
use lillith_anim::user_clips;
use lillith_core::soul_contract::{PendingAction, SoulContract};
use lillith_theme::egui_contract::{soul_contract_popup, ContractChoice, ContractView, Initiator};
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;
use std::path::{Path, PathBuf};

/// Popup id of the tab's Soul Contract card.
const CARD_ID: &str = "import-soul-contract";
/// Largest preview PNG shown (bytes).
const MAX_PREVIEW_BYTES: u64 = 32 * 1024 * 1024;
/// Largest in-app playback (decoded RGBA bytes).
const MAX_PLAY_BYTES: u64 = 768 * 1024 * 1024;
/// Log lines kept.
const MAX_LOG: usize = 200;

/// Tool paths for a run (found on PATH / bundled, or set by tests).
#[derive(Debug, Clone)]
struct Tools {
    python: PathBuf,
    script: PathBuf,
    /// Bundled `bin/` copies (passed on); otherwise the pipeline looks.
    ffmpeg: Option<PathBuf>,
    ffprobe: Option<PathBuf>,
    /// The install's bundled isnet-anime.onnx (`--model`).
    model: Option<PathBuf>,
}

/// Active workflow inside Pose Builder (additive: Import Video stays default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PoseMode {
    #[default]
    Import,
    Create,
    /// Pose template library (added; see `crate::pose_templates`).
    Templates,
}

/// The decision waiting on the card.
enum Pending {
    Start {
        cmd: ImportCmd,
        action: PendingAction,
    },
    StartCreate {
        cmd: Box<CreateCmd>,
        action: PendingAction,
        /// Lillith prepared this one herself (self-serve proposal).
        by_her: bool,
        /// The proposal file, retired as .shown on Yes or .denied on No.
        proposal: Option<PathBuf>,
    },
    Approve {
        card: usize,
        name: String,
        /// The QA verdict failed: the card says so loudly.
        qa_failed: bool,
        action: PendingAction,
    },
}

impl Pending {
    fn action(&self) -> &PendingAction {
        match self {
            Pending::Start { action, .. }
            | Pending::StartCreate { action, .. }
            | Pending::Approve { action, .. } => action,
        }
    }
    /// The audit-line note.
    fn note(&self) -> String {
        match self {
            Pending::Start { cmd, .. } => format!("pose builder import {}", file_name(&cmd.input)),
            Pending::StartCreate {
                cmd, by_her: true, ..
            } => format!("pose builder lillith self-serve create batch={}", cmd.batch),
            Pending::StartCreate { cmd, .. } => format!("pose builder create batch={}", cmd.batch),
            Pending::Approve { name, .. } => format!("pose builder add clip {name}"),
        }
    }
    fn summary(&self) -> String {
        match self {
            Pending::Start { cmd, .. } => format!(
                "Import {} into Pose Builder (staging: {})",
                file_name(&cmd.input),
                cmd.out.display()
            ),
            Pending::StartCreate {
                cmd,
                by_her: true,
                ..
            } => format!(
                "Lillith made {} new clip recipe(s) herself from her own clips ({}): “{}”. Render them in Pose Builder? Nothing is saved until you approve each clip (add-only staging: {})",
                cmd.batch,
                cmd.sources.join(", "),
                cmd.request,
                cmd.out.display()
            ),
            Pending::StartCreate { cmd, .. } => format!(
                "Create {} local remix clip(s) in Pose Builder (add-only staging: {})",
                cmd.batch,
                cmd.out.display()
            ),
            Pending::Approve {
                name,
                qa_failed: false,
                ..
            } => format!("Add the clip \"{name}\" to your poses (add-only)"),
            Pending::Approve { name, .. } => format!(
                "⚠ QA FAILED: this clip may show white edges or fringing. Add \"{name}\" to your poses anyway (add-only)?"
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum CardState {
    Open,
    Approved(String),
    Rejected,
}

type Frames = Result<Vec<egui::ColorImage>, String>;

struct Card {
    c: Candidate,
    /// The candidate folder (a direct child of the job's staging folder)
    /// and its files' stem.
    folder: Option<PathBuf>,
    stem: String,
    /// The candidate's files, confined to the job's staging folder.
    mp4: Option<PathBuf>,
    png: Option<PathBuf>,
    name: String,
    state: CardState,
    tex: Option<egui::TextureHandle>,
    tex_failed: bool,
    decoding: Option<Task<Frames>>,
    frames: Vec<egui::TextureHandle>,
    play_from: f64,
    note: String,
}

pub struct ImportTab {
    /// The chosen video (only its path).
    input: Option<PathBuf>,
    /// Typed path (when there is no file dialog, or to paste one).
    input_buf: String,
    browsing: Option<Task<Option<PathBuf>>>,
    pending: Option<Pending>,
    job: Option<Job>,
    /// The current job's staging folder (kept while cards are open).
    staging: Option<PathBuf>,
    stage: String,
    pct: f32,
    msg: String,
    error: Option<String>,
    cards: Vec<Card>,
    log: Vec<String>,
    audit: Option<PathBuf>,
    staging_root: Option<PathBuf>,
    clips_dir: Option<PathBuf>,
    /// Test hook: fixed tool paths instead of searching.
    tools_override: Option<Tools>,
    /// Advanced: `--matte`, `--max-candidates`.
    matte: Matte,
    max_candidates: u32,
    /// Pose Builder mode: Import Video (default) or Create / Remix.
    mode: PoseMode,
    /// Discovered loadable clips (built-in + user) for remixing.
    available_clips: Vec<String>,
    /// Selected existing source clips for Create / Remix.
    selected_sources: std::collections::BTreeSet<String>,
    /// Filter box for the existing clips picker.
    clip_filter: String,
    /// Plain-English creation request.
    create_request: String,
    /// Number of varied clips to propose in one batch (1..=6).
    create_batch: u32,
    /// Deterministic seed for reproducibility.
    create_seed: u32,
    /// Local loopback LLM URL (127.0.0.1 only).
    llm_url: String,
    /// Seconds to wait for the local LLM before using the CPU planner.
    llm_timeout_s: f64,
    llm_timeout_env_warning: Option<String>,
    /// Timeout warning kept visible after later progress messages.
    llm_timeout_notice: Option<String>,
    /// Whether to ask the local loopback LLM before deterministic fallback.
    use_llm: bool,
    /// Optional loopback generation backend (off by default).
    enable_gen_backend: bool,
    gen_backend_url: String,
    /// Opt-in: keep audio on uploaded video (default false = stripped).
    keep_audio: bool,
    /// Test hook: fixed planner script path.
    planner_script_override: Option<PathBuf>,
    /// Built-in clips directory override (default: repo assets/generated).
    builtin_clips_dir: Option<PathBuf>,
    /// Pose template library screen (Templates mode).
    templates: crate::pose_templates::TemplatesPanel,
    /// Self-serve: background run of clip_self_serve.py (proposal only).
    self_serve_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// Self-serve proposal currently on the Soul Contract card.
    self_serve_shown: Option<PathBuf>,
    /// Test hook: fixed self-serve script path.
    self_serve_script_override: Option<PathBuf>,
    /// Last time the proposal folder was checked.
    self_serve_checked: Option<std::time::Instant>,
    /// Idle "make something new": when Settings opened (her own start waits a little).
    self_serve_opened: std::time::Instant,
    /// Idle "make something new": she already started one herself this session.
    self_serve_auto_started: bool,
    /// Test hook: allow the idle self-start (off in tests unless set).
    self_serve_auto_in_tests: bool,
}

/// How long after Settings opens Lillith waits before making a clip herself.
const SELF_SERVE_IDLE_DELAY: std::time::Duration = std::time::Duration::from_secs(20);

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

impl ImportTab {
    pub fn new() -> Self {
        let initial_timeout = vi::initial_llm_timeout();
        Self {
            input: None,
            input_buf: String::new(),
            browsing: None,
            pending: None,
            job: None,
            staging: None,
            stage: String::new(),
            pct: 0.0,
            msg: String::new(),
            error: None,
            cards: Vec::new(),
            log: Vec::new(),
            audit: lillith_core::config::audit_log_path(),
            staging_root: vi::staging_root(),
            clips_dir: user_clips::user_clips_dir(),
            tools_override: None,
            matte: Matte::Auto,
            max_candidates: 0,
            mode: PoseMode::Import,
            available_clips: Vec::new(),
            selected_sources: std::collections::BTreeSet::new(),
            clip_filter: String::new(),
            create_request: "smooth ping-pong loop with subtle zoom".into(),
            create_batch: 2,
            create_seed: 42,
            llm_url: vi::DEFAULT_LLM_URL.into(),
            llm_timeout_s: initial_timeout.0,
            llm_timeout_env_warning: initial_timeout.1,
            llm_timeout_notice: None,
            use_llm: true,
            enable_gen_backend: false,
            gen_backend_url: vi::DEFAULT_GEN_BACKEND_URL.into(),
            keep_audio: false,
            planner_script_override: None,
            templates: crate::pose_templates::TemplatesPanel::new(),
            self_serve_rx: None,
            self_serve_shown: None,
            self_serve_script_override: None,
            self_serve_checked: None,
            self_serve_opened: std::time::Instant::now(),
            self_serve_auto_started: false,
            self_serve_auto_in_tests: false,
            builtin_clips_dir: Some(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/generated"),
            ),
        }
    }

    fn refresh_available_clips(&mut self) {
        let mut dirs: Vec<&Path> = Vec::new();
        if let Some(d) = &self.builtin_clips_dir {
            dirs.push(d.as_path());
        }
        if let Some(d) = &self.clips_dir {
            dirs.push(d.as_path());
        }
        self.available_clips = vi::list_available_clips(&dirs);
    }

    fn log_line(&mut self, l: impl Into<String>) {
        self.log.push(l.into());
        let n = self.log.len();
        if n > MAX_LOG {
            self.log.drain(..n - MAX_LOG);
        }
    }

    /// Sets the video to import (from a drop, Browse or the text field).
    fn choose(&mut self, p: PathBuf, shared: &mut Shared) {
        if !vi::accepted(&p) {
            shared.toast(
                format!(
                    "{} isn't a video (use .mp4, .gif, .webm or .mov)",
                    file_name(&p)
                ),
                pal::WARN,
            );
            return;
        }
        if !p.is_file() {
            shared.toast(format!("{} doesn't exist", p.display()), pal::BAD);
            return;
        }
        self.input_buf = p.display().to_string();
        self.input = Some(p);
        self.error = None;
    }

    fn tools(&self) -> Result<Tools, String> {
        if let Some(t) = &self.tools_override {
            return Ok(t.clone());
        }
        let (python, ffmpeg, ffprobe, script) = (
            vi::find_python(),
            vi::find_ffmpeg(),
            vi::find_ffprobe(),
            vi::find_script(),
        );
        if let Some(m) = vi::missing_tools(
            python.as_deref(),
            ffmpeg.as_deref(),
            ffprobe.as_deref(),
            script.as_deref(),
        ) {
            return Err(m);
        }
        Ok(Tools {
            python: python.unwrap_or_default(),
            script: script.unwrap_or_default(),
            ffmpeg: vi::bundled_tool("ffmpeg"),
            ffprobe: vi::bundled_tool("ffprobe"),
            model: vi::find_matte_model(),
        })
    }

    /// **Start import**: builds the command and raises its card.
    fn propose_start(&mut self) {
        if self.job.is_some() {
            return;
        }
        let Some(input) = self.input.clone() else {
            self.error = Some("Drop a video here or pick one with Browse first.".into());
            return;
        };
        let tools = match self.tools() {
            Ok(t) => t,
            Err(m) => {
                self.error = Some(m);
                return;
            }
        };
        let Some(root) = self.staging_root.clone() else {
            self.error = Some("No data folder (set $HOME / %LOCALAPPDATA%).".into());
            return;
        };
        let cmd = ImportCmd {
            python: tools.python,
            script: tools.script,
            input,
            out: root.join(vi::new_job_id()),
            max_ram_mb: vi::DEFAULT_MAX_RAM_MB,
            ffmpeg: tools.ffmpeg,
            ffprobe: tools.ffprobe,
            matte: self.matte,
            max_candidates: self.max_candidates,
            model: tools.model,
        };
        let action = PendingAction::RunCommand {
            command: cmd.display(),
            cwd: None,
            timeout_s: 0,
        };
        self.error = None;
        self.pending = Some(Pending::Start { cmd, action });
    }

    /// **Approve** on a card: raises its write card.
    fn propose_approve(&mut self, i: usize) {
        let Some(dir) = self.clips_dir.clone() else {
            self.error = Some("No data folder for user clips.".into());
            return;
        };
        let Some(card) = self.cards.get(i).filter(|c| c.state == CardState::Open) else {
            return;
        };
        let Some(folder) = &card.folder else {
            self.error = Some("This clip's files are missing from staging.".into());
            return;
        };
        let base = user_clips::sanitize_name(&card.name);
        let qa_failed = !card.c.qa.pass;
        let warn = if qa_failed {
            format!(
                "⚠ QA FAILED: white edge {} · fringe {}\n\n",
                or_dash(&card.c.qa.white_edge),
                or_dash(&card.c.qa.fringe)
            )
        } else {
            String::new()
        };
        let body = format!(
            "{warn}Copies the clip folder (add-only; a taken name gets a _2, _3… suffix, nothing is overwritten)\n  {}\ninto {} (files renamed to {base}.*, preview and qa/ left out)\nand adds [clips.{base}] ({} frames @ {} fps, tag \"user\") to {}",
            folder.display(),
            dir.join(&base).display(),
            card.c.frames,
            card.c.fps,
            dir.join(user_clips::USER_MANIFEST).display(),
        );
        let action = PendingAction::WriteFile {
            path: dir.join(user_clips::USER_MANIFEST),
            body,
        };
        self.pending = Some(Pending::Approve {
            card: i,
            name: base,
            qa_failed,
            action,
        });
    }

    fn with_view<R>(&self, f: impl FnOnce(&ContractView<'_>) -> R) -> Option<R> {
        let p = self.pending.as_ref()?;
        let prompt = p.action().prompt();
        let summary = p.summary();
        let view = ContractView {
            title: prompt.title,
            summary: &summary,
            target: prompt.target.as_deref(),
            detail: prompt.detail.as_deref(),
            busy: false,
            // Ko's own button presses, except a clip Lillith proposed herself.
            initiator: if matches!(
                self.pending,
                Some(Pending::StartCreate { by_her: true, .. })
            ) {
                Initiator::Her
            } else {
                Initiator::You
            },
            scroll_detail: prompt.scrolls(),
        };
        Some(f(&view))
    }

    /// Card **Yes** (mouse only): audit `CONFIRM`, then do it.
    fn confirm(&mut self, ctx: &egui::Context) {
        let Some(p) = self.pending.take() else {
            return;
        };
        SoulContract::new(self.audit.clone()).record_note("CONFIRM", p.action(), &p.note());
        match p {
            Pending::Start { cmd, .. } => self.start(cmd, ctx),
            Pending::StartCreate {
                mut cmd, proposal, ..
            } => {
                if let Some(p) = proposal {
                    // The render reads the proposal, so point it at the retired name.
                    if let Ok(to) = vi::retire_self_serve_proposal(&p, "shown") {
                        if cmd.recipes_file.as_deref() == Some(p.as_path()) {
                            cmd.recipes_file = Some(to);
                        }
                    }
                }
                self.self_serve_shown = None;
                self.start_create(*cmd, ctx)
            }
            Pending::Approve { card, .. } => self.approve(card),
        }
    }

    /// Card **No** / Esc: audit `DENY`, nothing happens.
    fn deny(&mut self) {
        let Some(p) = self.pending.take() else {
            return;
        };
        SoulContract::new(self.audit.clone()).record_note("DENY", p.action(), &p.note());
        if let Pending::StartCreate {
            proposal: Some(path),
            ..
        } = &p
        {
            let _ = vi::retire_self_serve_proposal(path, "denied");
            self.self_serve_shown = None;
        }
        self.log_line(format!("✕ denied: {}", p.summary()));
    }

    /// **Create clip batch**: validates loopback URLs and raises its Soul Contract card.
    fn propose_create(&mut self) {
        if self.job.is_some() {
            return;
        }
        if self.selected_sources.is_empty() && self.input.is_none() {
            self.error =
                Some("Pick at least one existing clip or choose a video to remix first.".into());
            return;
        }
        if self.use_llm && !vi::is_loopback_url(&self.llm_url) {
            self.error = Some(
                "Local LLM URL must be loopback only (http://127.0.0.1:..., localhost, or [::1])."
                    .into(),
            );
            return;
        }
        if self.enable_gen_backend && !vi::is_loopback_url(&self.gen_backend_url) {
            self.error = Some(
                "Optional generation backend URL must be loopback only (127.0.0.1 / localhost)."
                    .into(),
            );
            return;
        }
        let tools = match self.tools() {
            Ok(t) => t,
            Err(m) => {
                self.error = Some(m);
                return;
            }
        };
        let planner_script = self
            .planner_script_override
            .clone()
            .or_else(vi::find_planner_script);
        let Some(script) = planner_script else {
            self.error = Some(
                "The clip creator planner (tools/video-pipeline/clip_planner.py) wasn't found."
                    .into(),
            );
            return;
        };
        let Some(root) = self.staging_root.clone() else {
            self.error = Some("No data folder (set $HOME / %LOCALAPPDATA%).".into());
            return;
        };
        let req = self.create_request.trim();
        let request = if req.is_empty() {
            "smooth varied remix loop".to_string()
        } else {
            req.to_string()
        };
        let cmd = CreateCmd {
            python: tools.python,
            script,
            out: root.join(vi::new_job_id()),
            clips_dir: self.builtin_clips_dir.clone(),
            user_clips_dir: self.clips_dir.clone(),
            sources: self.selected_sources.iter().cloned().collect(),
            upload: self.input.clone(),
            request,
            batch: self.create_batch.clamp(1, 6),
            seed: self.create_seed,
            llm_url: self.llm_url.trim().to_string(),
            llm_timeout_s: self.llm_timeout_s,
            use_llm: self.use_llm,
            enable_gen_backend: self.enable_gen_backend,
            gen_backend_url: self.gen_backend_url.trim().to_string(),
            keep_audio: self.keep_audio,
            max_ram_mb: vi::DEFAULT_MAX_RAM_MB,
            matte: self.matte,
            model: tools.model,
            ffmpeg: tools.ffmpeg,
            ffprobe: tools.ffprobe,
            recipes_file: None,
        };
        let action = PendingAction::RunCommand {
            command: cmd.display(),
            cwd: None,
            timeout_s: 0,
        };
        self.error = None;
        self.pending = Some(Pending::StartCreate {
            cmd: Box::new(cmd),
            action,
            by_her: false,
            proposal: None,
        });
    }

    /// **Let Lillith make one herself**: runs clip_self_serve.py in the
    /// background. It only writes a proposal (picked own clips + planned
    /// recipes); nothing is rendered. The proposal then comes up on the
    /// Soul Contract card through poll_self_serve.
    fn start_self_serve(&mut self) {
        if self.job.is_some() || self.self_serve_rx.is_some() || self.pending.is_some() {
            return;
        }
        let tools = match self.tools() {
            Ok(t) => t,
            Err(m) => {
                self.error = Some(m);
                return;
            }
        };
        let script = self
            .self_serve_script_override
            .clone()
            .or_else(vi::find_self_serve_script);
        let Some(script) = script else {
            self.error = Some(
                "Lillith's self-serve clip creator (tools/video-pipeline/clip_self_serve.py) wasn't found."
                    .into(),
            );
            return;
        };
        let Some(root) = self.staging_root.clone() else {
            self.error = Some("No data folder (set $HOME / %LOCALAPPDATA%).".into());
            return;
        };
        if self.use_llm && !vi::is_loopback_url(&self.llm_url) {
            self.error = Some(
                "Local LLM URL must be loopback only (http://127.0.0.1:..., localhost, or [::1])."
                    .into(),
            );
            return;
        }
        let mut argv: Vec<String> = vec![
            tools.python.display().to_string(),
            script.display().to_string(),
            "--out".into(),
            root.display().to_string(),
            "--batch".into(),
            self.create_batch.clamp(1, 6).to_string(),
        ];
        if let Some(d) = &self.builtin_clips_dir {
            argv.extend(["--clips-dir".into(), d.display().to_string()]);
        }
        if let Some(d) = &self.clips_dir {
            argv.extend(["--user-clips-dir".into(), d.display().to_string()]);
        }
        if self.use_llm {
            argv.extend(["--llm-url".into(), self.llm_url.trim().to_string()]);
            argv.extend(["--llm-timeout".into(), self.llm_timeout_s.to_string()]);
        } else {
            argv.push("--no-llm".into());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let out = lillith_core::proc::command(&argv[0])
                .args(&argv[1..])
                .env("PYTHONUNBUFFERED", "1")
                .stdin(std::process::Stdio::null())
                .output();
            let res = match out {
                Ok(o) => {
                    let stdout = String::from_utf8_lossy(&o.stdout);
                    let last = stdout
                        .lines()
                        .rev()
                        .find_map(|l| serde_json::from_str::<serde_json::Value>(l).ok());
                    match last {
                        Some(v) if v.get("event").and_then(|e| e.as_str()) == Some("prepared") => {
                            Ok(v.get("proposal")
                                .and_then(|p| p.as_str())
                                .unwrap_or("")
                                .to_string())
                        }
                        Some(v) => Err(v
                            .get("msg")
                            .and_then(|m| m.as_str())
                            .unwrap_or("Lillith couldn't prepare a clip")
                            .to_string()),
                        None => Err(format!(
                            "Lillith's self-serve clip creator failed: {}",
                            String::from_utf8_lossy(&o.stderr)
                                .chars()
                                .rev()
                                .take(300)
                                .collect::<String>()
                                .chars()
                                .rev()
                                .collect::<String>()
                        )),
                    }
                }
                Err(e) => Err(format!(
                    "Couldn't start Lillith's self-serve clip creator: {e}"
                )),
            };
            let _ = tx.send(res);
        });
        self.self_serve_rx = Some(rx);
        self.error = None;
        self.log_line("\u{25b6} Lillith is making a clip herself (proposal only)");
    }

    /// Picks up self-serve proposals (from the button above, or written by
    /// clip_self_serve.py run any other way) and puts the oldest one on the
    /// existing Soul Contract card. Nothing renders before the click.
    fn poll_self_serve(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.self_serve_rx {
            match rx.try_recv() {
                Ok(Ok(path)) => {
                    self.self_serve_rx = None;
                    self.log_line(format!("\u{2713} Lillith prepared a clip proposal: {path}"));
                    self.self_serve_checked = None;
                }
                Ok(Err(e)) => {
                    self.self_serve_rx = None;
                    self.error = Some(e);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.self_serve_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(500));
                }
            }
        }
        if self.pending.is_some() || self.job.is_some() {
            return;
        }
        if self
            .self_serve_checked
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2))
        {
            return;
        }
        self.self_serve_checked = Some(std::time::Instant::now());
        let Some(root) = self.staging_root.clone() else {
            return;
        };
        for path in vi::list_self_serve_proposals(&root) {
            match vi::read_self_serve_proposal(&path) {
                Ok(p) => {
                    if self.propose_self_serve(p) {
                        ctx.request_repaint();
                    }
                    return;
                }
                Err(e) => {
                    self.log_line(format!(
                        "\u{2715} ignored self-serve proposal {}: {e}",
                        path.display()
                    ));
                    let _ = vi::retire_self_serve_proposal(&path, "invalid");
                }
            }
        }
        self.maybe_start_self_serve_idle();
    }

    /// Idle "make something new": once per Settings session, when nothing is
    /// waiting for Ko and no proposal is waiting or was already offered this
    /// session, Lillith starts clip_self_serve.py herself. It only writes a
    /// proposal from her own clips; the proposal then comes up on the existing
    /// Soul Contract card, and nothing renders or is saved without Ko's clicks.
    fn maybe_start_self_serve_idle(&mut self) {
        if cfg!(test) && !self.self_serve_auto_in_tests {
            return;
        }
        if self.self_serve_auto_started
            || self.self_serve_rx.is_some()
            || self.pending.is_some()
            || self.job.is_some()
            || self.self_serve_shown.is_some()
        {
            return;
        }
        if self.self_serve_opened.elapsed() < SELF_SERVE_IDLE_DELAY {
            return;
        }
        let Some(root) = self.staging_root.clone() else {
            return;
        };
        let dir = root.join(vi::SELF_SERVE_DIR);
        let any_proposal = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten().any(|e| {
                    e.file_name()
                        .to_str()
                        .is_some_and(|n| n.starts_with("proposal-") && n.ends_with(".json"))
                })
            })
            .unwrap_or(false);
        if any_proposal {
            return;
        }
        let script_found = self
            .self_serve_script_override
            .clone()
            .or_else(vi::find_self_serve_script)
            .is_some();
        if !script_found || self.tools().is_err() {
            return;
        }
        self.self_serve_auto_started = true;
        self.log_line("✦ Lillith is making something new from her own clips (proposal only)");
        self.start_self_serve();
    }

    /// Raises the existing create card for a proposal Lillith made herself.
    fn propose_self_serve(&mut self, p: SelfServeProposal) -> bool {
        let tools = match self.tools() {
            Ok(t) => t,
            Err(m) => {
                self.error = Some(m);
                return false;
            }
        };
        let Some(script) = self
            .planner_script_override
            .clone()
            .or_else(vi::find_planner_script)
        else {
            self.error = Some(
                "The clip creator planner (tools/video-pipeline/clip_planner.py) wasn't found."
                    .into(),
            );
            return false;
        };
        let Some(root) = self.staging_root.clone() else {
            self.error = Some("No data folder (set $HOME / %LOCALAPPDATA%).".into());
            return false;
        };
        if self.use_llm && !vi::is_loopback_url(&self.llm_url) {
            self.error = Some(
                "Local LLM URL must be loopback only (http://127.0.0.1:..., localhost, or [::1])."
                    .into(),
            );
            return false;
        }
        let cmd = CreateCmd {
            python: tools.python,
            script,
            out: root.join(vi::new_job_id()),
            clips_dir: self.builtin_clips_dir.clone(),
            user_clips_dir: self.clips_dir.clone(),
            sources: p.sources.clone(),
            upload: None,
            request: p.request.clone(),
            batch: p.batch.clamp(1, 6),
            seed: p.seed,
            llm_url: self.llm_url.trim().to_string(),
            llm_timeout_s: self.llm_timeout_s,
            use_llm: self.use_llm,
            enable_gen_backend: false,
            gen_backend_url: self.gen_backend_url.trim().to_string(),
            keep_audio: false,
            max_ram_mb: vi::DEFAULT_MAX_RAM_MB,
            matte: self.matte,
            model: tools.model,
            ffmpeg: tools.ffmpeg,
            ffprobe: tools.ffprobe,
            recipes_file: Some(p.path.clone()),
        };
        let action = PendingAction::RunCommand {
            command: cmd.display(),
            cwd: None,
            timeout_s: 0,
        };
        self.mode = PoseMode::Create;
        self.self_serve_shown = Some(p.path.clone());
        self.log_line(format!(
            "\u{2726} Lillith proposes {} clip(s) from {}: {}",
            p.batch,
            p.sources.join(", "),
            p.recipe_names.join(", ")
        ));
        self.pending = Some(Pending::StartCreate {
            cmd: Box::new(cmd),
            action,
            by_her: true,
            proposal: Some(p.path),
        });
        true
    }

    fn start_create(&mut self, cmd: CreateCmd, ctx: &egui::Context) {
        self.clear_cards();
        let root = cmd.out.parent().map(Path::to_path_buf).unwrap_or_default();
        let job = cmd
            .out
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let staging = match vi::create_staging(&root, &job) {
            Ok(d) => d,
            Err(e) => {
                self.error = Some(format!("Couldn't create {}: {e}", cmd.out.display()));
                return;
            }
        };
        let repaint = ctx.clone();
        match Job::spawn(cmd.command(), staging.clone(), move || {
            repaint.request_repaint()
        }) {
            Ok(j) => {
                self.llm_timeout_notice = None;
                self.log_line(format!("▶ clip creator started (batch {})", cmd.batch));
                self.job = Some(j);
                self.staging = Some(staging);
                self.stage = "planning".into();
                self.pct = 0.0;
                self.msg.clear();
                self.error = None;
            }
            Err(e) => {
                let _ = vi::remove_staging(&root, &staging);
                self.error = Some(format!(
                    "Couldn't start clip creator ({}): {e}",
                    cmd.python.display()
                ));
            }
        }
    }

    fn create_ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        let idle = self.job.is_none();
        chrome::section(
            ui,
            "CREATE / REMIX CLIPS",
            Some("100% local · Soul Contract gated"),
            |ui| {
                ui.label(
                RichText::new(
                    "Build brand-new looping poses on your CPU from existing clips and/or a newly                      uploaded video. Optional local LLM planning connects only to 127.0.0.1 and                      falls back to deterministic CPU planning when offline. Every run and every                      added clip requires your mouse click.",
                )
                .color(c32(pal::TEXT_DIM)),
            );
                ui.add_space(6.0);

                // Existing clips picker
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Existing clips").strong());
                    if idle && chrome::stone_button(ui, "Refresh").clicked() {
                        self.refresh_available_clips();
                    }
                    ui.add_enabled(
                        idle,
                        egui::TextEdit::singleline(&mut self.clip_filter)
                            .hint_text("filter clips…")
                            .desired_width(160.0),
                    );
                    chrome::hint(ui, &format!("{} selected", self.selected_sources.len()));
                });
                if self.available_clips.is_empty() {
                    chrome::hint(
                        ui,
                        "Click Refresh to list installed clips, or upload a video below.",
                    );
                } else {
                    let flt = self.clip_filter.trim().to_ascii_lowercase();
                    egui::ScrollArea::vertical()
                        .id_salt("create-clip-list")
                        .max_height(110.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for name in &self.available_clips {
                                    if !flt.is_empty() && !name.to_ascii_lowercase().contains(&flt)
                                    {
                                        continue;
                                    }
                                    let mut picked = self.selected_sources.contains(name);
                                    if ui
                                        .add_enabled(idle, egui::SelectableLabel::new(picked, name))
                                        .clicked()
                                    {
                                        picked = !picked;
                                        if picked {
                                            self.selected_sources.insert(name.clone());
                                        } else {
                                            self.selected_sources.remove(name);
                                        }
                                    }
                                }
                            });
                        });
                }

                ui.add_space(6.0);
                // Optional uploaded video
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Optional upload").strong());
                    let r = ui.add_enabled(
                        idle,
                        egui::TextEdit::singleline(&mut self.input_buf)
                            .hint_text("path to a video (metadata stripped before processing)")
                            .desired_width(280.0),
                    );
                    if r.lost_focus() && !self.input_buf.trim().is_empty() {
                        let p = PathBuf::from(self.input_buf.trim());
                        if self.input.as_deref() != Some(p.as_path()) {
                            self.choose(p, shared);
                        }
                    }
                    if cfg!(feature = "file-dialog")
                        && idle
                        && self.browsing.is_none()
                        && chrome::stone_button(ui, "Browse…").clicked()
                    {
                        self.browsing = browse_video(&ctx);
                    }
                    if idle && self.input.is_some() && chrome::stone_button(ui, "Clear").clicked() {
                        self.input = None;
                        self.input_buf.clear();
                    }
                });

                ui.add_space(6.0);
                chrome::row(ui, "Request", |ui| {
                    ui.add_enabled(
                        idle,
                        egui::TextEdit::singleline(&mut self.create_request)
                            .hint_text("e.g. slow ping-pong loop with zoom and neon rim")
                            .desired_width(360.0),
                    );
                });
                chrome::row(ui, "Batch & seed", |ui| {
                    ui.add_enabled(
                        idle,
                        egui::DragValue::new(&mut self.create_batch).range(1..=6),
                    );
                    chrome::hint(ui, "clips (1–6)   seed:");
                    ui.add_enabled(
                        idle,
                        egui::DragValue::new(&mut self.create_seed).range(0..=999_999),
                    );
                });
                chrome::row(ui, "Local LLM", |ui| {
                    ui.add_enabled(
                        idle,
                        egui::Checkbox::new(&mut self.use_llm, "Use loopback LLM"),
                    );
                    ui.add_enabled(
                        idle && self.use_llm,
                        egui::TextEdit::singleline(&mut self.llm_url).desired_width(200.0),
                    );
                });

                chrome::row(ui, "Local LLM timeout", |ui| {
                    let changed = ui
                        .add_enabled(
                            idle && self.use_llm,
                            egui::DragValue::new(&mut self.llm_timeout_s)
                                .range(0.001..=vi::MAX_LLM_TIMEOUT_S)
                                .speed(1.0)
                                .suffix(" s"),
                        )
                        .changed();
                    if changed {
                        self.llm_timeout_env_warning = None;
                    }
                    chrome::hint(ui, "before switching to the CPU planner");
                });
                if self.use_llm {
                    if let Some(w) = &self.llm_timeout_env_warning {
                        ui.label(RichText::new(w).color(c32(pal::WARN)));
                    }
                }

                egui::CollapsingHeader::new("Optional loopback generator & privacy")
                .id_salt("create-advanced")
                .show(ui, |ui| {
                    ui.add_enabled_ui(idle, |ui| {
                        ui.checkbox(
                            &mut self.keep_audio,
                            "Keep audio when sanitizing uploaded video (default: dropped; metadata always stripped)",
                        );
                        ui.checkbox(
                            &mut self.enable_gen_backend,
                            "Probe optional local generator on loopback (off by default)",
                        );
                        if self.enable_gen_backend {
                            chrome::row(ui, "Generator URL", |ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.gen_backend_url)
                                        .desired_width(220.0),
                                );
                            });
                            chrome::hint(
                                ui,
                                "Connects strictly to 127.0.0.1. If absent, CPU remixing runs instead (remixing is not generative video).",
                            );
                        }
                    });
                });

                ui.add_space(6.0);
                let can_create =
                    idle && (!self.selected_sources.is_empty() || self.input.is_some());
                if chrome::blade_button(ui, "✦ Create clip batch", can_create).clicked() {
                    self.propose_create();
                }
                ui.add_space(4.0);
                let can_self = idle && self.self_serve_rx.is_none() && self.pending.is_none();
                if chrome::blade_button(ui, "✦ Let Lillith make one herself", can_self).clicked()
                {
                    self.start_self_serve();
                }
                chrome::hint(
                    ui,
                    "Lillith picks from her own clips and poses, writes the recipes with her local planner, and brings the result here as a Soul Contract card. Nothing renders until you click Yes, and each clip still needs its own Approve click to be saved.",
                );
                if self.self_serve_rx.is_some() {
                    chrome::hint(ui, "Lillith is picking her clips and planning...");
                }

                if self.job.is_some() || !self.stage.is_empty() {
                    ui.add_space(6.0);
                    self.progress(ui);
                }
                if let Some(e) = &self.error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(e).color(c32(pal::BAD)));
                }
            },
        );
    }

    fn start(&mut self, cmd: ImportCmd, ctx: &egui::Context) {
        self.clear_cards();
        let root = cmd.out.parent().map(Path::to_path_buf).unwrap_or_default();
        let job = cmd
            .out
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let staging = match vi::create_staging(&root, &job) {
            Ok(d) => d,
            Err(e) => {
                self.error = Some(format!("Couldn't create {}: {e}", cmd.out.display()));
                return;
            }
        };
        let repaint = ctx.clone();
        match Job::spawn(cmd.command(), staging.clone(), move || {
            repaint.request_repaint()
        }) {
            Ok(j) => {
                self.llm_timeout_notice = None;
                self.log_line(format!("▶ import started: {}", file_name(&cmd.input)));
                self.job = Some(j);
                self.staging = Some(staging);
                self.stage = "starting".into();
                self.pct = 0.0;
                self.msg.clear();
                self.error = None;
            }
            Err(e) => {
                let _ = vi::remove_staging(&root, &staging);
                self.error = Some(format!(
                    "Couldn't start the import ({}): {e}",
                    cmd.python.display()
                ));
            }
        }
    }

    fn cancel(&mut self) {
        if let Some(j) = &mut self.job {
            j.cancel();
            self.stage = "cancelling".into();
            self.log_line("■ cancel sent");
        }
    }

    fn on_event(&mut self, e: Event) {
        match e {
            Event::Progress { stage, pct, msg } => {
                // pct covers the whole job and only rises; the stage can
                // jump back (qa → matte) and is shown as text only.
                self.stage = stage;
                self.pct = self.pct.max(pct);
                if self.stage == "plan" && msg.starts_with(vi::LLM_TIMEOUT_PREFIX) {
                    self.log_line(format!("⚠ {msg}"));
                    self.llm_timeout_notice = Some(msg.clone());
                }
                self.msg = msg;
            }
            Event::Candidate(c) => {
                let staging = self.staging.clone().unwrap_or_default();
                let mp4 = vi::resolve_in_staging(&staging, &c.mp4);
                let png = vi::resolve_in_staging(&staging, &c.preview_png);
                // The candidate folder: the mp4's folder, a direct child of
                // the staging folder.
                let real_staging = staging.canonicalize().ok();
                let folder = mp4
                    .as_ref()
                    .and_then(|m| m.parent())
                    .filter(|f| real_staging.is_some() && f.parent() == real_staging.as_deref())
                    .map(Path::to_path_buf);
                let stem = mp4
                    .as_ref()
                    .and_then(|m| m.file_stem())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if mp4.is_none() || png.is_none() || folder.is_none() {
                    self.log_line(format!(
                        "⚠ candidate {} points outside staging or at a missing file; ignored",
                        c.id
                    ));
                    return;
                }
                let name = if c.suggested_name.trim().is_empty() {
                    c.id.clone()
                } else {
                    c.suggested_name.clone()
                };
                self.cards.push(Card {
                    c,
                    folder,
                    stem,
                    mp4,
                    png,
                    name,
                    state: CardState::Open,
                    tex: None,
                    tex_failed: false,
                    decoding: None,
                    frames: Vec::new(),
                    play_from: 0.0,
                    note: String::new(),
                });
            }
            Event::Done {
                candidates,
                peak_rss_mb,
            } => {
                let peak = peak_rss_mb
                    .map(|m| format!(", peak memory {m} MB"))
                    .unwrap_or_default();
                self.log_line(format!("✓ pipeline done: {candidates} candidate(s){peak}"));
            }
            Event::Error { msg } => {
                self.log_line(format!("✕ {msg}"));
                self.error = Some(msg);
            }
            Event::Unknown(l) | Event::Malformed(l) => self.log_line(l),
        }
    }

    fn on_exit(&mut self, o: Outcome) {
        self.job = None;
        match o {
            Outcome::Ok => {
                self.stage = "done".into();
                self.pct = 100.0;
                if self.cards.is_empty() {
                    if self.error.is_none() {
                        self.error = Some("The import finished but found no usable clip.".into());
                    }
                    self.drop_staging();
                }
            }
            Outcome::Cancelled => {
                self.log_line("■ import cancelled; staging removed");
                self.stage = "cancelled".into();
                self.clear_cards();
            }
            Outcome::Failed(m) => {
                self.log_line(format!("✕ {m}"));
                if self.error.is_none() {
                    self.error = Some(m);
                }
                self.stage = "failed".into();
                // Clips announced before the error stay valid and approvable.
                if self.cards.is_empty() {
                    self.drop_staging();
                }
            }
        }
    }

    fn drop_staging(&mut self) {
        if let (Some(root), Some(dir)) = (self.staging_root.clone(), self.staging.take()) {
            if let Err(e) = vi::remove_staging(&root, &dir) {
                self.log_line(format!("⚠ couldn't remove {}: {e}", dir.display()));
            }
        }
    }

    fn clear_cards(&mut self) {
        self.cards.clear();
        self.drop_staging();
    }

    /// Removes the staging folder once every card is decided.
    fn maybe_finish(&mut self) {
        if self.job.is_none()
            && !self.cards.is_empty()
            && self.cards.iter().all(|c| c.state != CardState::Open)
        {
            self.drop_staging();
        }
    }

    fn approve(&mut self, i: usize) {
        let (Some(dir), Some(card)) = (self.clips_dir.clone(), self.cards.get(i)) else {
            return;
        };
        let Some(folder) = card.folder.clone() else {
            return;
        };
        let builtin = builtin_names();
        let r = user_clips::install_candidate(
            &dir,
            &user_clips::Candidate {
                folder: &folder,
                stem: &card.stem,
                name: &card.name,
            },
            &|n: &str| builtin.contains(n),
        );
        match r {
            Ok(name) => {
                self.log_line(format!("✓ added \"{name}\" to {}", dir.display()));
                self.templates.note_card_choice(&folder, true);
                self.cards[i].state = CardState::Approved(name);
                self.remove_candidate(i);
                self.maybe_finish();
            }
            Err(e) => {
                self.cards[i].note = format!("✕ {e}");
                self.log_line(format!("✕ couldn't add the clip: {e}"));
            }
        }
    }
    /// Deletes a decided candidate's staged folder (only a direct child of
    /// this job's staging folder).
    fn remove_candidate(&mut self, i: usize) {
        let staging = self.staging.as_ref().and_then(|s| s.canonicalize().ok());
        let Some(card) = self.cards.get_mut(i) else {
            return;
        };
        card.mp4 = None;
        card.png = None;
        card.frames.clear();
        card.tex = None;
        if let Some(f) = card.folder.take() {
            if staging.is_some() && f.parent() == staging.as_deref() {
                let _ = std::fs::remove_dir_all(&f);
            }
        }
    }

    fn reject(&mut self, i: usize) {
        if !self
            .cards
            .get(i)
            .is_some_and(|c| c.state == CardState::Open)
        {
            return;
        }
        self.cards[i].state = CardState::Rejected;
        if let Some(f) = self.cards[i].folder.clone() {
            self.templates.note_card_choice(&f, false);
        }
        self.remove_candidate(i);
        self.maybe_finish();
    }

    fn play(&mut self, i: usize, ctx: &egui::Context) {
        let Some(card) = self.cards.get_mut(i) else {
            return;
        };
        let (Some(mp4), Some(png)) = (card.mp4.clone(), card.png.clone()) else {
            return;
        };
        let Some(ffmpeg) = vi::find_ffmpeg() else {
            card.note = "✕ ffmpeg wasn't found, so the clip can't play here".into();
            return;
        };
        let Ok((w, h)) = image::image_dimensions(&png) else {
            card.note = "✕ unreadable preview".into();
            return;
        };
        let bytes = w as u64 * h as u64 * 4 * card.c.frames as u64;
        if bytes > MAX_PLAY_BYTES {
            card.note = format!(
                "too large to play here ({} MB); the preview image shows it",
                bytes / (1024 * 1024)
            );
            return;
        }
        card.note.clear();
        card.decoding = Some(Task::spawn(ctx, "import-play", move || {
            lillith_anim::video::decode_all(&ffmpeg, &mp4, w, h)
                .map_err(|e| e.to_string())
                .map(|frames| {
                    frames
                        .iter()
                        .map(|f| {
                            let img = lillith_anim::render::rgba_from_pixmap(f);
                            egui::ColorImage::from_rgba_unmultiplied(
                                [img.width() as usize, img.height() as usize],
                                img.as_raw(),
                            )
                        })
                        .collect()
                })
        }));
    }

    fn drain_job(&mut self) {
        let msgs = match &mut self.job {
            Some(j) => j.poll(),
            None => return,
        };
        for m in msgs {
            match m {
                JobMsg::Event(e) => self.on_event(e),
                JobMsg::Exited(o) => self.on_exit(o),
            }
        }
    }

    fn drop_zone(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let (hovering, dropped) = ui.ctx().input(|i| {
            (
                !i.raw.hovered_files.is_empty(),
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect::<Vec<_>>(),
            )
        });
        let idle = self.job.is_none();
        if idle {
            if let Some(p) = dropped.into_iter().next() {
                self.choose(p, shared);
            }
        }
        let stroke = if hovering && idle {
            pal::BLOOD_NEON
        } else {
            pal::IRON_EDGE
        };
        egui::Frame::new()
            .fill(c32(if hovering {
                pal::TERMINAL_FILL
            } else {
                pal::OBSIDIAN
            }))
            .stroke(egui::Stroke::new(
                if hovering { 2.0 } else { 1.0 },
                c32(stroke),
            ))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    let head = if hovering && idle {
                        "Drop it here".to_string()
                    } else if let Some(p) = &self.input {
                        format!("🎞 {}", file_name(p))
                    } else {
                        "Drag a video here  (.mp4 .gif .webm .mov, any size)".to_string()
                    };
                    ui.label(RichText::new(head).size(16.0).color(c32(pal::TEXT)));
                    if let Some(p) = &self.input {
                        let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                        chrome::hint(
                            ui,
                            &format!("{} · {:.1} MB", p.display(), size as f64 / 1_048_576.0),
                        );
                    }
                });
            });
    }

    fn progress(&mut self, ui: &mut egui::Ui) {
        let cancelling = self.job.as_ref().is_some_and(Job::cancelling);
        ui.add(
            egui::ProgressBar::new(self.pct / 100.0)
                .text(format!("{} · {:.0}%", self.stage, self.pct))
                .animate(self.job.is_some()),
        );
        if let Some(w) = &self.llm_timeout_notice {
            ui.label(RichText::new(w).color(c32(pal::WARN)));
        }
        if !self.msg.is_empty() && self.llm_timeout_notice.as_ref() != Some(&self.msg) {
            chrome::hint(ui, &self.msg);
        }
        if self.job.is_some()
            && chrome::blade_button(
                ui,
                if cancelling {
                    "Cancelling…"
                } else {
                    "■ Cancel"
                },
                !cancelling,
            )
            .clicked()
        {
            self.cancel();
        }
    }

    fn card_ui(&mut self, i: usize, ui: &mut egui::Ui) {
        let time = ui.input(|i| i.time);
        let ctx = ui.ctx().clone();
        let mut act: Option<&str> = None;
        let card = &mut self.cards[i];
        if let Some(t) = &mut card.decoding {
            if let Some(r) = t.poll() {
                card.decoding = None;
                match r {
                    Ok(imgs) => {
                        card.frames = imgs
                            .into_iter()
                            .enumerate()
                            .map(|(n, img)| {
                                ctx.load_texture(
                                    format!("import-{}-{n}", card.c.id),
                                    img,
                                    Default::default(),
                                )
                            })
                            .collect();
                        card.play_from = time;
                    }
                    Err(e) => card.note = format!("✕ {e}"),
                }
            }
        }
        if card.tex.is_none() && !card.tex_failed && card.state == CardState::Open {
            card.tex = card
                .png
                .as_ref()
                .and_then(|p| load_preview(&ctx, p, &card.c.id));
            card.tex_failed = card.tex.is_none();
        }
        egui::Frame::new()
            .fill(c32(pal::IRON))
            .stroke(egui::Stroke::new(1.0, c32(pal::IRON_HI)))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let tex = if card.frames.is_empty() {
                        card.tex.as_ref()
                    } else {
                        let n = ((time - card.play_from) * card.c.fps as f64) as usize
                            % card.frames.len();
                        ctx.request_repaint();
                        card.frames.get(n)
                    };
                    match tex {
                        Some(t) => {
                            let s = t.size_vec2();
                            let k = (160.0 / s.y.max(1.0)).min(200.0 / s.x.max(1.0));
                            ui.image((t.id(), s * k));
                        }
                        None => {
                            ui.label(RichText::new("no preview").color(c32(pal::TEXT_MUTE)));
                        }
                    }
                    ui.vertical(|ui| {
                        let (qa_text, qa_col) = if card.c.qa.pass {
                            ("QA pass", pal::OK)
                        } else {
                            ("QA FAIL", pal::BAD)
                        };
                        ui.horizontal(|ui| {
                            chrome::chip(ui, qa_text, qa_col, true);
                            chrome::hint(
                                ui,
                                &format!(
                                    "{} frames @ {} fps · white edge {} · fringe {}",
                                    card.c.frames,
                                    card.c.fps,
                                    or_dash(&card.c.qa.white_edge),
                                    or_dash(&card.c.qa.fringe)
                                ),
                            );
                        });
                        match &card.state {
                            CardState::Open => {
                                ui.horizontal(|ui| {
                                    ui.label("Name");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut card.name)
                                            .desired_width(200.0),
                                    );
                                });
                                chrome::hint(
                                    ui,
                                    &format!(
                                        "saved as \"{}\" (a _2 suffix if taken)",
                                        user_clips::sanitize_name(&card.name)
                                    ),
                                );
                                ui.horizontal(|ui| {
                                    if card.frames.is_empty() && card.decoding.is_none() {
                                        if chrome::stone_button(ui, "▶ Play").clicked() {
                                            act = Some("play");
                                        }
                                    } else if card.decoding.is_some() {
                                        chrome::hint(ui, "decoding…");
                                    } else if chrome::stone_button(ui, "■ Stop").clicked() {
                                        card.frames.clear();
                                    }
                                    if chrome::blade_button(ui, "✓ Approve", true).clicked() {
                                        act = Some("approve");
                                    }
                                    if chrome::stone_button(ui, "✕ Reject").clicked() {
                                        act = Some("reject");
                                    }
                                });
                            }
                            CardState::Approved(n) => {
                                ui.label(
                                    RichText::new(format!("✓ added as \"{n}\""))
                                        .color(c32(pal::OK)),
                                );
                            }
                            CardState::Rejected => {
                                ui.label(
                                    RichText::new("✕ rejected (deleted)")
                                        .color(c32(pal::TEXT_MUTE)),
                                );
                            }
                        }
                        if !card.note.is_empty() {
                            chrome::hint(ui, &card.note);
                        }
                    });
                });
            });
        match act {
            Some("play") => self.play(i, &ctx),
            Some("approve") => self.propose_approve(i),
            Some("reject") => self.reject(i),
            _ => {}
        }
    }
}

impl Default for ImportTab {
    fn default() -> Self {
        Self::new()
    }
}

fn or_dash(s: &str) -> &str {
    if s.is_empty() {
        "–"
    } else {
        s
    }
}

/// Names in the built-in animation set (never replaced by a user clip).
fn builtin_names() -> std::collections::BTreeSet<String> {
    lillith_anim::atlas::default_manifest_path()
        .and_then(|p| lillith_anim::atlas::Manifest::load(&p).ok())
        .map(|m| m.clips.into_keys().collect())
        .unwrap_or_default()
}

fn load_preview(ctx: &egui::Context, p: &Path, id: &str) -> Option<egui::TextureHandle> {
    if std::fs::metadata(p).ok()?.len() > MAX_PREVIEW_BYTES {
        return None;
    }
    let img = image::open(p).ok()?.to_rgba8();
    let ci = egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    );
    Some(ctx.load_texture(format!("import-preview-{id}"), ci, Default::default()))
}

#[cfg(feature = "file-dialog")]
fn browse_video(ctx: &egui::Context) -> Option<Task<Option<PathBuf>>> {
    Some(Task::spawn(ctx, "browse-video", || {
        let mut d = rfd::FileDialog::new()
            .set_title("Pick a video to import")
            .add_filter("Videos", vi::ACCEPTED_EXT);
        if let Some(h) = lillith_setup::paths::home_dir() {
            d = d.set_directory(h);
        }
        d.pick_file()
    }))
}

#[cfg(not(feature = "file-dialog"))]
fn browse_video(_ctx: &egui::Context) -> Option<Task<Option<PathBuf>>> {
    None
}

impl SettingsTab for ImportTab {
    fn id(&self) -> &str {
        "import"
    }
    fn title(&self) -> &str {
        "Pose Builder"
    }
    fn rune(&self) -> usize {
        20
    }
    fn busy(&self) -> bool {
        self.job.is_some() || self.cards.iter().any(|c| c.decoding.is_some())
    }

    fn tick(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        self.drain_job();
        self.poll_self_serve(ctx);
        if let Some(t) = &mut self.browsing {
            if let Some(r) = t.poll() {
                self.browsing = None;
                if let Some(p) = r {
                    self.choose(p, shared);
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        ui.label(
            RichText::new(
                "Turn your own videos into poses. The video stays where it is (only its path \
                 is used); the pipeline cuts her out into clips you approve one by one. \
                 Approved clips are added next to the built-in ones, never replacing any.",
            )
            .color(c32(pal::TEXT_DIM)),
        );
        ui.add_space(6.0);
        let ctx = ui.ctx().clone();
        let idle = self.job.is_none();

        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    idle,
                    egui::SelectableLabel::new(self.mode == PoseMode::Import, "Import Video"),
                )
                .clicked()
            {
                self.mode = PoseMode::Import;
            }
            if ui
                .add_enabled(
                    idle,
                    egui::SelectableLabel::new(
                        self.mode == PoseMode::Create,
                        "Create / Remix (Local Agent)",
                    ),
                )
                .clicked()
            {
                self.mode = PoseMode::Create;
                if self.available_clips.is_empty() {
                    self.refresh_available_clips();
                }
            }
            if ui
                .add_enabled(
                    idle,
                    egui::SelectableLabel::new(self.mode == PoseMode::Templates, "Templates"),
                )
                .clicked()
            {
                self.mode = PoseMode::Templates;
            }
        });
        ui.add_space(6.0);

        if self.mode == PoseMode::Templates {
            self.templates.ui(ui);
        } else if self.mode == PoseMode::Create {
            self.create_ui(ui, shared);
        } else {
            chrome::section(ui, "IMPORT VIDEO", Some("Soul Contract gated"), |ui| {
                self.drop_zone(ui, shared);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let r = ui.add_enabled(
                        idle,
                        egui::TextEdit::singleline(&mut self.input_buf)
                            .hint_text("or paste a path to a video")
                            .desired_width(320.0),
                    );
                    if r.lost_focus() && !self.input_buf.trim().is_empty() {
                        let p = PathBuf::from(self.input_buf.trim());
                        if self.input.as_deref() != Some(p.as_path()) {
                            self.choose(p, shared);
                        }
                    }
                    if cfg!(feature = "file-dialog")
                        && idle
                        && self.browsing.is_none()
                        && chrome::stone_button(ui, "Browse…").clicked()
                    {
                        self.browsing = browse_video(&ctx);
                    }
                    if chrome::blade_button(ui, "✦ Start import", idle && self.input.is_some())
                        .clicked()
                    {
                        self.propose_start();
                    }
                });
                egui::CollapsingHeader::new("Advanced")
                    .id_salt("import-advanced")
                    .show(ui, |ui| {
                        ui.add_enabled_ui(idle, |ui| {
                            chrome::row(ui, "Cut-out", |ui| {
                                egui::ComboBox::from_id_salt("import-matte")
                                    .selected_text(self.matte.label())
                                    .show_ui(ui, |ui| {
                                        for m in Matte::ALL {
                                            ui.selectable_value(&mut self.matte, m, m.label());
                                        }
                                    });
                            });
                            chrome::row(ui, "Max clips", |ui| {
                                ui.add(
                                    egui::DragValue::new(&mut self.max_candidates).range(0..=99),
                                );
                                chrome::hint(ui, "0 = no limit");
                            });
                        });
                    });
                if self.job.is_some() || !self.stage.is_empty() {
                    ui.add_space(6.0);
                    self.progress(ui);
                }
                if let Some(e) = &self.error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(e).color(c32(pal::BAD)));
                }
            });
        }

        if !self.cards.is_empty() {
            chrome::section(ui, "CLIPS", Some("approve to add"), |ui| {
                for i in 0..self.cards.len() {
                    self.card_ui(i, ui);
                    ui.add_space(6.0);
                }
            });
        }

        if self.mode != PoseMode::Templates {
            let shown: Vec<PathBuf> = self.cards.iter().filter_map(|c| c.folder.clone()).collect();
            self.templates.set_staged_hidden(shown);
            self.templates.staged_ui(ui, !idle);
            self.templates.draw_contract(ui.ctx());
        }

        let choice = self.with_view(|v| soul_contract_popup(ui.ctx(), egui::Id::new(CARD_ID), v));
        match choice.flatten() {
            Some(ContractChoice::Yes) => self.confirm(ui.ctx()),
            Some(ContractChoice::No) => self.deny(),
            _ => {}
        }

        chrome::section(ui, "LOG", Some("local only"), |ui| {
            if self.log.is_empty() {
                chrome::hint(ui, "no output yet");
            } else {
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        chrome::code_block(ui, &self.log.join("\n"));
                    });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::shared;
    use super::*;
    use std::time::{Duration, Instant};

    fn tmp(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("lillith-import-tab-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A tab pointed at `dir` (staging, clips, audit) with `script` as the
    /// pipeline.
    fn tab_in(dir: &Path, script: &Path) -> ImportTab {
        let mut t = ImportTab::new();
        t.audit = Some(dir.join("audit.log"));
        t.staging_root = Some(dir.join("import-staging"));
        t.clips_dir = Some(dir.join("user-clips"));
        t.tools_override = Some(Tools {
            python: vi::find_python().unwrap_or_else(|| "python3".into()),
            script: script.to_path_buf(),
            ffmpeg: None,
            ffprobe: None,
            model: None,
        });
        t
    }

    fn frame(ctx: &egui::Context, tab: &mut ImportTab, s: &mut Shared, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            tab.tick(ctx, s);
            egui::CentralPanel::default().show(ctx, |ui| tab.ui(ui, s));
        });
    }

    fn pump(tab: &mut ImportTab, until: impl Fn(&ImportTab) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !until(tab) {
            assert!(Instant::now() < end, "timed out; log: {:?}", tab.log);
            tab.drain_job();
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn only_videos_are_accepted() {
        let d = tmp("accept");
        let mut s = shared();
        let mut t = tab_in(&d, Path::new("/none"));
        std::fs::write(d.join("a.png"), b"x").unwrap();
        t.choose(d.join("a.png"), &mut s);
        assert!(t.input.is_none());
        t.choose(d.join("missing.mp4"), &mut s);
        assert!(t.input.is_none());
        std::fs::write(d.join("clip.MOV"), b"x").unwrap();
        t.choose(d.join("clip.MOV"), &mut s);
        assert_eq!(t.input, Some(d.join("clip.MOV")));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn start_needs_a_card_and_escape_denies_with_audit() {
        let d = tmp("deny");
        std::fs::write(d.join("v.mp4"), b"x").unwrap();
        let mut s = shared();
        let mut t = tab_in(&d, &d.join("user_import.py"));
        t.input = Some(d.join("v.mp4"));
        t.propose_start();
        assert!(matches!(t.pending, Some(Pending::Start { .. })));
        let ctx = egui::Context::default();
        lillith_theme::egui_theme::install(&ctx);
        for _ in 0..3 {
            frame(&ctx, &mut t, &mut s, vec![]);
        }
        assert!(ctx
            .read_response(egui::Id::new(CARD_ID).with("yes"))
            .is_some());
        assert!(t.job.is_none(), "nothing runs before Yes");
        // Enter never approves; Escape denies.
        let key = |k| egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &mut t, &mut s, vec![key(egui::Key::Enter)]);
        assert!(t.job.is_none() && t.pending.is_some());
        frame(&ctx, &mut t, &mut s, vec![key(egui::Key::Escape)]);
        assert!(t.pending.is_none() && t.job.is_none());
        let log = std::fs::read_to_string(d.join("audit.log")).unwrap_or_default();
        assert!(
            log.contains("DENY") && log.contains("pose builder import v.mp4"),
            "{log}"
        );
        assert!(!log.contains("CONFIRM"), "{log}");
        assert!(
            !d.join("import-staging").exists()
                || std::fs::read_dir(d.join("import-staging"))
                    .unwrap()
                    .next()
                    .is_none()
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn missing_tools_show_a_clear_message() {
        let mut t = ImportTab::new();
        t.input = Some("/x.mp4".into());
        t.staging_root = Some(std::env::temp_dir());
        // With a real search this may or may not find things; force a miss.
        assert!(vi::missing_tools(None, None, None, None)
            .unwrap()
            .contains("Python"));
        t.tools_override = None;
        t.propose_start();
        assert!(t.pending.is_some() || t.error.is_some());
    }

    /// A stub pipeline honouring the contract and the real pipeline's
    /// layout (stands in for tools/video-pipeline/user_import.py):
    /// `<out>/user_v_NN/` with `<stem>.json/.mp4/_sheet.png/_preview.png`
    /// and `qa/`. `mode`: "ok", "hang" (until cancelled) or "fail" (one
    /// candidate, then an error).
    fn stub_script(dir: &Path, mode: &str) -> PathBuf {
        let (sheet, preview) = (dir.join("sheet.png"), dir.join("preview.png"));
        image::RgbaImage::new(32, 16).save(&sheet).unwrap();
        image::RgbaImage::new(8, 16).save(&preview).unwrap();
        let p = dir.join("user_import.py");
        let body = format!(
            r#"import json, os, shutil, signal, sys, time
a = sys.argv
out = a[a.index("--out") + 1]
assert "--json-progress" in a and a[a.index("--threads") + 1] == "2"
assert "--ffmpeg" not in a, "only a bundled ffmpeg is passed"
def bye(*_):
    shutil.rmtree(out, ignore_errors=True)
    os._exit(130)
signal.signal(signal.SIGTERM if os.name != "nt" else signal.SIGBREAK, bye)
def say(**k): print(json.dumps(k), flush=True)
say(event="progress", stage="probe", pct=10, msg="probing")
print("a stray line", flush=True)
if "{mode}" == "hang":
    while True: time.sleep(0.05)
def cand(n, ok):
    stem = "user_v_%02d" % n
    d = os.path.join(out, stem)
    os.makedirs(os.path.join(d, "qa"))
    open(os.path.join(d, stem + ".mp4"), "wb").write(b"mp4")
    shutil.copy({sheet:?}, os.path.join(d, stem + "_sheet.png"))
    shutil.copy({preview:?}, os.path.join(d, stem + "_preview.png"))
    json.dump({{"name": stem, "frame_count": 4, "frame_width": 8, "frame_height": 16, "fps": 12,
               "loop": False, "baseline_y": 15, "anchor": [4, 15], "sheet": stem + "_sheet.png",
               "video": {{"file": stem + ".mp4", "layout": "alpha_side_by_side"}}}},
              open(os.path.join(d, stem + ".json"), "w"))
    say(event="progress", stage="qa", pct=40 * n, msg=stem)
    say(event="candidate", id=stem, mp4=os.path.abspath(os.path.join(d, stem + ".mp4")),
        preview_png=os.path.abspath(os.path.join(d, stem + "_preview.png")), frames=4, fps=12,
        qa={{"pass": ok, "white_edge": "ok", "fringe": "PASS" if ok else "FAIL max_white 9"}},
        suggested_name=stem)
cand(1, True)
say(event="progress", stage="matte", pct=30, msg="back to matte; pct never drops")
if "{mode}" == "fail":
    say(event="error", msg="ran out of movements")
    sys.exit(1)
cand(2, False)
say(event="candidate", id="evil", mp4="/etc/passwd", preview_png="/etc/hostname", frames=1, fps=1, qa={{}})
say(event="done", candidates=2, peak_rss_mb=321)
"#,
            sheet = sheet.display().to_string(),
            preview = preview.display().to_string(),
        );
        std::fs::write(&p, body).unwrap();
        p
    }

    fn start_now(t: &mut ImportTab) {
        t.propose_start();
        let ctx = egui::Context::default();
        t.confirm(&ctx);
        assert!(t.job.is_some(), "{:?}", t.error);
    }

    #[test]
    fn full_run_approve_and_reject() {
        if vi::find_python().is_none() {
            return;
        }
        let d = tmp("run");
        std::fs::write(d.join("v.mp4"), b"x").unwrap();
        let script = stub_script(&d, "ok");
        let mut t = tab_in(&d, &script);
        t.input = Some(d.join("v.mp4"));
        start_now(&mut t);
        let staging = t.staging.clone().unwrap();
        assert!(staging.starts_with(d.join("import-staging")));
        pump(&mut t, |t| t.job.is_none());
        assert_eq!(t.stage, "done");
        assert_eq!(t.pct, 100.0);
        assert_eq!(
            t.cards.len(),
            2,
            "the outside-staging candidate is ignored: {:?}",
            t.log
        );
        assert!(t.log.iter().any(|l| l == "a stray line"));
        assert!(
            t.log.iter().any(|l| l.contains("peak memory 321 MB")),
            "{:?}",
            t.log
        );
        assert!(t.cards[0].c.qa.pass && !t.cards[1].c.qa.pass);
        // Approve the first (renamed).
        t.cards[0].name = "My Wave".into();
        t.propose_approve(0);
        assert!(matches!(
            t.pending,
            Some(Pending::Approve {
                qa_failed: false,
                ..
            })
        ));
        t.confirm(&egui::Context::default());
        assert_eq!(t.cards[0].state, CardState::Approved("my_wave".into()));
        let clips = d.join("user-clips");
        for f in ["my_wave.mp4", "my_wave_sheet.png", "my_wave.json"] {
            assert!(clips.join("my_wave").join(f).is_file(), "{f}");
        }
        assert!(!clips.join("my_wave/my_wave_preview.png").exists());
        assert!(!clips.join("my_wave/qa").exists());
        let m = user_clips::load_user_manifest(&clips).unwrap();
        assert!(m.clips.contains_key("my_wave"));
        assert!(
            !staging.join("user_v_01").exists(),
            "approved: staged copy gone"
        );
        assert!(staging.exists(), "kept while a card is open");
        // A failed-QA clip can still be approved, with a loud card.
        t.propose_approve(1);
        assert!(matches!(
            t.pending,
            Some(Pending::Approve {
                qa_failed: true,
                ..
            })
        ));
        let p = t.pending.as_ref().unwrap();
        assert!(p.summary().contains("QA FAILED"), "{}", p.summary());
        t.deny();
        assert_eq!(t.cards[1].state, CardState::Open, "No keeps the card");
        t.reject(1);
        assert_eq!(t.cards[1].state, CardState::Rejected);
        assert!(!staging.exists(), "all decided: staging removed");
        let log = std::fs::read_to_string(d.join("audit.log")).unwrap();
        assert_eq!(log.matches("CONFIRM").count(), 2, "{log}");
        assert_eq!(log.matches("DENY").count(), 1, "{log}");
        // A second import under the same name is suffixed, never overwritten.
        start_now(&mut t);
        pump(&mut t, |t| t.job.is_none());
        t.cards[0].name = "my wave".into();
        t.propose_approve(0);
        t.confirm(&egui::Context::default());
        assert_eq!(t.cards[0].state, CardState::Approved("my_wave_2".into()));
        t.reject(1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn clips_announced_before_an_error_stay_approvable() {
        if vi::find_python().is_none() {
            return;
        }
        let d = tmp("fail");
        std::fs::write(d.join("v.mp4"), b"x").unwrap();
        let script = stub_script(&d, "fail");
        let mut t = tab_in(&d, &script);
        t.input = Some(d.join("v.mp4"));
        start_now(&mut t);
        pump(&mut t, |t| t.job.is_none());
        assert_eq!(t.stage, "failed");
        assert_eq!(t.error.as_deref(), Some("ran out of movements"));
        assert_eq!(t.cards.len(), 1);
        t.propose_approve(0);
        t.confirm(&egui::Context::default());
        assert_eq!(t.cards[0].state, CardState::Approved("user_v_01".into()));
        assert!(d.join("user-clips/user_v_01/user_v_01.mp4").is_file());
        assert!(t.staging.is_none(), "all decided: staging removed");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cancel_stops_the_run_and_removes_staging() {
        if vi::find_python().is_none() {
            return;
        }
        let d = tmp("cancel");
        std::fs::write(d.join("v.mp4"), b"x").unwrap();
        let script = stub_script(&d, "hang");
        let mut t = tab_in(&d, &script);
        t.input = Some(d.join("v.mp4"));
        start_now(&mut t);
        let staging = t.staging.clone().unwrap();
        pump(&mut t, |t| t.stage == "probe");
        assert_eq!(t.pct, 10.0);
        t.cancel();
        pump(&mut t, |t| t.job.is_none());
        assert_eq!(t.stage, "cancelled");
        assert!(!staging.exists());
        assert!(t.cards.is_empty());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn create_rejects_non_loopback_llm_url() {
        let d = tmp("create-nonloop");
        let mut t = tab_in(&d, &d.join("user_import.py"));
        t.planner_script_override = Some(stub_script(&d, "ok"));
        t.selected_sources.insert("idle_a".into());
        t.llm_url = "https://api.example.com/v1".into();
        t.use_llm = true;
        t.propose_create();
        assert!(t.pending.is_none());
        assert!(t.error.as_deref().unwrap_or("").contains("loopback only"));
    }

    #[test]
    fn create_timeout_is_captured_in_the_approval_command() {
        let d = tmp("create-timeout");
        let mut t = tab_in(&d, &d.join("user_import.py"));
        t.planner_script_override = Some(stub_script(&d, "ok"));
        t.selected_sources.insert("idle_a".into());
        t.use_llm = true;
        t.llm_timeout_s = 720.0;
        t.propose_create();
        t.llm_timeout_s = 30.0;
        let Some(Pending::StartCreate { cmd, action, .. }) = t.pending.take() else {
            panic!("expected an approval card: {:?}", t.error);
        };
        assert!(cmd
            .argv()
            .windows(2)
            .any(|w| w[0] == "--llm-timeout" && w[1] == "720"));
        match action {
            PendingAction::RunCommand { command, .. } => {
                assert!(command.contains("--llm-timeout 720"), "{command}");
            }
            other => panic!("unexpected action: {other:?}"),
        }
        assert!(t.job.is_none());
    }

    #[test]
    fn create_timeout_warning_stays_visible_after_later_progress() {
        let d = tmp("create-timeout-warning");
        let mut t = tab_in(&d, &d.join("user_import.py"));
        let warning = format!(
            "{}300 seconds; using the deterministic CPU planner instead.",
            vi::LLM_TIMEOUT_PREFIX
        );
        t.on_event(Event::Progress {
            stage: "plan".into(),
            pct: 38.0,
            msg: warning.clone(),
        });
        t.on_event(Event::Progress {
            stage: "remix".into(),
            pct: 80.0,
            msg: "rendering".into(),
        });
        t.on_event(Event::Done {
            candidates: 1,
            peak_rss_mb: None,
        });
        assert_eq!(t.llm_timeout_notice.as_deref(), Some(warning.as_str()));
        assert_eq!(t.msg, "rendering");
        assert!(t.log.iter().any(|l| l.contains(&warning)));
        assert!(t.error.is_none());
    }

    #[test]
    fn create_batch_requires_soul_contract_and_escape_denies() {
        let d = tmp("create-card");
        let mut t = tab_in(&d, &d.join("user_import.py"));
        t.planner_script_override = Some(stub_script(&d, "ok"));
        t.selected_sources.insert("idle_a".into());
        t.create_batch = 2;
        t.propose_create();
        assert!(t.pending.is_some());
        assert!(t.job.is_none());

        let ctx = egui::Context::default();
        lillith_theme::egui_theme::install(&ctx);
        let mut s = shared();
        frame(&ctx, &mut t, &mut s, vec![]);
        frame(
            &ctx,
            &mut t,
            &mut s,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(t.pending.is_none());
        assert!(t.job.is_none());
        let log = std::fs::read_to_string(d.join("audit.log")).unwrap_or_default();
        assert!(
            log.contains("DENY") && log.contains("pose builder create batch=2"),
            "audit log: {log}"
        );
    }

    #[test]
    fn create_batch_streams_candidates_and_approves_additively() {
        let d = tmp("create-run");
        let stub = stub_script(&d, "ok");
        let mut t = tab_in(&d, &stub);
        t.planner_script_override = Some(stub);
        t.selected_sources.insert("idle_a".into());
        t.create_batch = 1;
        t.propose_create();
        assert!(t.pending.is_some());
        let ctx = egui::Context::default();
        t.confirm(&ctx);
        pump(&mut t, |t| t.job.is_none());
        assert!(!t.cards.is_empty(), "expected streamed candidate cards");
        let first_name = t.cards[0].name.clone();
        t.propose_approve(0);
        assert!(t.pending.is_some());
        t.confirm(&ctx);
        assert!(matches!(t.cards[0].state, CardState::Approved(_)));
        assert!(t.clips_dir.as_ref().unwrap().join(&first_name).is_dir());
    }

    fn write_proposal(root: &Path, name: &str) -> PathBuf {
        let dir = root.join(vi::SELF_SERVE_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(
            &p,
            r#"{"kind":"lillith-self-serve-clip","request":"explicit nude teasing loop","sources":["idle_a"],"seed":3,"planner":"deterministic","recipes":[{"name":"remix_one","segments":[{"source":"idle_a"}]}]}"#,
        )
        .unwrap();
        p
    }

    #[test]
    fn self_serve_proposal_waits_on_the_card_and_yes_renders_it_only_after_the_click() {
        let d = tmp("self-serve-yes");
        let stub = stub_script(&d, "ok");
        let mut t = tab_in(&d, &stub);
        t.planner_script_override = Some(stub.clone());
        let root = t.staging_root.clone().unwrap();
        let prop = write_proposal(&root, "proposal-10.json");
        let ctx = egui::Context::default();
        let mut s = shared();
        t.tick(&ctx, &mut s);
        assert!(
            matches!(t.pending, Some(Pending::StartCreate { by_her: true, .. })),
            "proposal should raise her card: {:?}",
            t.error
        );
        assert!(t.job.is_none(), "nothing renders before the click");
        assert!(matches!(
            t.pending,
            Some(Pending::StartCreate {
                by_her: true,
                proposal: Some(_),
                ..
            })
        ));
        let view_her = t.with_view(|v| v.initiator == Initiator::Her);
        assert_eq!(view_her, Some(true));
        t.confirm(&ctx);
        assert!(t.pending.is_none());
        assert!(!prop.exists(), "proposal retired as shown");
        assert!(prop.with_file_name("proposal-10.json.shown").exists());
        let job = t.job.as_ref().expect("Yes starts the render");
        let _ = job;
    }

    #[test]
    fn self_serve_proposal_no_sets_it_aside_and_renders_nothing() {
        let d = tmp("self-serve-no");
        let stub = stub_script(&d, "ok");
        let mut t = tab_in(&d, &stub);
        t.planner_script_override = Some(stub.clone());
        let root = t.staging_root.clone().unwrap();
        let prop = write_proposal(&root, "proposal-11.json");
        let ctx = egui::Context::default();
        let mut s = shared();
        t.tick(&ctx, &mut s);
        assert!(matches!(
            t.pending,
            Some(Pending::StartCreate { by_her: true, .. })
        ));
        t.deny();
        assert!(t.pending.is_none());
        assert!(t.job.is_none());
        assert!(prop.with_file_name("proposal-11.json.denied").exists());
    }
}
