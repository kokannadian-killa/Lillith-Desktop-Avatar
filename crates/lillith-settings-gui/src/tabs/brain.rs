//! Chat / Brain: Lily's local LLM, as the first-run setup wizard
//! (Avatar ✔ › Runtime › Pick model › Persona › Test & save) on top of
//! `lillith-setup`.

/// The Modelfile editor window: Lily's active model profile
/// ([`lillith_setup::modelfile_editor`]) as fields (persona, temperature, top_p,
/// top_k, repeat_penalty, ctx, threads, max tokens) plus the raw Modelfile
/// text, kept in sync both ways. It pops up when a download starts (so the
/// persona can be worked on while the model arrives) and opens from
/// "✎ Edit Modelfile" any time later.
mod editor {
    use crate::chrome;
    use egui::RichText;
    use lillith_setup::modelfile_editor::{self as active, ActiveProfile};
    use lillith_setup::validate::FieldError;
    use lillith_theme::egui_theme::c32;
    use lillith_theme::palette as pal;
    use std::path::PathBuf;

    /// What the window asked for this frame.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum EditorAction {
        None,
        Save,
    }

    pub struct ModelfileEditor {
        pub open: bool,
        /// `active.modelfile` (`None`: no home / config folder).
        pub path: Option<PathBuf>,
        /// The fields.
        pub profile: ActiveProfile,
        /// The profile as last saved / loaded (for "unsaved").
        pub saved: ActiveProfile,
        /// The raw view.
        pub raw: String,
        /// The raw text doesn't parse (fields keep the last good value).
        pub raw_error: Option<String>,
        pub note: Option<Result<String, String>>,
    }

    impl ModelfileEditor {
        /// Loads `path` (Lily's defaults for `gguf` when it is missing or bad).
        pub fn load(path: Option<PathBuf>, gguf: &str) -> Self {
            let (profile, note) = match path.as_deref().map(active::load) {
                Some(Ok(Some(p))) => (p, None),
                Some(Err(e)) => (
                    ActiveProfile::for_model(gguf),
                    Some(Err(format!("{e} — showing Lily's defaults"))),
                ),
                _ => (ActiveProfile::for_model(gguf), None),
            };
            let raw = profile.render();
            Self {
                open: false,
                path,
                saved: profile.clone(),
                profile,
                raw,
                raw_error: None,
                note,
            }
        }

        pub fn dirty(&self) -> bool {
            self.profile != self.saved
        }

        /// Field edit → raw text.
        pub fn fields_changed(&mut self) {
            self.raw = self.profile.render();
            self.raw_error = None;
        }

        /// Raw edit → fields (when it parses).
        pub fn raw_changed(&mut self) {
            match ActiveProfile::parse(&self.raw) {
                Ok(p) => {
                    self.profile = p;
                    self.raw_error = None;
                }
                Err(e) => self.raw_error = Some(e.to_string()),
            }
        }

        /// Lily's default persona and sampling; the model is kept.
        pub fn reset(&mut self) {
            self.profile.reset_to_default();
            self.fields_changed();
        }

        /// Sets the model (download started / finished, model picked).
        pub fn set_model(&mut self, gguf: &str) {
            if self.profile.gguf != gguf {
                self.profile.gguf = gguf.to_string();
                self.saved.gguf = gguf.to_string();
                self.fields_changed();
            }
        }

        pub fn errors(&self) -> Vec<FieldError> {
            let mut e = self.profile.validate();
            if let Some(r) = &self.raw_error {
                e.insert(
                    0,
                    FieldError {
                        key: "modelfile".into(),
                        message: r.clone(),
                    },
                );
            }
            e
        }

        /// Validates and writes the file; the caller then applies it.
        pub fn write(&mut self) -> Result<PathBuf, String> {
            if let Some(e) = self.errors().first() {
                return Err(format!("{}: {}", e.key, e.message));
            }
            let path = self
                .path
                .clone()
                .ok_or("no config folder to save active.modelfile in")?;
            active::save(&path, &self.profile).map_err(|e| e.to_string())?;
            self.saved = self.profile.clone();
            Ok(path)
        }

        /// The window. `downloading`: the model's progress line, if any.
        pub fn window(&mut self, ctx: &egui::Context, downloading: Option<String>) -> EditorAction {
            if !self.open {
                return EditorAction::None;
            }
            let mut open = true;
            let mut action = EditorAction::None;
            egui::Window::new("Lily's Modelfile")
                .id(egui::Id::new("lily-active-modelfile"))
                .open(&mut open)
                .default_size([640.0, 560.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    action = self.body(ui, downloading.as_deref());
                });
            self.open = open;
            action
        }

        fn body(&mut self, ui: &mut egui::Ui, downloading: Option<&str>) -> EditorAction {
            let mut action = EditorAction::None;
            if let Some(d) = downloading {
                ui.label(
                    RichText::new(format!("↓ {d}"))
                        .small()
                        .color(c32(pal::TEXT_MUTE)),
                );
                chrome::hint(
                    ui,
                    "edit while it downloads; Save now, it is used when the model is ready",
                );
            }
            let model = if self.profile.gguf.is_empty() {
                "(no model yet)".to_string()
            } else {
                self.profile.gguf.clone()
            };
            chrome::hint(ui, &format!("FROM {model}"));
            let mut changed = false;
            ui.label(RichText::new("SYSTEM · persona").strong());
            changed |= ui
                .add(
                    egui::TextEdit::multiline(&mut self.profile.system)
                        .desired_rows(7)
                        .desired_width(f32::INFINITY),
                )
                .changed();
            chrome::hint(
            ui,
            "the hard-limit line (and the read-aloud rule) is added on save if a custom persona lacks it",
        );
            let p = &mut self.profile;
            egui::Grid::new("lily-active-params")
                .num_columns(4)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    let (lo, hi) = active::TEMPERATURE_RANGE;
                    ui.label("temperature");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut p.temperature)
                                .speed(0.01)
                                .range(lo..=hi)
                                .max_decimals(2),
                        )
                        .changed();
                    let (lo, hi) = active::TOP_P_RANGE;
                    ui.label("top_p");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut p.top_p)
                                .speed(0.01)
                                .range(lo..=hi)
                                .max_decimals(2),
                        )
                        .changed();
                    ui.end_row();
                    let (lo, hi) = active::TOP_K_RANGE;
                    ui.label("top_k");
                    changed |= ui
                        .add(egui::DragValue::new(&mut p.top_k).range(lo..=hi))
                        .changed();
                    let (lo, hi) = active::REPEAT_PENALTY_RANGE;
                    ui.label("repeat_penalty");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut p.repeat_penalty)
                                .speed(0.01)
                                .range(lo..=hi)
                                .max_decimals(2),
                        )
                        .changed();
                    ui.end_row();
                    let (lo, hi) = active::CTX_RANGE;
                    ui.label("ctx (-c)");
                    changed |= ui
                        .add(egui::DragValue::new(&mut p.ctx).speed(64).range(lo..=hi))
                        .changed();
                    let (lo, hi) = active::THREADS_RANGE;
                    ui.label("threads (-t, 0 = cores)");
                    changed |= ui
                        .add(egui::DragValue::new(&mut p.threads).range(lo..=hi))
                        .changed();
                    ui.end_row();
                    let (lo, hi) = active::MAX_TOKENS_RANGE;
                    ui.label("max tokens");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut p.max_tokens)
                                .speed(8)
                                .range(lo..=hi),
                        )
                        .changed();
                    ui.end_row();
                });
            if changed {
                self.fields_changed();
            }
            ui.add_space(4.0);
            egui::CollapsingHeader::new("Raw Modelfile")
                .default_open(false)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            if ui
                                .add(
                                    egui::TextEdit::multiline(&mut self.raw)
                                        .code_editor()
                                        .desired_rows(10)
                                        .desired_width(f32::INFINITY),
                                )
                                .changed()
                            {
                                self.raw_changed();
                            }
                        });
                });
            for e in self.errors() {
                ui.label(
                    RichText::new(format!("⚠ {}: {}", e.key, e.message))
                        .small()
                        .color(c32(pal::WARN)),
                );
            }
            ui.horizontal(|ui| {
                let ok = self.errors().is_empty();
                if chrome::blade_button(ui, "SAVE · USE NOW", ok).clicked() && ok {
                    action = EditorAction::Save;
                }
                if chrome::stone_button(ui, "↺ Reset to default").clicked() {
                    self.reset();
                }
                if self.dirty() {
                    chrome::hint(ui, "unsaved");
                }
            });
            if let Some(p) = &self.path {
                chrome::hint(ui, &format!("→ {}", p.display()));
            }
            match &self.note {
                Some(Ok(n)) => {
                    ui.label(RichText::new(format!("✔ {n}")).small().color(c32(pal::OK)));
                }
                Some(Err(e)) => {
                    ui.label(
                        RichText::new(format!("⚠ {e}"))
                            .small()
                            .color(c32(pal::WARN)),
                    );
                }
                None => {}
            }
            action
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use lillith_setup::modelfile::{HARD_LIMIT_RULE, LILY_SYSTEM_PROMPT};

        fn tmp(tag: &str) -> PathBuf {
            let d = std::env::temp_dir()
                .join(format!("lillith-mf-editor-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            d.join("active.modelfile")
        }

        #[test]
        fn fields_and_raw_stay_in_sync() {
            let mut e = ModelfileEditor::load(None, "/m/a.gguf");
            assert_eq!(e.profile.system, LILY_SYSTEM_PROMPT);
            e.profile.top_k = 77;
            e.fields_changed();
            assert!(e.raw.contains("PARAMETER top_k 77"));
            e.raw = e.raw.replace("top_k 77", "top_k 12");
            e.raw_changed();
            assert_eq!(e.profile.top_k, 12);
            e.raw = e.raw.replace("top_k 12", "top_k twelve");
            e.raw_changed();
            assert_eq!(e.profile.top_k, 12, "fields keep the last good value");
            assert!(e.write().is_err(), "a broken raw view can't be saved");
            assert!(e.errors()[0].message.contains("top_k"));
        }

        #[test]
        fn save_validates_writes_and_reset_keeps_the_model() {
            let f = tmp("save");
            let mut e = ModelfileEditor::load(Some(f.clone()), "/m/a.gguf");
            e.profile.temperature = 5.0;
            e.fields_changed();
            assert!(e.write().unwrap_err().contains("temperature"));
            assert!(!f.exists());
            e.profile.temperature = 0.5;
            e.profile.system = "Be Lily.".into();
            e.fields_changed();
            assert!(e.dirty());
            assert_eq!(e.write().unwrap(), f);
            assert!(!e.dirty());
            let back = active::load(&f).unwrap().unwrap();
            assert_eq!(back.temperature, 0.5);
            assert!(back.system.contains(HARD_LIMIT_RULE), "hard limit appended");
            let again = ModelfileEditor::load(Some(f.clone()), "");
            assert_eq!(again.profile.gguf, "/m/a.gguf");
            let mut r = again;
            r.reset();
            assert_eq!(r.profile, ActiveProfile::for_model("/m/a.gguf"));
            let _ = std::fs::remove_dir_all(f.parent().unwrap());
        }
    }
}

use super::{SettingsTab, Shared};
use crate::chrome;
use crate::task::Task;
use editor::{EditorAction, ModelfileEditor};
use egui::{pos2, vec2, Align2, RichText, Sense};
use lillith_core::soul_contract::{
    MODEL_SERVER_KIND, OLLAMA_CREATE_KIND, OLLAMA_CREATE_UNGATED_TAG, SETTINGS_UNGATED_TAG,
};
use lillith_quantumsec::consent::AwakeningState;
use lillith_setup::check::{self, ServerHealth};
use lillith_setup::config::{self as llm, Backend, LlmConfig};
use lillith_setup::download::catalog::{self, CatalogModel};
use lillith_setup::download::{self, DownloadControl, Progress};
use lillith_setup::modelfile::{
    lily_modelfile, Instruction, LilyParams, Modelfile, LILY_SYSTEM_PROMPT,
};
use lillith_setup::scan::{
    self, ModelInfo, Recommendation, ScanHandle, ScanOptions, ScanReport, Tier,
};
use lillith_setup::template::ChatTemplate;
use lillith_setup::validate::{self, ValidateCtx};
use lillith_setup::{launch, paths, wizard};
use lillith_theme::egui_theme::{self as th, c32};
use lillith_theme::geom;
use lillith_theme::palette::{self as pal, Rgba};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Avatar,
    Runtime,
    PickModel,
    Persona,
    TestSave,
    /// Offline & Local Models (additive; docs/GEMINI_OFFLINE_INTEGRATION_PLAN.md).
    Offline,
    /// QuantumSec / DemonOS shield intro (additive; nothing removed).
    QuantumSec,
}

impl Step {
    pub const ALL: [Step; 7] = [
        Step::Avatar,
        Step::Runtime,
        Step::PickModel,
        Step::Persona,
        Step::TestSave,
        Step::Offline,
        Step::QuantumSec,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Step::Avatar => "Avatar",
            Step::Runtime => "Runtime",
            Step::PickModel => "Pick model",
            Step::Persona => "Persona",
            Step::TestSave => "Test & save",
            Step::Offline => "Offline & Local Models",
            Step::QuantumSec => "QuantumSec",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        let k: String = s
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        Some(match k.as_str() {
            "avatar" => Step::Avatar,
            "runtime" => Step::Runtime,
            "pickmodel" | "model" | "pick" => Step::PickModel,
            "persona" | "modelfile" => Step::Persona,
            "testsave" | "test" | "save" => Step::TestSave,
            "offline" | "offlinelocalmodels" | "localmodels" | "entitlements" => Step::Offline,
            "quantumsec" | "qsec" | "phantomcore" | "demonos" => Step::QuantumSec,
            _ => return None,
        })
    }
    fn index(self) -> usize {
        Step::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// Rounds `[llm]` floats for the file (temperature to 2 places).
pub fn rounded(cfg: &LlmConfig) -> LlmConfig {
    LlmConfig {
        temperature: (cfg.temperature * 100.0).round() / 100.0,
        ..cfg.clone()
    }
}

pub struct BrainTab {
    config_path: PathBuf,
    cfg: LlmConfig,
    saved: LlmConfig,
    load_error: Option<String>,
    /// Names the `[chat.server] extra_args` llama-server would refuse (the
    /// start is refused and logged as `ARG_REFUSED`), so nothing is
    /// dropped silently. Re-read on load, save and revert.
    args_notice: Option<String>,
    step: Step,
    // scan
    scan: Option<ScanHandle>,
    scan_status: String,
    report: Option<ScanReport>,
    recs: Vec<Recommendation>,
    selected: Option<usize>,
    manual_path: String,
    new_dir: String,
    browse: Option<Task<Option<PathBuf>>>,
    // modelfile
    mf_path: PathBuf,
    mf: Modelfile,
    mf_system: String,
    mf_template: String,
    mf_params: Vec<(String, String)>,
    mf_dirty: bool,
    mf_note: Option<String>,
    // trials
    ping: Option<Task<Result<ServerHealth, String>>>,
    ping_result: Option<Result<ServerHealth, String>>,
    chat: Option<Task<Result<String, String>>>,
    chat_result: Option<Result<String, String>>,
    create: Option<Task<Result<String, String>>>,
    create_result: Option<Result<String, String>>,
    server: Option<std::process::Child>,
    server_note: Option<String>,
    /// A9: the exact llama-server launch waiting for the blood-seal card
    /// after "▶ Start llama-server" was clicked (nothing runs before YES).
    pending_start: Option<launch::LaunchCommand>,
    /// True when the pending start replaces this tab's running llama-server
    /// (download finished with auto-start, or a profile save while it runs).
    /// The old server is stopped only after YES, never before the card.
    pending_start_replaces: bool,
    /// A start asked for while a card is already open. It never replaces
    /// the open card; it gets its own card after the open one is answered.
    queued_start: Option<(launch::LaunchCommand, bool)>,
    /// Visible note about a queued (or not queued) start request.
    start_queue_note: Option<String>,
    // one-click model download (the only internet access; on click only)
    dl: Option<DownloadJob>,
    dl_note: Option<Result<String, String>>,
    /// Start llama-server on the new model when the download finishes.
    dl_autostart: bool,
    /// The active model profile editor (`active.modelfile`).
    editor: ModelfileEditor,
}

/// A running one-click download.
struct DownloadJob {
    model: CatalogModel,
    ctl: DownloadControl,
    progress: std::sync::Arc<std::sync::Mutex<Progress>>,
    task: Task<Result<PathBuf, String>>,
}

fn params_of(m: &Modelfile) -> Vec<(String, String)> {
    m.instructions
        .iter()
        .filter_map(|i| match i {
            Instruction::Parameter { key, value } => Some((key.clone(), value.clone())),
            _ => None,
        })
        .collect()
}

/// The notice for refused `[chat.server] extra_args` in the config file
/// at `path` (`None` when every arg passes or the file can't be read).
fn extra_args_notice(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    lillith_setup::extra_args::notice(&lillith_setup::extra_args::from_config_toml(&text))
}

fn gb(b: u64) -> String {
    format!("{:.1} GB", b as f64 / 1e9)
}

impl BrainTab {
    pub fn new(config_path: &Path) -> Self {
        let (cfg, load_error) = match llm::load(config_path) {
            Ok(c) => (c, None),
            Err(e) => (LlmConfig::default(), Some(e.to_string())),
        };
        let mf_path = if cfg.modelfile_path.trim().is_empty() {
            paths::default_modelfile_path().unwrap_or_else(|| PathBuf::from("Modelfile.lily"))
        } else {
            paths::expand_tilde(&cfg.modelfile_path)
        };
        let (mf, mf_note) = match Modelfile::from_file(&mf_path) {
            Ok(Ok(m)) => (m, None),
            Ok(Err(e)) => (
                Self::default_modelfile(&cfg),
                Some(format!(
                    "{}: {e} — showing Lily's default",
                    mf_path.display()
                )),
            ),
            Err(_) => (Self::default_modelfile(&cfg), None),
        };
        let mut t = Self {
            config_path: config_path.to_path_buf(),
            saved: cfg.clone(),
            cfg,
            load_error,
            args_notice: extra_args_notice(config_path),
            step: Step::Runtime,
            scan: None,
            scan_status: String::new(),
            report: None,
            recs: Vec::new(),
            selected: None,
            manual_path: String::new(),
            new_dir: String::new(),
            browse: None,
            mf_path,
            mf_system: String::new(),
            mf_template: String::new(),
            mf_params: Vec::new(),
            mf: Modelfile {
                instructions: Vec::new(),
            },
            mf_dirty: false,
            mf_note,
            ping: None,
            ping_result: None,
            chat: None,
            chat_result: None,
            create: None,
            create_result: None,
            server: None,
            server_note: None,
            pending_start: None,
            pending_start_replaces: false,
            queued_start: None,
            start_queue_note: None,
            dl: None,
            dl_note: None,
            dl_autostart: true,
            editor: ModelfileEditor::load(
                lillith_setup::modelfile_editor::active_modelfile_path(),
                "",
            ),
        };
        if t.editor.profile.gguf.is_empty() && !t.cfg.gguf_path.is_empty() {
            let g = t.cfg.gguf_path.clone();
            t.editor.set_model(&g);
        }
        t.set_modelfile(mf, false);
        t.manual_path = t.cfg.gguf_path.clone();
        t.start_scan();
        t
    }

    fn default_modelfile(cfg: &LlmConfig) -> Modelfile {
        let p = LilyParams {
            template: ChatTemplate::from_name(&cfg.chat_template).unwrap_or(ChatTemplate::ChatMl),
            temperature: cfg.temperature,
            num_ctx: cfg.ctx_size,
            num_thread: cfg.threads,
            system_prompt: if cfg.system_prompt.trim().is_empty() {
                LILY_SYSTEM_PROMPT.into()
            } else {
                cfg.system_prompt.clone()
            },
            ..LilyParams::default()
        };
        let from = if cfg.gguf_path.is_empty() {
            "./model.gguf"
        } else {
            &cfg.gguf_path
        };
        lily_modelfile(from, &p)
    }

    fn set_modelfile(&mut self, m: Modelfile, dirty: bool) {
        self.mf_system = m.system().unwrap_or("").to_string();
        self.mf_template = m.template().unwrap_or("").to_string();
        self.mf_params = params_of(&m);
        self.mf = m;
        self.mf_dirty = dirty;
    }

    /// The Modelfile as edited.
    pub fn composed_modelfile(&self) -> Modelfile {
        let mut m = self.mf.clone();
        if !self.cfg.gguf_path.trim().is_empty() {
            m.set_from(self.cfg.gguf_path.trim());
        }
        m.set_system(self.mf_system.clone());
        if !self.mf_template.trim().is_empty() {
            m.set_template(self.mf_template.clone());
        }
        for (k, _) in params_of(&self.mf) {
            m.remove_param(&k);
        }
        let mut keys: Vec<String> = Vec::new();
        for (k, _) in &self.mf_params {
            let k = k.trim().to_ascii_lowercase();
            if !k.is_empty() && !keys.contains(&k) {
                keys.push(k);
            }
        }
        for k in keys {
            let vals: Vec<&str> = self
                .mf_params
                .iter()
                .filter(|(kk, _)| kk.trim().eq_ignore_ascii_case(&k))
                .map(|(_, v)| v.trim())
                .collect();
            m.set_param_values(&k, &vals);
        }
        m
    }

    fn sync_params_from_cfg(&mut self) {
        let t = format!("{}", (self.cfg.temperature * 100.0).round() / 100.0);
        let c = self.cfg.ctx_size.to_string();
        for (k, v) in &mut self.mf_params {
            match k.as_str() {
                "temperature" if *v != t => {
                    *v = t.clone();
                    self.mf_dirty = true;
                }
                "num_ctx" if *v != c => {
                    *v = c.clone();
                    self.mf_dirty = true;
                }
                _ => {}
            }
        }
    }

    fn scan_options(&self) -> ScanOptions {
        let mut o = ScanOptions::default();
        // Where the one-click download saves (`~/AI/models` is already in
        // the default list; on Windows `%LOCALAPPDATA%\Lillith\models`).
        for d in [
            download::models_download_dir(),
            download::windows_models_dir(),
        ]
        .into_iter()
        .flatten()
        {
            if !o.dirs.contains(&d) {
                o.dirs.push(d);
            }
        }
        for p in &self.cfg.scan_paths {
            let p = paths::expand_tilde(p);
            if !o.dirs.contains(&p) {
                o.dirs.insert(0, p);
            }
        }
        o
    }

    fn start_scan(&mut self) {
        if let Some(h) = &self.scan {
            h.cancel();
        }
        self.scan = Some(scan::spawn_scan(self.scan_options()));
        self.scan_status = "scanning…".into();
    }

    /// Starts the one-click download of `m` into
    /// [`download::models_download_dir`] (only ever called from a click).
    fn start_download(&mut self, ctx: &egui::Context, m: CatalogModel) {
        if self.dl.is_some() {
            return;
        }
        let Some(dir) = download::models_download_dir() else {
            self.dl_note = Some(Err("no home folder to save the model in".into()));
            return;
        };
        let job = download::Job::for_model(&m, &dir);
        // The Modelfile editor pops up so the persona and sampling can be
        // worked on while the model downloads.
        self.editor.set_model(&job.dest.display().to_string());
        self.editor.note = None;
        self.editor.open = true;
        let ctl = DownloadControl::new();
        let progress = std::sync::Arc::new(std::sync::Mutex::new(Progress {
            phase: download::Phase::Starting,
            done: job.resume_offset(),
            total: m.size,
            bytes_per_sec: 0,
        }));
        let (ctl2, prog2, ctx2) = (ctl.clone(), progress.clone(), ctx.clone());
        let task = Task::spawn(ctx, "gguf-download", move || {
            download::download(
                &job,
                &download::DownloadOptions::default(),
                &ctl2,
                &mut |p| {
                    if let Ok(mut g) = prog2.lock() {
                        *g = p.clone();
                    }
                    ctx2.request_repaint();
                },
            )
            .map_err(|e| e.to_string())
        });
        self.dl_note = None;
        self.dl = Some(DownloadJob {
            model: m,
            ctl,
            progress,
            task,
        });
    }

    /// A finished download: make it the active model, save, and (if
    /// ticked) start llama-server on it, loopback only.
    fn finish_download(&mut self, m: &CatalogModel, path: &Path, shared: &mut Shared) {
        match ModelInfo::from_path(path, scan::ModelSource::File) {
            Ok(info) => {
                self.cfg.backend = Backend::LlamaServer;
                self.apply_model(&info);
                // The downloaded model + the edited Modelfile become the
                // active profile (loaded again on every start).
                self.editor.set_model(&path.display().to_string());
                match self.editor.write() {
                    Ok(mf) => self.editor.profile.apply_to_llm(&mut self.cfg, &mf),
                    Err(e) => {
                        self.editor.open = true;
                        self.editor.note = Some(Err(format!("Modelfile not saved: {e}")));
                    }
                }
                match SettingsTab::save(self, shared) {
                    Ok(()) => {
                        self.dl_note = Some(Ok(format!(
                            "{} downloaded and checked (sha256) → {}; it is now Lily's model",
                            m.name,
                            path.display()
                        )));
                        if self.dl_autostart {
                            // Consent: the card shows the exact start command.
                            // A running server is stopped only after YES.
                            let replaces = self.server.is_some();
                            self.ask_start_llama_server(replaces);
                        }
                    }
                    Err(e) => {
                        self.dl_note = Some(Err(format!(
                            "downloaded to {}, but saving the config failed: {e}",
                            path.display()
                        )))
                    }
                }
                self.start_scan();
            }
            Err(e) => self.dl_note = Some(Err(format!("{}: {e}", path.display()))),
        }
    }

    /// Starts llama-server for the current config (127.0.0.1 only, the same
    /// audited, window-tied launch as the "Start llama-server" button).
    /// Kept for callers that have already shown the exact command; the
    /// button, the finished download and the profile-save restart now ask
    /// on the blood-seal card first.
    #[allow(dead_code)]
    fn start_llama_server(&mut self) {
        match launch::llama_server_command(&self.cfg, None) {
            Ok(c) => {
                audit_settings_start(lillith_core::config::audit_log_path(), &c);
                self.start_llama_server_with(&c);
            }
            Err(e) => self.server_note = Some(format!("couldn't start: {e}")),
        }
    }

    /// Ask on the blood-seal card before a llama-server start that follows
    /// another action (a finished download, or a profile save while the
    /// server runs). The exact start command is on the card. `replaces`
    /// stops this tab's running server only after YES.
    fn ask_start_llama_server(&mut self, replaces: bool) {
        match launch::llama_server_command(&self.cfg, None) {
            Ok(c) => self.request_start(c, replaces),
            Err(e) => self.server_note = Some(format!("couldn't start: {e}")),
        }
    }

    /// Puts `c` on the blood-seal card. An open card is never replaced: a
    /// different request waits in `queued_start` and gets its own card
    /// after the open one is answered (a third one is dropped with a note).
    fn request_start(&mut self, c: launch::LaunchCommand, replaces: bool) {
        match &self.pending_start {
            None => {
                self.pending_start = Some(c);
                self.pending_start_replaces = replaces;
                self.server_note =
                    Some("llama-server waits for the card that shows its exact command".into());
            }
            Some(open) if *open == c && self.pending_start_replaces == replaces => {}
            Some(_) => {
                if self.queued_start.is_none() {
                    self.queued_start = Some((c, replaces));
                    self.start_queue_note = Some(
                        "another llama-server start was asked for while this card is open; it gets its own card after you answer this one".into(),
                    );
                } else {
                    self.start_queue_note = Some(
                        "another llama-server start was not queued: one is already waiting for its own card".into(),
                    );
                }
            }
        }
    }

    /// After a card is answered and its start has run: the queued start (if
    /// any) becomes the next card. Whether it replaces a server is decided
    /// now, because the card before it may have just started one.
    fn promote_queued_start(&mut self) {
        if self.pending_start.is_none() {
            if let Some((c, _)) = self.queued_start.take() {
                self.pending_start = Some(c);
                self.pending_start_replaces = self.server.is_some();
                self.start_queue_note = None;
            }
        }
    }

    /// The card's answer for the command `c` it showed. YES returns the
    /// exact command to start (the caller starts it, then promotes the
    /// queued start); NO drops it. Both answers are written to the audit log.
    fn answer_start_card(
        &mut self,
        c: &launch::LaunchCommand,
        yes: bool,
    ) -> Option<launch::LaunchCommand> {
        #[cfg(test)]
        let log = tests::audit_log_for_test().or_else(lillith_core::config::audit_log_path);
        #[cfg(not(test))]
        let log = lillith_core::config::audit_log_path();
        let replaces = self.pending_start_replaces;
        self.pending_start = None;
        self.pending_start_replaces = false;
        if yes {
            audit_start_card(log.clone(), "approved", c);
            if replaces {
                if let Some(mut old) = self.server.take() {
                    let _ = old.kill();
                    let _ = old.wait();
                }
            }
            Some(c.clone())
        } else {
            audit_start_card(log, "declined", c);
            self.server_note = Some("not started (card declined)".into());
            None
        }
    }

    /// A9: the blood-seal card for a pending llama-server start (the
    /// "▶ Start llama-server" click, a finished download, a profile-save
    /// restart). Shows the exact command (the same line as the
    /// LAUNCH_COMMAND block, with hidden characters written out); YES (a
    /// real click, never the keyboard) starts it, NO / Esc drops it. Drawn
    /// from `tick`, so it also shows when another tab is open. The popup
    /// id comes from the exact command and the replaces flag, so a press
    /// on one card never counts for another. Both answers are audited.
    fn start_card(&mut self, ctx: &egui::Context) {
        let Some(c) = self.pending_start.clone() else {
            return;
        };
        let replaces = self.pending_start_replaces;
        let exact = format!("$ {}", c.to_display_string());
        let answer = match lillith_theme::egui_blood_seal::blood_seal_popup(
            ctx,
            egui::Id::new(("brain-start-llama-server-seal", &exact, replaces)),
            lillith_theme::egui_blood_seal::LOCKDOWN_TITLE,
            if replaces {
                "Start llama-server for Lily's local brain (127.0.0.1 only). Signing stops the llama-server this window already runs. Nothing changes until you sign."
            } else {
                "Start llama-server for Lily's local brain (127.0.0.1 only). Nothing runs until you sign."
            },
            Some("EXACT COMMAND — runs only after SIGN IN BLOOD"),
            &exact,
            false,
        ) {
            Some(lillith_theme::egui_contract::ContractChoice::Yes) => Some(true),
            Some(lillith_theme::egui_contract::ContractChoice::No) => Some(false),
            _ => None,
        };
        if let Some(yes) = answer {
            if let Some(approved) = self.answer_start_card(&c, yes) {
                self.start_llama_server_with(&approved);
            }
            self.promote_queued_start();
        }
    }

    fn start_llama_server_with(&mut self, c: &launch::LaunchCommand) {
        // Not audited here: a card's answer is logged in
        // `answer_start_card`, a card-less start in `start_llama_server`.
        let mut cmd = c.to_command();
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        // Tied to this window (dies with it, crash included) and killed by
        // a stop (Ctrl-C / Stop all / kill switch, from any Lillith
        // process): gaps S-3 / S-4.
        match lillith_core::access::owned::spawn_tied(cmd, true) {
            Ok(child) => {
                self.server_note = Some(format!(
                    "started (pid {}) — model load can take a minute",
                    child.id()
                ));
                self.server = Some(child);
            }
            Err(e) => self.server_note = Some(format!("couldn't start: {e}")),
        }
    }

    /// The editor's Save: write `active.modelfile`, point `[llm]` /
    /// `[chat]` at it, save, and restart this tab's llama-server if it is
    /// running (a running chat picks the sampling + persona up by itself).
    fn save_profile(&mut self, shared: &mut Shared) {
        let path = match self.editor.write() {
            Ok(p) => p,
            Err(e) => {
                self.editor.note = Some(Err(e));
                return;
            }
        };
        let model_ready = Path::new(self.editor.profile.gguf.trim()).is_file();
        if !model_ready {
            self.editor.note = Some(Ok(format!(
                "saved → {}; it becomes active when the model is on disk",
                path.display()
            )));
            return;
        }
        self.editor.profile.apply_to_llm(&mut self.cfg, &path);
        self.manual_path = self.cfg.gguf_path.clone();
        if let Err(e) = SettingsTab::save(self, shared) {
            self.editor.note = Some(Err(format!("Modelfile saved, config not: {e}")));
            return;
        }
        let running = self
            .server
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)));
        if running {
            // Consent: the card shows the exact restart command. The running
            // server keeps going until YES.
            self.ask_start_llama_server(true);
        }
        self.editor.note = Some(Ok(if running {
            "saved and active · llama-server restarts with it after you sign the card".into()
        } else {
            "saved and active (used on every start)".into()
        }));
    }

    /// GET_A_MODEL: one-click download, or "I already have one".
    fn download_ui(&mut self, ui: &mut egui::Ui, _shared: &mut Shared) {
        let dir = download::models_download_dir();
        let sub = dir
            .as_ref()
            .map(|d| format!("one click · saved to {}", d.display()))
            .unwrap_or_else(|| "one click".into());
        chrome::section(ui, "GET_A_MODEL", Some(&sub), |ui| {
            if let Some(job) = &self.dl {
                let p = job.progress.lock().map(|g| g.clone()).ok();
                ui.label(
                    RichText::new(format!("↓ {}", job.model.name))
                        .strong()
                        .color(c32(pal::TEXT)),
                );
                if let Some(p) = &p {
                    ui.add(egui::ProgressBar::new(p.fraction()).text(p.describe()));
                }
                ui.horizontal(|ui| {
                    if job.ctl.is_paused() {
                        if chrome::stone_button(ui, "▶ Resume").clicked() {
                            job.ctl.resume();
                        }
                    } else if chrome::stone_button(ui, "‖ Pause").clicked() {
                        job.ctl.pause();
                    }
                    if chrome::stone_button(ui, "✕ Cancel").clicked() {
                        job.ctl.cancel();
                    }
                    chrome::hint(
                        ui,
                        "closing the window keeps what arrived; Download again resumes",
                    );
                });
            } else {
                let ram = scan::total_ram_bytes();
                let mut clicked = None;
                // Slower CPU-only PCs: the 3B; otherwise the abliterated 8B.
                let recommended = catalog::recommended();
                let mut models: Vec<CatalogModel> = vec![recommended];
                models.extend(catalog::CATALOG.into_iter().filter(|m| *m != recommended));
                for m in models {
                    let on_disk = dir
                        .as_ref()
                        .map(|d| download::Job::for_model(&m, d).resume_offset())
                        .unwrap_or(0);
                    let label = if on_disk > 0 {
                        format!(
                            "↓ Resume {} · {} ({:.0}% on disk)",
                            m.name,
                            m.size_label(),
                            on_disk as f64 * 100.0 / m.size as f64
                        )
                    } else {
                        format!("↓ Download {} · {}", m.name, m.size_label())
                    };
                    ui.horizontal_wrapped(|ui| {
                        if chrome::stone_button(ui, &label).clicked() {
                            clicked = Some(m);
                        }
                        let mut why = m.blurb.to_string();
                        if m == recommended {
                            why = format!("recommended for this computer · {why}");
                        }
                        if !lillith_setup::pick::fits(m.size, ram) {
                            why.push_str(" · may not fit this computer's RAM");
                        }
                        chrome::hint(ui, &why);
                    });
                }
                ui.checkbox(
                    &mut self.dl_autostart,
                    "when done: make it Lily's model and start llama-server (127.0.0.1:8080) after you approve the card that shows the exact command",
                );
                if let Some(m) = clicked {
                    self.start_download(ui.ctx(), m);
                }
            }
            chrome::hint(
                ui,
                "Pinned Dolphin GGUF from huggingface.co, sha256-checked. Anonymous: no account, \
                 token, cookies or telemetry, and nothing is fetched until you click. Chat itself \
                 never leaves this computer.",
            );
            chrome::hint(
                ui,
                "I already have one: Browse… or ⟳ Rescan below (bundle/models, ~/AI/models, \
                 ~/models, ~/.biotekengine/models, …).",
            );
            if chrome::stone_button(ui, "✎ Edit Modelfile (persona + sampling)").clicked() {
                self.editor.open = true;
            }
            match &self.dl_note {
                Some(Ok(n)) => {
                    ui.label(RichText::new(format!("✔ {n}")).small().color(c32(pal::OK)));
                }
                Some(Err(e)) => {
                    ui.label(
                        RichText::new(format!("⚠ {e}"))
                            .small()
                            .color(c32(pal::BLOOD_SHEEN)),
                    );
                }
                None => {}
            }
        });
    }

    fn pick_model(&mut self, i: usize) {
        let Some(m) = self.report.as_ref().and_then(|r| r.models.get(i)).cloned() else {
            return;
        };
        self.selected = Some(i);
        self.apply_model(&m);
    }

    fn apply_model(&mut self, m: &ModelInfo) {
        let base = wizard::config_for_model(m, self.cfg.backend);
        self.cfg.gguf_path = base.gguf_path;
        self.cfg.ctx_size = base.ctx_size;
        self.cfg.chat_template = base.chat_template;
        self.manual_path = self.cfg.gguf_path.clone();
        let fresh = wizard::modelfile_for(m, &self.cfg);
        let keep_system = self.mf_dirty && !self.mf_system.trim().is_empty();
        let sys = self.mf_system.clone();
        self.set_modelfile(fresh, true);
        if keep_system {
            self.mf_system = sys;
        }
    }

    fn ctx_validate(&self) -> ValidateCtx {
        let model_ctx = self
            .selected
            .and_then(|i| self.report.as_ref()?.models.get(i)?.context_length);
        ValidateCtx::new()
            .with_backend(self.cfg.backend)
            .with_model_ctx(model_ctx)
    }

    fn check(&self, key: &str, value: &str) -> Result<(), String> {
        validate::field(key, value, &self.ctx_validate()).map_err(|e| e.message)
    }

    fn step_done(&self, s: Step, shared: &Shared) -> bool {
        match s {
            Step::Avatar => true,
            Step::Runtime => shared
                .runtime
                .as_ref()
                .is_some_and(|r| match self.cfg.backend {
                    Backend::LlamaServer => {
                        r.llama_server.is_some() || r.llama_server_api.reachable
                    }
                    Backend::Ollama => r.ollama.is_some() || r.ollama_api.reachable,
                }),
            Step::PickModel => !self.cfg.gguf_path.trim().is_empty(),
            Step::Persona => self.mf_path.exists() && !self.mf_dirty,
            Step::TestSave => matches!(&self.ping_result, Some(Ok(h)) if h.ready),
            Step::Offline => true,
            Step::QuantumSec => true,
        }
    }

    // ------------------------------------------------------------------
    // drawing
    // ------------------------------------------------------------------

    fn steps_row(&mut self, ui: &mut egui::Ui, shared: &Shared) {
        let avail = ui.available_width();
        let compact = avail < 700.0;
        let (r, _) = ui.allocate_exact_size(vec2(avail, 40.0), Sense::hover());
        let n = Step::ALL.len() as f32;
        let gap = 18.0;
        let w = (r.width() - gap * (n - 1.0)) / n;
        let p = ui.painter().clone();
        for (i, s) in Step::ALL.iter().enumerate() {
            let x0 = r.left() + i as f32 * (w + gap);
            let rect = egui::Rect::from_min_size(pos2(x0, r.top() + 4.0), vec2(w, 32.0));
            let resp = ui
                .interact(rect, ui.id().with(("step", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let cur = *s == self.step;
            let done = self.step_done(*s, shared);
            let hover = ui.ctx().animate_bool(resp.id, resp.hovered());
            let poly =
                geom::chamfer_rect([rect.left(), rect.top(), rect.right(), rect.bottom()], 8.0);
            th::fill_convex(
                &p,
                &poly,
                c32(if cur {
                    Rgba::hex(0x2a0510)
                } else {
                    Rgba::hex(0x0f070a)
                }),
            );
            if cur {
                th::knife_highlight(&p, rect.shrink2(vec2(3.0, 4.0)), 1.0);
                th::neon_line(&p, &poly, th::accent().base, 1.2, 4.0, true);
            } else {
                th::knife_highlight(&p, rect.shrink2(vec2(3.0, 4.0)), hover * 0.5);
                p.add(egui::Shape::closed_line(
                    poly.iter().map(|q| pos2(q[0], q[1])).collect(),
                    egui::Stroke::new(1.0, c32(pal::IRON_HI)),
                ));
            }
            // number / check medallion
            let mc = pos2(rect.left() + 17.0, rect.center().y);
            let mcol = if cur {
                th::accent().base
            } else if done {
                pal::OK
            } else {
                pal::IRON_EDGE
            };
            let dia = [
                [mc.x, mc.y - 10.0],
                [mc.x + 10.0, mc.y],
                [mc.x, mc.y + 10.0],
                [mc.x - 10.0, mc.y],
            ];
            th::fill_convex(&p, &dia, c32(Rgba::hex(0x0a0306)));
            th::neon_line(
                &p,
                &dia,
                mcol,
                1.2,
                if cur || done { 3.0 } else { 0.5 },
                true,
            );
            let mark = if done && !cur {
                "✔".to_string()
            } else {
                (i + 1).to_string()
            };
            p.text(
                mc,
                Align2::CENTER_CENTER,
                mark,
                th::bold_font(12.0),
                c32(mcol),
            );
            if !compact || cur {
                let label = if compact {
                    s.label().split(' ').next().unwrap_or("")
                } else {
                    s.label()
                };
                p.text(
                    pos2(rect.left() + 33.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    th::bold_font(14.0),
                    c32(if cur {
                        Rgba::hex(0xffffff)
                    } else {
                        pal::TEXT_DIM
                    }),
                );
            }
            if i + 1 < Step::ALL.len() {
                p.text(
                    pos2(rect.right() + gap * 0.5, rect.center().y),
                    Align2::CENTER_CENTER,
                    "›",
                    th::carved_font(18.0),
                    c32(pal::BLOOD_NEON),
                );
            }
            if resp.clicked() {
                self.step = *s;
            }
        }
    }

    fn runtime_ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let wide = ui.available_width() > 760.0;
        let left = |ui: &mut egui::Ui, this: &mut Self, shared: &mut Shared| {
            chrome::section(ui, "RUNTIME_DETECT", Some("loopback probes"), |ui| {
                match &shared.runtime {
                    None => {
                        chrome::label_os(ui, "PROBING THE VOID…", pal::WARN);
                    }
                    Some(r) => {
                        let bin = |ui: &mut egui::Ui, name: &str, b: &Option<lillith_setup::detect::BinaryInfo>| {
                            chrome::row(ui, name, |ui| match b {
                                Some(b) => {
                                    chrome::chip(ui, "FOUND", pal::OK, true);
                                    ui.label(RichText::new(format!("{}  {}", b.path.display(), b.version.clone().unwrap_or_default())).monospace().size(11.5).color(c32(pal::TEXT_DIM)));
                                }
                                None => {
                                    chrome::chip(ui, "NOT FOUND", pal::TEXT_MUTE, false);
                                }
                            });
                        };
                        bin(ui, "llama-server", &r.llama_server);
                        bin(ui, "llama-cli", &r.llama_cli);
                        bin(ui, "ollama", &r.ollama);
                        chrome::row(ui, "server api", |ui| {
                            if r.llama_server_api.reachable {
                                chrome::chip(
                                    ui,
                                    &format!("ONLINE {}", r.llama_server_api.url),
                                    pal::OK,
                                    true,
                                );
                            } else {
                                chrome::chip(
                                    ui,
                                    &format!("OFFLINE {}", r.llama_server_api.url),
                                    pal::BLOOD_NEON,
                                    true,
                                );
                            }
                        });
                        chrome::row(ui, "ollama api", |ui| {
                            if r.ollama_api.reachable {
                                chrome::chip(
                                    ui,
                                    &format!("ONLINE · {} models", r.ollama_api.models.len()),
                                    pal::OK,
                                    true,
                                );
                            } else {
                                chrome::chip(ui, "OFFLINE", pal::TEXT_MUTE, true);
                            }
                        });
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let label = if shared.detecting {
                        "probing…"
                    } else {
                        "⟳ Re-detect"
                    };
                    if chrome::stone_button(ui, label).clicked() && !shared.detecting {
                        shared.want_redetect = true;
                    }
                    chrome::hint(
                        ui,
                        "binaries on PATH + llama.cpp dirs; APIs on 127.0.0.1 only",
                    );
                });
            });
            chrome::section(ui, "BACKEND", Some("[llm] backend"), |ui| {
                ui.horizontal(|ui| {
                    for (b, rune) in [(Backend::LlamaServer, 8), (Backend::Ollama, 15)] {
                        if chrome::choice(ui, b.as_str(), this.cfg.backend == b, rune).clicked() {
                            this.cfg.backend = b;
                        }
                    }
                });
                if let Some(s) = shared.runtime.as_ref().and_then(|r| r.suggested_backend()) {
                    chrome::hint(ui, &format!("detected: {} looks ready", s.as_str()));
                }
            });
        };
        let right = |ui: &mut egui::Ui, this: &mut Self| {
            chrome::section(ui, "CONNECTION", Some("loopback only"), |ui| {
                chrome::row(ui, "server_url", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut this.cfg.server_url).desired_width(220.0),
                    )
                });
                let v = this.check("server_url", &this.cfg.server_url);
                ui.horizontal(|ui| {
                    ui.add_space(142.0);
                    chrome::validity(ui, &v, "LOOPBACK ONLY");
                });
                chrome::row(ui, "ollama_host", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut this.cfg.ollama_host).desired_width(220.0),
                    )
                });
                let v = this.check("ollama_host", &this.cfg.ollama_host);
                ui.horizontal(|ui| {
                    ui.add_space(142.0);
                    chrome::validity(ui, &v, "LOOPBACK ONLY");
                });
                chrome::row(ui, "llama_server_bin", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut this.cfg.llama_server_bin)
                            .hint_text("(PATH)")
                            .desired_width(220.0),
                    )
                });
                if !this.cfg.llama_server_bin.trim().is_empty() {
                    let v = this.check("llama_server_bin", &this.cfg.llama_server_bin);
                    if let Err(e) = v {
                        ui.label(
                            RichText::new(format!("⚠ {e}"))
                                .small()
                                .color(c32(pal::BLOOD_SHEEN)),
                        );
                    }
                }
                chrome::row(ui, "threads", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut this.cfg.threads)
                            .range(0..=256)
                            .suffix(" (0 = auto)"),
                    )
                });
            });
        };
        if wide {
            ui.columns(2, |c| {
                left(&mut c[0], self, shared);
                right(&mut c[1], self);
            });
        } else {
            left(ui, self, shared);
            right(ui, self);
        }
    }

    fn model_table(&mut self, ui: &mut egui::Ui) {
        let Some(report) = &self.report else {
            chrome::label_os(ui, &self.scan_status.to_uppercase(), pal::WARN);
            return;
        };
        if report.models.is_empty() {
            ui.label(
                RichText::new("No GGUF models found. Add a scan directory or Browse… to one.")
                    .color(c32(pal::TEXT_DIM)),
            );
            return;
        }
        let tier_of = |i: usize| self.recs.iter().find(|r| r.index == i).map(|r| r.tier);
        let mut order: Vec<usize> = self.recs.iter().map(|r| r.index).collect();
        for i in 0..report.models.len() {
            if !order.contains(&i) {
                order.push(i);
            }
        }
        let w = ui.available_width();
        let cols = [0.0, 0.52, 0.66, 0.80, 0.90];
        let head = ["MODEL", "SIZE", "QUANT", "CTX", "RAM"];
        let (hr, _) = ui.allocate_exact_size(vec2(w, 18.0), Sense::hover());
        for (c, h) in cols.iter().zip(head) {
            ui.painter().text(
                pos2(hr.left() + 22.0 + c * (w - 22.0), hr.center().y),
                Align2::LEFT_CENTER,
                h,
                th::display_font(9.5),
                c32(pal::TEXT_MUTE),
            );
        }
        let mut clicked = None;
        for i in order {
            let m = &report.models[i];
            let (r, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let sel = self.cfg.gguf_path == m.path.display().to_string();
            let hover = ui.ctx().animate_bool(resp.id, resp.hovered());
            let p = ui.painter();
            if sel {
                th::knife_highlight(p, r, 1.0);
            } else {
                th::knife_highlight(p, r, hover * 0.5);
                p.line_segment(
                    [r.left_bottom(), r.right_bottom()],
                    egui::Stroke::new(1.0, c32(pal::BLOOD_DRIED)),
                );
            }
            let (mark, mc) = match tier_of(i) {
                Some(Tier::Recommended) => ("★", pal::OK),
                Some(Tier::Ok) => ("◆", pal::TEXT_DIM),
                Some(Tier::NotRecommended) => ("⚠", pal::WARN),
                None => ("·", pal::TEXT_MUTE),
            };
            p.text(
                pos2(r.left() + 10.0, r.center().y),
                Align2::CENTER_CENTER,
                mark,
                egui::FontId::proportional(13.0),
                c32(mc),
            );
            let tc = if sel { Rgba::hex(0xffffff) } else { pal::TEXT };
            let cell = |k: usize| pos2(r.left() + 22.0 + cols[k] * (w - 22.0), r.center().y);
            let name_w = (cols[1] - cols[0]) * (w - 22.0) - 8.0;
            let name = if m.file_name.is_empty() {
                m.name.clone()
            } else {
                m.file_name.clone()
            };
            let g = p.layout(name, egui::FontId::monospace(12.0), c32(tc), f32::INFINITY);
            let clip = p.with_clip_rect(egui::Rect::from_min_size(
                pos2(cell(0).x, r.top()),
                vec2(name_w, r.height()),
            ));
            clip.galley(pos2(cell(0).x, r.center().y - g.size().y * 0.5), g, c32(tc));
            p.text(
                cell(1),
                Align2::LEFT_CENTER,
                gb(m.size_bytes),
                egui::FontId::monospace(12.0),
                c32(tc),
            );
            let qc = if tier_of(i) == Some(Tier::NotRecommended) {
                pal::WARN
            } else {
                tc
            };
            p.text(
                cell(2),
                Align2::LEFT_CENTER,
                m.quant.clone().unwrap_or_else(|| "?".into()),
                egui::FontId::monospace(12.0),
                c32(qc),
            );
            let ctx = m
                .context_length
                .map(|c| {
                    if c >= 1024 {
                        format!("{}k", c / 1024)
                    } else {
                        c.to_string()
                    }
                })
                .unwrap_or_else(|| "?".into());
            p.text(
                cell(3),
                Align2::LEFT_CENTER,
                ctx,
                egui::FontId::monospace(12.0),
                c32(tc),
            );
            p.text(
                cell(4),
                Align2::LEFT_CENTER,
                gb(m.est_ram_bytes),
                egui::FontId::monospace(12.0),
                c32(tc),
            );
            let tip = self
                .recs
                .iter()
                .find(|r| r.index == i)
                .map(|r| r.reasons.join("\n"))
                .unwrap_or_default();
            let resp = if tip.is_empty() {
                resp
            } else {
                resp.on_hover_text(tip)
            };
            if resp.clicked() {
                clicked = Some(i);
            }
        }
        if let Some(i) = clicked {
            self.pick_model(i);
        }
    }

    fn pick_model_ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let wide = ui.available_width() > 760.0;
        let left = |ui: &mut egui::Ui, this: &mut Self, shared: &mut Shared| {
            this.download_ui(ui, shared);
            let n = this.report.as_ref().map(|r| r.models.len()).unwrap_or(0);
            let ram = scan::total_ram_bytes()
                .map(|b| format!(" · RAM {:.0} GB", b as f64 / 1e9))
                .unwrap_or_default();
            chrome::section(
                ui,
                "GGUF_SCAN_RESULTS",
                Some(&format!("{n} found{ram}")),
                |ui| {
                    this.model_table(ui);
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        let browsing = this.browse.is_some();
                        if chrome::stone_button(
                            ui,
                            if browsing {
                                "… dialog open"
                            } else {
                                "Browse…"
                            },
                        )
                        .clicked()
                            && !browsing
                        {
                            this.browse = browse_gguf(ui.ctx());
                            if this.browse.is_none() {
                                shared.toast(
                                    "no file dialog in this build — type the path below",
                                    pal::WARN,
                                );
                            }
                        }
                        if this.scan.is_some() {
                            if chrome::stone_button(ui, "✕ Cancel scan").clicked() {
                                if let Some(h) = &this.scan {
                                    h.cancel();
                                }
                            }
                        } else if chrome::stone_button(ui, "⟳ Rescan").clicked() {
                            this.start_scan();
                        }
                        chrome::hint(ui, &this.scan_status);
                    });
                    chrome::row(ui, "gguf_path", |ui| {
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut this.manual_path)
                                .hint_text("/path/to/model.gguf")
                                .desired_width(ui.available_width() - 70.0),
                        );
                        if (chrome::stone_button(ui, "Use").clicked()
                            || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                            && !this.manual_path.trim().is_empty()
                        {
                            let p = paths::expand_tilde(this.manual_path.trim());
                            match ModelInfo::from_path(&p, scan::ModelSource::File) {
                                Ok(m) => this.apply_model(&m),
                                Err(e) => {
                                    shared.toast(format!("{}: {e}", p.display()), pal::BLOOD_SHEEN)
                                }
                            }
                        }
                    });
                    let v = this.check("gguf_path", &this.cfg.gguf_path);
                    if let Err(e) = v {
                        ui.label(
                            RichText::new(format!("⚠ {e}"))
                                .small()
                                .color(c32(pal::BLOOD_SHEEN)),
                        );
                    }
                },
            );
            if let Some(i) = this.selected {
                if let Some(rec) = this.recs.iter().find(|r| r.index == i) {
                    chrome::section(ui, "AUGURY", Some("why this model"), |ui| {
                        for r in &rec.reasons {
                            ui.label(
                                RichText::new(format!("† {r}"))
                                    .small()
                                    .color(c32(pal::TEXT_DIM)),
                            );
                        }
                    });
                }
            }
        };
        let right = |ui: &mut egui::Ui, this: &mut Self| {
            chrome::section(ui, "SAMPLING · CONTEXT", Some("[llm]"), |ui| {
                chrome::row(ui, "temperature", |ui| {
                    ui.spacing_mut().slider_width =
                        (ui.available_width() - 64.0).clamp(80.0, 220.0);
                    if ui
                        .add(
                            egui::Slider::new(&mut this.cfg.temperature, 0.0..=2.0)
                                .fixed_decimals(2)
                                .step_by(0.01),
                        )
                        .changed()
                    {
                        this.cfg.temperature = (this.cfg.temperature * 100.0).round() / 100.0;
                        this.sync_params_from_cfg();
                    }
                });
                chrome::row(ui, "ctx_size", |ui| {
                    if ui
                        .add(
                            egui::DragValue::new(&mut this.cfg.ctx_size)
                                .range(256..=131072)
                                .speed(64)
                                .suffix(" tokens"),
                        )
                        .changed()
                    {
                        this.sync_params_from_cfg();
                    }
                });
                if let Err(e) = this.check("ctx_size", &this.cfg.ctx_size.to_string()) {
                    ui.label(
                        RichText::new(format!("⚠ {e}"))
                            .small()
                            .color(c32(pal::BLOOD_SHEEN)),
                    );
                }
                chrome::row(ui, "chat_template", |ui| {
                    egui::ComboBox::from_id_salt("chat_template")
                        .selected_text(this.cfg.chat_template.clone())
                        .show_ui(ui, |ui| {
                            for t in ChatTemplate::ALL {
                                let n = t.llama_server_name();
                                if ui
                                    .selectable_label(this.cfg.chat_template == n, n)
                                    .clicked()
                                {
                                    this.cfg.chat_template = n.into();
                                }
                            }
                        });
                });
            });
            chrome::section(ui, "SCAN_DIRECTORIES", Some("[llm] scan_paths"), |ui| {
                let mut remove = None;
                for (i, d) in this.cfg.scan_paths.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(d)
                                .monospace()
                                .size(12.0)
                                .color(c32(pal::TEXT)),
                        );
                        if ui.small_button("✕").on_hover_text("remove").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    this.cfg.scan_paths.remove(i);
                }
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut this.new_dir)
                            .hint_text("~/models")
                            .desired_width(ui.available_width() - 70.0),
                    );
                    if chrome::stone_button(ui, "+ add").clicked()
                        && !this.new_dir.trim().is_empty()
                    {
                        this.cfg.scan_paths.push(this.new_dir.trim().to_string());
                        this.new_dir.clear();
                        this.start_scan();
                    }
                });
                if let Some(r) = &this.report {
                    let found: Vec<String> = r
                        .dirs
                        .iter()
                        .filter(|d| d.exists)
                        .map(|d| format!("{} ({})", d.path.display(), d.models_found))
                        .collect();
                    chrome::hint(
                        ui,
                        &format!(
                            "also searched: {}",
                            if found.is_empty() {
                                "defaults (none exist)".into()
                            } else {
                                found.join(", ")
                            }
                        ),
                    );
                }
            });
        };
        if wide {
            let total = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(total * 0.6 - 4.0);
                    left(ui, self, shared);
                });
                ui.vertical(|ui| {
                    ui.set_width(total * 0.4 - 8.0);
                    right(ui, self);
                });
            });
        } else {
            left(ui, self, shared);
            right(ui, self);
        }
    }

    fn persona_ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let from = if self.cfg.gguf_path.is_empty() {
            self.mf.from().unwrap_or("?").to_string()
        } else {
            self.cfg.gguf_path.clone()
        };
        let short = Path::new(&from)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or(from.clone());
        chrome::section(
            ui,
            "MODELFILE · SYSTEM",
            Some(&format!("FROM {short}")),
            |ui| {
                if let Some(n) = &self.mf_note {
                    ui.label(RichText::new(n).small().color(c32(pal::WARN)));
                }
                let r = ui.add(
                    egui::TextEdit::multiline(&mut self.mf_system)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY),
                );
                if r.changed() {
                    self.mf_dirty = true;
                }
                ui.horizontal(|ui| {
                    if chrome::stone_button(ui, "↺ Lily default persona").clicked() {
                        self.mf_system = LILY_SYSTEM_PROMPT.into();
                        self.mf_dirty = true;
                    }
                    if chrome::stone_button(ui, "✎ Active Modelfile (llama-server)").clicked() {
                        self.editor.open = true;
                    }
                    chrome::hint(ui, &format!("→ {}", self.mf_path.display()));
                });
            },
        );
        let wide = ui.available_width() > 760.0;
        let params = |ui: &mut egui::Ui, this: &mut Self| {
            chrome::section(ui, "PARAMETER", Some("stop may repeat"), |ui| {
                let mut remove = None;
                egui::Grid::new("mf_params")
                    .num_columns(3)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        for (i, (k, v)) in this.mf_params.iter_mut().enumerate() {
                            if ui
                                .add(
                                    egui::TextEdit::singleline(k)
                                        .desired_width(110.0)
                                        .font(egui::TextStyle::Monospace),
                                )
                                .changed()
                            {
                                this.mf_dirty = true;
                            }
                            if ui
                                .add(
                                    egui::TextEdit::singleline(v)
                                        .desired_width(140.0)
                                        .font(egui::TextStyle::Monospace),
                                )
                                .changed()
                            {
                                this.mf_dirty = true;
                            }
                            if ui.small_button("✕").clicked() {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                if let Some(i) = remove {
                    this.mf_params.remove(i);
                    this.mf_dirty = true;
                }
                if chrome::stone_button(ui, "+ parameter").clicked() {
                    this.mf_params.push(("stop".into(), String::new()));
                    this.mf_dirty = true;
                }
            });
        };
        let template = |ui: &mut egui::Ui, this: &mut Self| {
            chrome::section(
                ui,
                "TEMPLATE",
                Some(&this.cfg.chat_template.clone()),
                |ui| {
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut this.mf_template)
                                .code_editor()
                                .desired_rows(7)
                                .desired_width(f32::INFINITY),
                        )
                        .changed()
                    {
                        this.mf_dirty = true;
                    }
                },
            );
        };
        if wide {
            ui.columns(2, |c| {
                params(&mut c[0], self);
                template(&mut c[1], self);
            });
        } else {
            params(ui, self);
            template(ui, self);
        }
        let has_ollama = shared.runtime.as_ref().is_some_and(|r| r.ollama.is_some());
        chrome::section(
            ui,
            "OLLAMA",
            Some(if has_ollama { "found" } else { "not installed" }),
            |ui| {
                chrome::row(ui, "ollama_model", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cfg.ollama_model).desired_width(160.0),
                    )
                });
                if let Err(e) = self.check("ollama_model", &self.cfg.ollama_model) {
                    ui.label(
                        RichText::new(format!("⚠ {e}"))
                            .small()
                            .color(c32(pal::BLOOD_SHEEN)),
                    );
                }
                if has_ollama {
                    ui.horizontal(|ui| {
                        let busy = self.create.is_some();
                        let label = if busy {
                            "creating…".to_string()
                        } else {
                            format!("ollama create {}", self.cfg.ollama_model)
                        };
                        if chrome::stone_button(ui, &label).clicked() && !busy {
                            self.run_ollama_create(ui.ctx(), shared);
                        }
                        chrome::hint(
                            ui,
                            "writes the Modelfile first; local FROM only, nothing is downloaded",
                        );
                    });
                    if let Some(r) = &self.create_result {
                        let (t, c) = match r {
                            Ok(o) => (o.as_str(), pal::OK),
                            Err(e) => (e.as_str(), pal::BLOOD_SHEEN),
                        };
                        ui.label(RichText::new(t).monospace().size(11.0).color(c32(c)));
                    }
                } else {
                    chrome::hint(
                        ui,
                        "Install ollama to build a named model; llama-server works without it.",
                    );
                }
            },
        );
    }

    fn write_modelfile(&mut self) -> Result<(), String> {
        let text = self.composed_modelfile().render();
        if let Some(d) = self.mf_path.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        std::fs::write(&self.mf_path, text)
            .map_err(|e| format!("{}: {e}", self.mf_path.display()))?;
        self.mf = self.composed_modelfile();
        self.mf_dirty = false;
        Ok(())
    }

    fn run_ollama_create(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if let Err(e) = self.write_modelfile() {
            self.create_result = Some(Err(e));
            return;
        }
        let Some(bin) = shared
            .runtime
            .as_ref()
            .and_then(|r| r.ollama.as_ref())
            .map(|b| b.path.clone())
        else {
            return;
        };
        let (name, path, cfg) = (
            self.cfg.ollama_model.clone(),
            self.mf_path.clone(),
            rounded(&self.cfg),
        );
        self.create_result = None;
        let audit = lillith_core::config::audit_log_path();
        self.create = Some(Task::spawn(ctx, "ollama-create", move || {
            // No card (Ko exempted it): one plain audit line per launch. A
            // command that fails its checks never runs, so it gets none.
            if let Ok(c) = launch::ollama_create_command(&bin, &name, &path, &cfg) {
                audit_ungated(audit, OLLAMA_CREATE_UNGATED_TAG, OLLAMA_CREATE_KIND, &c);
            }
            launch::ollama_create(&bin, &name, &path, &cfg).map_err(|e| e.to_string())
        }));
    }

    fn test_save_ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let cmd = launch::llama_server_command(&self.cfg, None);
        chrome::section(
            ui,
            "LAUNCH_COMMAND",
            Some("llama-server · loopback"),
            |ui| match &cmd {
                Ok(c) => {
                    if chrome::code_block(ui, &c.to_shell_string()) {
                        shared.toast("launch command copied", pal::OK);
                    }
                    if self.cfg.backend == Backend::LlamaServer {
                        ui.horizontal(|ui| {
                            let running = self
                                .server
                                .as_mut()
                                .is_some_and(|c| matches!(c.try_wait(), Ok(None)));
                            if running {
                                if chrome::stone_button(ui, "■ Stop llama-server").clicked() {
                                    if let Some(mut c) = self.server.take() {
                                        let _ = c.kill();
                                        let _ = c.wait();
                                    }
                                    self.server_note = Some("stopped".into());
                                }
                            } else if chrome::stone_button(ui, "▶ Start llama-server").clicked() {
                                // A9: ask on a blood-seal card that shows the
                                // exact command first; launch only on YES.
                                self.request_start(c.clone(), false);
                            }
                            if let Some(n) = &self.server_note {
                                chrome::hint(ui, n);
                            }
                            if let Some(n) = &self.start_queue_note {
                                chrome::hint(ui, n);
                            }
                        });
                    }
                }
                Err(e) => {
                    ui.label(RichText::new(format!("⚠ {e}")).color(c32(pal::WARN)));
                }
            },
        );
        let wide = ui.available_width() > 760.0;
        let trials = |ui: &mut egui::Ui, this: &mut Self| {
            chrome::section(ui, "TRIALS", Some("loopback only"), |ui| {
                ui.horizontal(|ui| {
                    let busy = this.ping.is_some();
                    if chrome::stone_button(
                        ui,
                        if busy {
                            "pinging…"
                        } else {
                            "◉ Ping server"
                        },
                    )
                    .clicked()
                        && !busy
                    {
                        let cfg = rounded(&this.cfg);
                        this.ping_result = None;
                        this.ping = Some(Task::spawn(ui.ctx(), "ping", move || {
                            check::ping_server(&cfg).map_err(|e| e.to_string())
                        }));
                    }
                    let busy = this.chat.is_some();
                    if chrome::stone_button(
                        ui,
                        if busy {
                            "waiting for Lily…"
                        } else {
                            "✉ Test chat"
                        },
                    )
                    .clicked()
                        && !busy
                    {
                        let cfg = rounded(&this.cfg);
                        this.chat_result = None;
                        this.chat = Some(Task::spawn(ui.ctx(), "chat", move || {
                            check::test_chat(&cfg, "Say hi to Ko in one short sentence.")
                                .map_err(|e| e.to_string())
                        }));
                    }
                });
                match &this.ping_result {
                    Some(Ok(h)) => {
                        ui.horizontal(|ui| {
                            chrome::chip(
                                ui,
                                if h.ready { "READY" } else { "NOT READY" },
                                if h.ready { pal::OK } else { pal::WARN },
                                true,
                            );
                            ui.label(
                                RichText::new(format!("{} · {}", h.url, h.status))
                                    .monospace()
                                    .size(11.5)
                                    .color(c32(pal::TEXT_DIM)),
                            );
                        });
                        if let Some(m) = &h.model {
                            chrome::hint(
                                ui,
                                &format!(
                                    "model {m}  ctx {}",
                                    h.ctx.map(|c| c.to_string()).unwrap_or_else(|| "?".into())
                                ),
                            );
                        }
                    }
                    Some(Err(e)) => {
                        ui.label(
                            RichText::new(format!("⚠ {e}"))
                                .small()
                                .color(c32(pal::BLOOD_SHEEN)),
                        );
                    }
                    None => {}
                }
                match &this.chat_result {
                    Some(Ok(t)) => {
                        ui.label(
                            RichText::new(format!("Lily: {t}"))
                                .color(c32(th::accent().base.lerp(pal::TEXT, 0.4))),
                        );
                    }
                    Some(Err(e)) => {
                        ui.label(
                            RichText::new(format!("⚠ {e}"))
                                .small()
                                .color(c32(pal::BLOOD_SHEEN)),
                        );
                    }
                    None => {}
                }
            });
        };
        let seal = |ui: &mut egui::Ui, this: &mut Self, shared: &mut Shared| {
            chrome::section(ui, "SEAL_THE_PACT", Some("[llm] + Modelfile"), |ui| {
                let errs = validate::validate_all_with(&rounded(&this.cfg), &this.ctx_validate());
                if errs.is_empty() {
                    chrome::chip(ui, "ALL FIELDS VALID", pal::OK, true);
                } else {
                    for e in &errs {
                        ui.label(
                            RichText::new(format!("⚠ {}: {}", e.key, e.message))
                                .small()
                                .color(c32(pal::BLOOD_SHEEN)),
                        );
                    }
                }
                chrome::hint(
                    ui,
                    &format!(
                        "writes [llm] (+[chat] bridge) to {} and the Modelfile to {}",
                        this.config_path.display(),
                        this.mf_path.display()
                    ),
                );
                ui.add_space(4.0);
                let pending = this.pending() + shared.store.pending();
                if chrome::blade_button(ui, &format!("SAVE · {pending} pending"), pending > 0)
                    .clicked()
                {
                    shared.want_save = true;
                }
            });
        };
        if wide {
            ui.columns(2, |c| {
                trials(&mut c[0], self);
                seal(&mut c[1], self, shared);
            });
        } else {
            trials(ui, self);
            seal(ui, self, shared);
        }
    }

    /// "Offline & Local Models": confirm the GGUF path and the loopback
    /// llama-server endpoint, opt-in offline bots, entitlement cache TTL,
    /// and (debug builds only) the dev / mock switches.
    fn offline_wizard_ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let mut changed = false;
        chrome::section(
            ui,
            "OFFLINE & LOCAL MODELS",
            Some("fully local · loopback only"),
            |ui| {
                let gguf = self.cfg.gguf_path.trim();
                ui.label(
                    RichText::new(format!(
                        "GGUF model: {}",
                        if gguf.is_empty() {
                            "(pick one in Pick model)"
                        } else {
                            gguf
                        }
                    ))
                    .color(c32(pal::TEXT)),
                );
                changed |= crate::tabs::offline::offline_controls(ui, shared);
                chrome::hint(
                ui,
                "Offline bots stay opt-in and only talk to the local llama-server on 127.0.0.1. Every action they take still asks you first.",
            );
            },
        );
        #[cfg(debug_assertions)]
        chrome::section(ui, "DEV MODE", Some("debug builds only"), |ui| {
            let cfg = crate::tabs::offline::read_offline(shared);
            use lillith_core::entitlements::DevTierOverride;
            let mut over = DevTierOverride::parse(&cfg.dev_tier_override);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Tier override").color(c32(pal::TEXT)));
                egui::ComboBox::from_id_salt("wizard_dev_tier")
                    .selected_text(over.key())
                    .show_ui(ui, |ui| {
                        for k in DevTierOverride::KEYS {
                            let v = DevTierOverride::parse(k);
                            if ui.selectable_label(v == over, k).clicked() {
                                over = v;
                            }
                        }
                    });
            });
            if over.key() != DevTierOverride::parse(&cfg.dev_tier_override).key() {
                shared
                    .store
                    .set_str(&["offline", "dev_tier_override"], over.key());
                changed = true;
            }
            let mut mock = cfg.dev_mock_auth;
            if chrome::rune_check(ui, mock, "Mock auth (test user)").clicked() {
                mock = !mock;
                shared.store.set_bool(&["offline", "dev_mock_auth"], mock);
                changed = true;
            }
            let mut sim = cfg.dev_offline_sim;
            if chrome::rune_check(ui, sim, "Simulate offline").clicked() {
                sim = !sim;
                shared.store.set_bool(&["offline", "dev_offline_sim"], sim);
                changed = true;
            }
        });
        if changed {
            crate::tabs::offline::apply_offline(shared);
        }
    }

    fn quantumsec_wizard_ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        chrome::section(ui, "QUANTUMSEC", Some("DemonOS · PhantomCore"), |ui| {
            ui.label(
                RichText::new("PhantomCore lattice — local-only shield. Protons watch resources; blood seal gates lockdown / unit enable.")
                    .color(c32(pal::TEXT)),
            );
            chrome::hint(
                ui,
                "Nothing leaves the box. Red team = echo dry-run. Consent JSONL under ~/.biotek/consent/. Reports rotate (keep 8).",
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                chrome::chip(ui, "LOCAL ONLY", pal::OK, true);
                chrome::chip(ui, "CONSENT GATED", pal::CYBER_CYAN, true);
                chrome::chip(ui, "NO AUTO-ENABLE", pal::WARN, true);
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new("Open the QuantumSec tab for live proton status, consent log, personalization reports, and systemd user-unit proposals.")
                    .color(c32(pal::TEXT_DIM)),
            );
            ui.add_space(6.0);
            if chrome::blade_button(ui, "Open QuantumSec panel", true).clicked() {
                shared.goto_tab = Some("quantumsec".into());
            }
            if chrome::stone_button(ui, "Mark awakened (local)").clicked() {
                if let Some(path) = AwakeningState::path_default() {
                    let mut state = AwakeningState::load(&path);
                    state.mark_shown();
                    match state.save(&path) {
                        Ok(()) => shared
                            .toast("Awakening flagged under ~/.biotek/config/", pal::CYBER_CYAN),
                        Err(e) => shared.toast(format!("awakening: {e}"), pal::BLOOD_SHEEN),
                    }
                }
            }
        });
    }

    fn avatar_ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        chrome::section(ui, "AVATAR", Some("✔ canon"), |ui| {
            ui.horizontal(|ui| {
                chrome::chip(ui, "LOCKED CANON", pal::OK, true);
                ui.label(
                    RichText::new("Lillith's v2 sprite set is installed. Nothing to do here.")
                        .color(c32(pal::TEXT)),
                );
            });
            chrome::hint(ui, "Size, opacity and position live in the Avatar tab.");
            if chrome::stone_button(ui, "Open the Avatar tab").clicked() {
                shared.goto_tab = Some("avatar".into());
            }
        });
    }
}

#[cfg(feature = "file-dialog")]
fn browse_gguf(ctx: &egui::Context) -> Option<Task<Option<PathBuf>>> {
    Some(Task::spawn(ctx, "browse", || {
        let mut d = rfd::FileDialog::new()
            .set_title("Pick a GGUF model")
            .add_filter("GGUF model", &["gguf"]);
        if let Some(h) = paths::home_dir() {
            d = d.set_directory(h);
        }
        d.pick_file()
    }))
}

#[cfg(not(feature = "file-dialog"))]
fn browse_gguf(_ctx: &egui::Context) -> Option<Task<Option<PathBuf>>> {
    None
}

impl SettingsTab for BrainTab {
    fn id(&self) -> &str {
        "brain"
    }
    fn title(&self) -> &str {
        "Chat / Brain"
    }
    fn rune(&self) -> usize {
        4
    }
    fn tick(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        // All-in-one download: offer the bundled llama-server (a pending
        // change, saved with the rest) when none is configured yet.
        if self.cfg.llama_server_bin.trim().is_empty() {
            if let Some(b) = shared
                .runtime
                .as_ref()
                .and_then(|r| r.llama_server.as_ref())
            {
                if lillith_setup::bundle::llama_dirs()
                    .iter()
                    .any(|d| b.path.parent() == Some(d.as_path()))
                {
                    self.cfg.llama_server_bin = b.path.display().to_string();
                }
            }
        }
        if let Some(h) = &mut self.scan {
            if let Some(p) = h.progress() {
                self.scan_status =
                    format!("scanning {} · {} found", p.dir.display(), p.models_found);
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            if let Some(rep) = h.try_recv() {
                self.recs = scan::recommend(&rep.models, scan::total_ram_bytes());
                self.selected = rep
                    .models
                    .iter()
                    .position(|m| m.path.display().to_string() == self.cfg.gguf_path);
                let (n, d) = (
                    rep.models.len(),
                    rep.dirs.iter().filter(|d| d.exists).count(),
                );
                self.scan_status = format!(
                    "{n} model{} in {d} dir{}",
                    if n == 1 { "" } else { "s" },
                    if d == 1 { "" } else { "s" }
                );
                self.report = Some(rep);
                self.scan = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if let Some(t) = &mut self.browse {
            if let Some(r) = t.poll() {
                self.browse = None;
                if let Some(p) = r {
                    self.manual_path = p.display().to_string();
                    match ModelInfo::from_path(&p, scan::ModelSource::File) {
                        Ok(m) => self.apply_model(&m),
                        Err(e) => shared.toast(format!("{}: {e}", p.display()), pal::BLOOD_SHEEN),
                    }
                }
            }
        }
        if let Some(t) = &mut self.ping {
            if let Some(r) = t.poll() {
                self.ping = None;
                self.ping_result = Some(r);
                shared.want_redetect = true;
            }
        }
        if let Some(t) = &mut self.chat {
            if let Some(r) = t.poll() {
                self.chat = None;
                self.chat_result = Some(r);
            }
        }
        if let Some(t) = &mut self.create {
            if let Some(r) = t.poll() {
                self.create = None;
                self.create_result = Some(r);
            }
        }
        if let Some(job) = &mut self.dl {
            if let Some(r) = job.task.poll() {
                let m = job.model;
                self.dl = None;
                match r {
                    Ok(p) => {
                        self.finish_download(&m, &p, shared);
                        shared.toast(format!("{} ready", m.name), pal::OK);
                    }
                    Err(e) => self.dl_note = Some(Err(e)),
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
        // A9: the start card, drawn every frame even when another tab is open.
        self.start_card(ctx);
    }
    fn ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        // The start card is drawn from `tick` (every frame, any tab).
        if let Some(e) = &self.load_error {
            ui.label(
                RichText::new(format!(
                    "⚠ config: {e} (showing defaults; saving will not touch a broken file)"
                ))
                .color(c32(pal::WARN)),
            );
        }
        if let Some(n) = &self.args_notice {
            ui.label(RichText::new(format!("⚠ {n}")).color(c32(pal::WARN)));
        }
        self.steps_row(ui, shared);
        let i = self.step.index();
        ui.label(
            RichText::new(format!("FIRST-RUN SETUP · step {} of {} · point Lily at a local GGUF + llama-server (loopback only); QuantumSec seals last", i + 1, Step::ALL.len()))
                .font(th::display_font(9.5))
                .color(c32(pal::TEXT_MUTE)),
        );
        ui.add_space(4.0);
        let downloading = self.dl.as_ref().map(|j| {
            let p = j.progress.lock().map(|g| g.describe()).unwrap_or_default();
            format!("{} · {p}", j.model.name)
        });
        if self.editor.window(ui.ctx(), downloading) == EditorAction::Save {
            self.save_profile(shared);
        }
        match self.step {
            Step::Avatar => self.avatar_ui(ui, shared),
            Step::Runtime => self.runtime_ui(ui, shared),
            Step::PickModel => self.pick_model_ui(ui, shared),
            Step::Persona => self.persona_ui(ui, shared),
            Step::TestSave => self.test_save_ui(ui, shared),
            Step::Offline => self.offline_wizard_ui(ui, shared),
            Step::QuantumSec => self.quantumsec_wizard_ui(ui, shared),
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if i > 0 && chrome::stone_button(ui, "‹ Back").clicked() {
                self.step = Step::ALL[i - 1];
            }
            if i + 1 < Step::ALL.len() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chrome::blade_button(
                        ui,
                        &format!("NEXT · {}", Step::ALL[i + 1].label().to_uppercase()),
                        true,
                    )
                    .clicked()
                    {
                        self.step = Step::ALL[i + 1];
                    }
                });
            }
        });
    }
    fn pending(&self) -> usize {
        (rounded(&self.cfg) != rounded(&self.saved)) as usize + self.mf_dirty as usize
    }
    fn save(&mut self, _shared: &mut Shared) -> Result<(), String> {
        if self.load_error.is_some() {
            return Err("config.toml could not be parsed; fix it by hand first".into());
        }
        let cfg = rounded(&self.cfg);
        if cfg != rounded(&self.saved) {
            let errs = validate::validate_all_with(&cfg, &self.ctx_validate());
            if let Some(e) = errs.first() {
                return Err(format!("{}: {}", e.key, e.message));
            }
            llm::save(&self.config_path, &cfg, true).map_err(|e| e.to_string())?;
            self.cfg = cfg.clone();
            self.saved = cfg;
        }
        if self.mf_dirty {
            self.write_modelfile()?;
        }
        self.args_notice = extra_args_notice(&self.config_path);
        Ok(())
    }
    fn revert(&mut self, _shared: &mut Shared) {
        self.cfg = self.saved.clone();
        self.args_notice = extra_args_notice(&self.config_path);
        let m = Modelfile::from_file(&self.mf_path)
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or_else(|| Self::default_modelfile(&self.cfg));
        self.set_modelfile(m, false);
        self.manual_path = self.cfg.gguf_path.clone();
    }
    fn busy(&self) -> bool {
        self.scan.is_some() || self.ping.is_some() || self.chat.is_some()
    }
    fn deep_link(&mut self, arg: &str) {
        if let Some(s) = Step::from_name(arg) {
            self.step = s;
        }
    }
}

impl BrainTab {
    /// Jump to a wizard step by name (`runtime`, `pick-model`, ...).
    pub fn set_step(&mut self, s: Step) {
        self.step = s;
    }
}

/// The "Start llama-server" button runs without a card: it leaves one
/// plain `SETTINGS_UNGATED` audit line with the command (api key masked).
fn audit_settings_start(log: Option<PathBuf>, c: &launch::LaunchCommand) {
    audit_ungated(log, SETTINGS_UNGATED_TAG, MODEL_SERVER_KIND, c);
}

/// The Brain start card's answer (`approved` after YES, `declined` after
/// NO / Esc), same six tab-separated columns as the card-less line, with
/// the answer in the id column instead of `no-card`:
/// `<ts>\tSETTINGS_START_CARD\tstart_model_server\t<program>\t<answer>\t$ <argv>`
/// (api key masked).
fn audit_start_card(log: Option<PathBuf>, answer: &str, c: &launch::LaunchCommand) {
    let Some(log) = log else { return };
    let argv: Vec<String> = std::iter::once(c.program.clone())
        .chain(c.args.iter().cloned())
        .collect();
    let col = |s: &str| s.replace(['\n', '\r', '\t'], " ");
    let line = format!(
        "{}\tSETTINGS_START_CARD\t{}\t{}\t{}\t{}\n",
        lillith_setup::audit::format_utc(std::time::SystemTime::now()),
        MODEL_SERVER_KIND,
        col(&c.program),
        col(answer),
        col(&format!(
            "$ {}",
            lillith_core::soul_contract::mask_secret_args(&argv).join(" ")
        )),
    );
    use std::io::Write;
    if let Some(dir) = log.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
    {
        let _ = f.write_all(line.as_bytes());
    }
}

/// One plain, card-less launch line (`tag`, kind `kind`) for `c`, secrets
/// masked: `<ts>\t<tag>\t<kind>\t<program>\tno-card\t$ <argv>`.
fn audit_ungated(log: Option<PathBuf>, tag: &str, kind: &str, c: &launch::LaunchCommand) {
    let argv: Vec<String> = std::iter::once(c.program.clone())
        .chain(c.args.iter().cloned())
        .collect();
    lillith_core::soul_contract::SoulContract::new(log).record_ungated_launch_as(tag, kind, &argv);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wizard_writes_the_same_ollama_create_line_as_core() {
        let dir = std::env::temp_dir().join(format!("lillith-wiz-fmt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (a, b) = (dir.join("core.log"), dir.join("setup.log"));
        let argv: Vec<String> = [
            "/usr/bin/ollama",
            "create",
            "lily",
            "-f",
            "/m/Model\tfile",
            "--api-key",
            "s3cret",
        ]
        .map(String::from)
        .to_vec();
        lillith_core::soul_contract::SoulContract::new(Some(a.clone())).record_ungated_launch_as(
            OLLAMA_CREATE_UNGATED_TAG,
            OLLAMA_CREATE_KIND,
            &argv,
        );
        lillith_setup::audit::record_ungated_launch(
            &b,
            lillith_setup::audit::OLLAMA_CREATE_UNGATED_TAG,
            lillith_setup::audit::OLLAMA_CREATE_KIND,
            &argv,
        )
        .unwrap();
        let cols = |p: &Path| -> Vec<String> {
            let t = std::fs::read_to_string(p).unwrap();
            assert_eq!(t.lines().count(), 1, "{t}");
            assert!(t.ends_with('\n'));
            let c: Vec<String> = t.trim_end().split('\t').map(String::from).collect();
            assert_eq!(c[0].len(), "2026-10-24T10:00:00Z".len(), "{t}");
            c[1..].to_vec()
        };
        assert_eq!(cols(&a), cols(&b));
        assert!(!std::fs::read_to_string(&b).unwrap().contains("s3cret"));
        assert_eq!(
            lillith_setup::audit::OLLAMA_CREATE_UNGATED_TAG,
            OLLAMA_CREATE_UNGATED_TAG
        );
        assert_eq!(lillith_setup::audit::OLLAMA_CREATE_KIND, OLLAMA_CREATE_KIND);
        assert_eq!(
            lillith_setup::audit::NO_CARD,
            lillith_core::soul_contract::NO_CARD
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_refused_extra_arg_shows_a_notice_naming_it() {
        let dir = std::env::temp_dir().join(format!("lillith-args-notice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.toml");
        std::fs::write(
            &p,
            "[chat.server]\nextra_args = [\"--jinja\", \"--chat-template\", \"./t.jinja\", \"-np\", \"2\"]\n",
        )
        .unwrap();
        let n = extra_args_notice(&p).expect("a notice");
        assert!(n.contains("`--chat-template ./t.jinja`"), "{n}");
        assert!(n.contains("ARG_REFUSED"), "{n}");
        std::fs::write(
            &p,
            "[chat.server]\nextra_args = [\"--chat-template\", \"llama3\", \"-cb\"]\n",
        )
        .unwrap();
        assert!(extra_args_notice(&p).is_none());
        assert!(extra_args_notice(&dir.join("missing.toml")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ollama_create_leaves_one_plain_masked_audit_line() {
        let dir = std::env::temp_dir().join(format!("lillith-ungated-oc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("audit.log");
        let c = launch::LaunchCommand {
            program: "/usr/bin/ollama".into(),
            args: ["create", "lily", "-f", "/m/Modelfile.lily"]
                .map(String::from)
                .to_vec(),
        };
        audit_ungated(
            Some(log.clone()),
            OLLAMA_CREATE_UNGATED_TAG,
            OLLAMA_CREATE_KIND,
            &c,
        );
        let text = std::fs::read_to_string(&log).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains(
            "\tOLLAMA_CREATE_UNGATED\tollama_create\t/usr/bin/ollama\tno-card\t$ /usr/bin/ollama create lily -f /m/Modelfile.lily"
        ), "{text}");
        // It never opens or closes a card.
        assert!(
            lillith_core::soul_contract::SoulContract::new(Some(log.clone()))
                .open_model_server_cards()
                .is_empty()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_start_button_leaves_a_plain_masked_audit_line() {
        let dir = std::env::temp_dir().join(format!("lillith-ungated-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("audit.log");
        let c = launch::LaunchCommand {
            program: "/opt/llama/llama-server".into(),
            args: [
                "-m",
                "/m.gguf",
                "--api-key",
                "sekrit",
                "--host",
                "127.0.0.1",
            ]
            .map(String::from)
            .to_vec(),
        };
        audit_settings_start(Some(log.clone()), &c);
        audit_settings_start(Some(log.clone()), &c);
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(!text.contains("sekrit"), "{text}");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "one line per click, appended");
        assert!(lines[0].contains(
            "\tSETTINGS_UNGATED\tstart_model_server\t/opt/llama/llama-server\tno-card\t$ /opt/llama/llama-server -m /m.gguf --api-key *** --host 127.0.0.1"
        ), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn llm_round_trip_with_rounding() {
        let dir =
            std::env::temp_dir().join(format!("lillith-settings-brain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.toml");
        std::fs::write(&p, "mode = \"wander\"\n[overlay]\nmargin_left = 9\n").unwrap();
        let mut tab = BrainTab::new(&p);
        tab.cfg.temperature = 0.700_000_05;
        tab.cfg.gguf_path = "/models/Dolphin3.0-Llama3.2-3B-Q4_K_M.gguf".into();
        tab.cfg.ctx_size = 4096;
        tab.mf_path = dir.join("Modelfile.lily");
        tab.mf_dirty = true;
        assert!(tab.pending() >= 1);
        // gguf doesn't exist on disk → validation may refuse; use validate-free path check
        let cfg = rounded(&tab.cfg);
        llm::save(&p, &cfg, true).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("temperature = 0.7\n"), "{text}");
        assert!(text.contains("mode = \"wander\""));
        assert!(text.contains("margin_left = 9"));
        let back = llm::load(&p).unwrap();
        assert_eq!(back.gguf_path, cfg.gguf_path);
        assert!((back.temperature - 0.7).abs() < 1e-6);
        tab.write_modelfile().unwrap();
        let mf = Modelfile::from_file(&dir.join("Modelfile.lily"))
            .unwrap()
            .unwrap();
        assert_eq!(
            mf.from(),
            Some("/models/Dolphin3.0-Llama3.2-3B-Q4_K_M.gguf")
        );
        assert!(mf.system().unwrap().contains("Lily"));
    }

    #[test]
    fn params_edit_compose() {
        let p = std::env::temp_dir().join(format!(
            "lillith-settings-brain2-{}.toml",
            std::process::id()
        ));
        let mut tab = BrainTab::new(&p);
        tab.mf_params = vec![
            ("temperature".into(), "0.65".into()),
            ("stop".into(), "<|im_end|>".into()),
            ("stop".into(), "<|im_start|>".into()),
        ];
        let m = tab.composed_modelfile();
        assert_eq!(m.param("temperature"), Some("0.65"));
        assert_eq!(m.params("stop").len(), 2);
        assert_eq!(m.param("top_p"), None, "removed rows are dropped");
    }

    #[test]
    fn step_names() {
        assert_eq!(Step::from_name("pick-model"), Some(Step::PickModel));
        assert_eq!(Step::from_name("Test & save"), Some(Step::TestSave));
        assert_eq!(Step::from_name("quantumsec"), Some(Step::QuantumSec));
        assert_eq!(Step::ALL.len(), 7);
        assert_eq!(Step::from_name("offline"), Some(Step::Offline));
        assert_eq!(Step::ALL[Step::ALL.len() - 1], Step::QuantumSec);
    }

    thread_local! {
        static TEST_AUDIT: std::cell::RefCell<Option<PathBuf>> =
            const { std::cell::RefCell::new(None) };
    }

    pub(super) fn audit_log_for_test() -> Option<PathBuf> {
        TEST_AUDIT.with(|t| t.borrow().clone())
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "lillith-brain-card-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn cmd(model: &str) -> launch::LaunchCommand {
        launch::LaunchCommand {
            program: "/nonexistent/lillith-test/llama-server".into(),
            args: vec![
                "-m".into(),
                model.into(),
                "--host".into(),
                "127.0.0.1".into(),
            ],
        }
    }

    #[test]
    fn a_download_finishing_while_a_card_is_open_keeps_the_shown_command() {
        let dir = temp_dir("queue");
        let log = dir.join("audit.log");
        TEST_AUDIT.with(|t| *t.borrow_mut() = Some(log.clone()));
        let mut tab = BrainTab::new(&dir.join("config.toml"));
        tab.editor.path = Some(dir.join("active.modelfile"));
        tab.dl_autostart = true;
        let mut shared = crate::tabs::tests::shared();

        // The user clicked "Start llama-server": card A is open.
        let a = cmd("/models/reviewed.gguf");
        tab.request_start(a.clone(), false);
        assert_eq!(tab.pending_start.as_ref(), Some(&a));

        // A background download finishes meanwhile and asks for its own start.
        let model = dir.join("downloaded.gguf");
        std::fs::write(&model, b"GGUF not a real header, still a file").unwrap();
        tab.finish_download(&catalog::CATALOG[0], &model, &mut shared);
        assert_eq!(
            tab.cfg.gguf_path,
            model.display().to_string(),
            "{:?}",
            tab.dl_note
        );

        // The shown command is still the one the user reviewed.
        assert_eq!(tab.pending_start.as_ref(), Some(&a));
        assert!(!tab.pending_start_replaces);
        let b = tab.queued_start.clone().expect("second request queued");
        assert_ne!(b.0, a);
        assert!(
            b.0.args.iter().any(|x| *x == model.display().to_string()),
            "{:?}",
            b.0
        );

        // YES runs only the reviewed command.
        let run = tab.answer_start_card(&a, true);
        assert_eq!(run, Some(a.clone()));
        // Then the queued request gets its own card. No server is running
        // here, so it replaces nothing.
        tab.promote_queued_start();
        assert_eq!(tab.pending_start.as_ref(), Some(&b.0));
        assert!(!tab.pending_start_replaces);
        assert!(tab.queued_start.is_none());

        // Declining the second card is logged too.
        assert_eq!(tab.answer_start_card(&b.0, false), None);
        assert!(tab.pending_start.is_none());

        let text = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        let c0: Vec<&str> = lines[0].split('\t').collect();
        assert_eq!(c0.len(), 6, "{text}");
        assert_eq!(c0[1], "SETTINGS_START_CARD");
        assert_eq!(c0[2], "start_model_server");
        assert_eq!(c0[4], "approved");
        assert!(c0[5].contains("/models/reviewed.gguf"), "{text}");
        assert!(!text.contains("no-card"), "{text}");
        assert_eq!(lines[1].split('\t').nth(4), Some("declined"));
        TEST_AUDIT.with(|t| *t.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_queued_start_replaces_the_server_the_card_before_it_started() {
        let dir = temp_dir("replaces");
        TEST_AUDIT.with(|t| *t.borrow_mut() = Some(dir.join("audit.log")));
        let mut tab = BrainTab::new(&dir.join("config.toml"));
        let (a, b) = (cmd("/models/a.gguf"), cmd("/models/b.gguf"));
        // Both asked for while no server was running.
        tab.request_start(a.clone(), false);
        tab.request_start(b.clone(), false);
        assert_eq!(tab.answer_start_card(&a, true), Some(a));
        // Stands in for the server that YES on A starts.
        let child = lillith_core::proc::command("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        tab.server = Some(child);
        tab.promote_queued_start();
        assert_eq!(tab.pending_start.as_ref(), Some(&b));
        assert!(tab.pending_start_replaces);
        // YES on B stops A's server before B starts.
        assert_eq!(tab.answer_start_card(&b, true), Some(b));
        assert!(tab.server.is_none());
        TEST_AUDIT.with(|t| *t.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_start_card_is_drawn_from_tick_on_any_tab() {
        let dir = temp_dir("tick");
        let mut tab = BrainTab::new(&dir.join("config.toml"));
        let mut shared = crate::tabs::tests::shared();
        tab.request_start(cmd("/models/a.gguf"), false);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            SettingsTab::tick(&mut tab, ctx, &mut shared);
        });
        // Still pending (nobody answered), and the card was shown by tick.
        assert!(tab.pending_start.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
