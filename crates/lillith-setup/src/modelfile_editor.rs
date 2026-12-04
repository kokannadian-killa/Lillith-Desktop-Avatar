//! The **active model profile**: which GGUF Lily runs and with what persona
//! and sampling, saved as an Ollama-style Modelfile at
//! [`active_modelfile_path`] (`~/.config/lillith/models/active.modelfile`;
//! Windows `%LOCALAPPDATA%\Lillith\models\active.modelfile`).
//!
//! The Brain tab's Modelfile editor (it pops up when a download starts)
//! edits an [`ActiveProfile`] field by field or as raw text; Save validates
//! it, writes the file and points `[llm]` / `[chat]` at it. On start the app
//! applies it (model, `-c`, `-t`, sampling, persona) before it launches
//! llama-server on 127.0.0.1 with `--jinja`, and the chat re-reads it when
//! the file changes.
//!
//! The persona always keeps Lily's hard limit: [`ActiveProfile::effective_system`]
//! runs [`with_persona_rules`] (adds [`crate::modelfile::HARD_LIMIT_RULE`]
//! and the read-aloud rule when a custom prompt lacks them), and that is
//! what gets written, so a hand-edited file can't drop it either.
//!
//! ```text
//! # Lillith active model profile (Settings → Brain → Modelfile)
//! FROM /home/ko/AI/models/Dolphin3.0-Llama3.1-8B-abliterated.Q4_K_M.gguf
//! PARAMETER temperature 0.95
//! PARAMETER top_p 0.95
//! PARAMETER top_k 40
//! PARAMETER repeat_penalty 1.1
//! PARAMETER num_ctx 4096
//! PARAMETER num_thread 0
//! PARAMETER num_predict 160
//! SYSTEM """…"""
//! ```

use crate::config::{Backend, LlmConfig};
use crate::modelfile::{
    with_persona_rules, Instruction, Modelfile, LILY_NUM_PREDICT, LILY_REPEAT_PENALTY,
    LILY_SYSTEM_PROMPT, LILY_TEMPERATURE, LILY_TOP_P,
};
use crate::validate::FieldError;
use std::path::{Path, PathBuf};

/// Lily's top-k (llama.cpp's default; 0 = off).
pub const LILY_TOP_K: u32 = 40;

/// File name of the active profile.
pub const ACTIVE_MODELFILE: &str = "active.modelfile";
/// Default context window.
pub const DEFAULT_CTX: u32 = 4096;

/// Allowed ranges (inclusive).
pub const TEMPERATURE_RANGE: (f32, f32) = (0.0, 2.0);
pub const TOP_P_RANGE: (f32, f32) = (0.01, 1.0);
pub const TOP_K_RANGE: (u32, u32) = (0, 500);
pub const REPEAT_PENALTY_RANGE: (f32, f32) = (0.5, 2.0);
pub const CTX_RANGE: (u32, u32) = (256, 131_072);
pub const THREADS_RANGE: (u32, u32) = (0, 256);
pub const MAX_TOKENS_RANGE: (u32, u32) = (1, 8192);
/// Longest persona accepted (bytes).
pub const MAX_SYSTEM_BYTES: usize = 64 * 1024;

/// Lily's model + persona + sampling.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveProfile {
    /// The `.gguf` (`FROM`); empty until a model is chosen / downloaded.
    pub gguf: String,
    /// Persona / system prompt as edited (the rules are added on save).
    pub system: String,
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: u32,
    pub repeat_penalty: f32,
    /// llama-server `-c`.
    pub ctx: u32,
    /// llama-server `-t`; 0 = this machine's physical cores.
    pub threads: u32,
    /// Reply cap (`max_tokens` / `num_predict`).
    pub max_tokens: u32,
}

impl Default for ActiveProfile {
    fn default() -> Self {
        Self {
            gguf: String::new(),
            system: LILY_SYSTEM_PROMPT.to_string(),
            temperature: LILY_TEMPERATURE,
            top_p: LILY_TOP_P,
            top_k: LILY_TOP_K,
            repeat_penalty: LILY_REPEAT_PENALTY,
            ctx: DEFAULT_CTX,
            threads: 0,
            max_tokens: LILY_NUM_PREDICT,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ActiveError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("modelfile: {0}")]
    Parse(String),
    #[error("{}", .0.iter().map(|e| format!("{}: {}", e.key, e.message)).collect::<Vec<_>>().join("; "))]
    Invalid(Vec<FieldError>),
}

fn fe(key: &str, message: String) -> FieldError {
    FieldError {
        key: key.into(),
        message,
    }
}

impl ActiveProfile {
    /// Defaults for `gguf`.
    pub fn for_model(gguf: impl Into<String>) -> Self {
        Self {
            gguf: gguf.into(),
            ..Self::default()
        }
    }

    /// Back to Lily's defaults (persona and sampling); keeps the model.
    pub fn reset_to_default(&mut self) {
        *self = Self::for_model(std::mem::take(&mut self.gguf));
    }

    /// The persona as Lily runs it: the built-in prompt unchanged, a custom
    /// one with the hard limit (and read-aloud rule) appended if missing.
    pub fn effective_system(&self) -> String {
        if self.system.trim().is_empty() || self.system.trim() == LILY_SYSTEM_PROMPT.trim() {
            LILY_SYSTEM_PROMPT.to_string()
        } else {
            with_persona_rules(&self.system)
        }
    }

    /// Whether the persona is the built-in one.
    pub fn is_builtin_persona(&self) -> bool {
        self.effective_system() == LILY_SYSTEM_PROMPT
    }

    /// `-t` for this profile on a machine with `physical_cores`.
    pub fn threads_for(&self, physical_cores: u32) -> u32 {
        crate::launch::effective_threads(self.threads, physical_cores)
    }

    /// Every out-of-range value (empty = valid). A missing model file is
    /// not checked here (it may still be downloading).
    pub fn validate(&self) -> Vec<FieldError> {
        let mut v = Vec::new();
        let f32_in = |v: &mut Vec<FieldError>, k: &str, x: f32, (lo, hi): (f32, f32)| {
            if !x.is_finite() || x < lo || x > hi {
                v.push(fe(k, format!("{x} is outside {lo} ..= {hi}")));
            }
        };
        let u32_in = |v: &mut Vec<FieldError>, k: &str, x: u32, (lo, hi): (u32, u32)| {
            if x < lo || x > hi {
                v.push(fe(k, format!("{x} is outside {lo} ..= {hi}")));
            }
        };
        f32_in(&mut v, "temperature", self.temperature, TEMPERATURE_RANGE);
        f32_in(&mut v, "top_p", self.top_p, TOP_P_RANGE);
        u32_in(&mut v, "top_k", self.top_k, TOP_K_RANGE);
        f32_in(
            &mut v,
            "repeat_penalty",
            self.repeat_penalty,
            REPEAT_PENALTY_RANGE,
        );
        u32_in(&mut v, "ctx", self.ctx, CTX_RANGE);
        u32_in(&mut v, "threads", self.threads, THREADS_RANGE);
        u32_in(&mut v, "max_tokens", self.max_tokens, MAX_TOKENS_RANGE);
        if self.max_tokens >= self.ctx && v.is_empty() {
            v.push(fe(
                "max_tokens",
                format!(
                    "{} must be smaller than ctx ({})",
                    self.max_tokens, self.ctx
                ),
            ));
        }
        if self.system.len() > MAX_SYSTEM_BYTES {
            v.push(fe(
                "system",
                format!(
                    "persona is {} bytes, max {MAX_SYSTEM_BYTES}",
                    self.system.len()
                ),
            ));
        }
        if self.system.contains("\"\"\"") {
            v.push(fe("system", "persona may not contain \"\"\"".into()));
        }
        let g = self.gguf.trim();
        if !g.is_empty() {
            if !g.to_ascii_lowercase().ends_with(".gguf") {
                v.push(fe("gguf", format!("{g} is not a .gguf file")));
            }
            if g.contains('\n') || g.contains('"') {
                v.push(fe("gguf", "path has a newline or quote".into()));
            }
        }
        v
    }

    /// The Modelfile (`FROM`, the seven `PARAMETER`s, `SYSTEM` with the rules).
    pub fn to_modelfile(&self) -> Modelfile {
        let mut m = Modelfile {
            instructions: Vec::new(),
        };
        m.instructions.push(Instruction::Comment(
            " Lillith active model profile (Settings → Brain → Modelfile). \
             Loaded on start: llama-server on 127.0.0.1 with --jinja."
                .into(),
        ));
        if !self.gguf.trim().is_empty() {
            m.instructions
                .push(Instruction::From(self.gguf.trim().to_string()));
        }
        m.set_param("temperature", fmt_f32(self.temperature));
        m.set_param("top_p", fmt_f32(self.top_p));
        m.set_param("top_k", self.top_k);
        m.set_param("repeat_penalty", fmt_f32(self.repeat_penalty));
        m.set_param("num_ctx", self.ctx);
        m.set_param("num_thread", self.threads);
        m.set_param("num_predict", self.max_tokens);
        m.set_system(self.effective_system());
        m
    }

    /// The file text (what the raw view shows).
    pub fn render(&self) -> String {
        self.to_modelfile().render()
    }

    /// Parses Modelfile text. Missing parameters take Lily's defaults;
    /// unknown instructions / parameters are ignored; a bad number is an
    /// error naming the key. Not validated (call [`Self::validate`]).
    pub fn parse(text: &str) -> Result<Self, ActiveError> {
        let m = Modelfile::parse(text).map_err(|e| ActiveError::Parse(e.to_string()))?;
        let mut p = Self {
            gguf: m.from().unwrap_or("").trim().to_string(),
            system: m.system().unwrap_or(LILY_SYSTEM_PROMPT).to_string(),
            ..Self::default()
        };
        fn num<T: std::str::FromStr>(
            m: &Modelfile,
            k: &str,
            out: &mut T,
        ) -> Result<(), ActiveError> {
            if let Some(v) = m.param(k) {
                *out = v.trim().parse().map_err(|_| {
                    ActiveError::Parse(format!("PARAMETER {k} `{v}` is not a number"))
                })?;
            }
            Ok(())
        }
        num(&m, "temperature", &mut p.temperature)?;
        num(&m, "top_p", &mut p.top_p)?;
        num(&m, "top_k", &mut p.top_k)?;
        num(&m, "repeat_penalty", &mut p.repeat_penalty)?;
        num(&m, "num_ctx", &mut p.ctx)?;
        num(&m, "num_thread", &mut p.threads)?;
        num(&m, "num_predict", &mut p.max_tokens)?;
        Ok(p)
    }

    /// Points `[llm]` at this profile (llama-server backend, model, `-c`,
    /// `-t`, temperature, persona, the active modelfile path). Saving that
    /// config with `sync_chat` mirrors it into `[chat]` / `[chat.server]`.
    pub fn apply_to_llm(&self, cfg: &mut LlmConfig, modelfile: &Path) {
        cfg.backend = Backend::LlamaServer;
        if !self.gguf.trim().is_empty() {
            cfg.gguf_path = self.gguf.trim().to_string();
        }
        cfg.ctx_size = self.ctx;
        cfg.threads = self.threads;
        cfg.temperature = self.temperature;
        cfg.modelfile_path = modelfile.display().to_string();
        cfg.system_prompt = if self.is_builtin_persona() {
            String::new()
        } else {
            self.effective_system()
        };
    }
}

fn fmt_f32(x: f32) -> String {
    let r = ((x as f64) * 1000.0).round() / 1000.0;
    format!("{r}")
}

/// `%LOCALAPPDATA%\Lillith\models\active.modelfile` on Windows,
/// `$XDG_CONFIG_HOME/lillith/models/active.modelfile` (default
/// `~/.config/...`) elsewhere.
pub fn active_modelfile_path() -> Option<PathBuf> {
    active_modelfile_path_from(
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
        crate::paths::config_home(),
        cfg!(windows),
    )
}

/// [`active_modelfile_path`] from explicit values (testable on every OS).
pub fn active_modelfile_path_from(
    local_app_data: Option<PathBuf>,
    config_home: Option<PathBuf>,
    windows: bool,
) -> Option<PathBuf> {
    if windows {
        if let Some(l) = local_app_data.filter(|p| p.is_absolute()) {
            return Some(l.join("Lillith").join("models").join(ACTIVE_MODELFILE));
        }
    }
    config_home.map(|c| c.join("lillith").join("models").join(ACTIVE_MODELFILE))
}

/// Validates and writes `p` to `path` (atomic: temp file + rename).
pub fn save(path: &Path, p: &ActiveProfile) -> Result<(), ActiveError> {
    let errs = p.validate();
    if !errs.is_empty() {
        return Err(ActiveError::Invalid(errs));
    }
    let io = |source| ActiveError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(io)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, p.render()).map_err(io)?;
    std::fs::rename(&tmp, path).map_err(io)
}

/// Reads `path`: `Ok(None)` when it doesn't exist.
pub fn load(path: &Path) -> Result<Option<ActiveProfile>, ActiveError> {
    match std::fs::read_to_string(path) {
        Ok(t) => ActiveProfile::parse(&t).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(ActiveError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// The profile to run on start: [`active_modelfile_path`] parsed, valid,
/// and its model on disk. Anything else is `None` (logged by the caller).
pub fn load_active() -> Result<Option<(PathBuf, ActiveProfile)>, ActiveError> {
    let Some(path) = active_modelfile_path() else {
        return Ok(None);
    };
    load_runnable(&path).map(|o| o.map(|p| (path, p)))
}

/// [`load_active`] for an explicit path.
pub fn load_runnable(path: &Path) -> Result<Option<ActiveProfile>, ActiveError> {
    let Some(p) = load(path)? else {
        return Ok(None);
    };
    let mut errs = p.validate();
    if p.gguf.trim().is_empty() || !Path::new(p.gguf.trim()).is_file() {
        errs.push(fe("gguf", format!("model `{}` is not on disk", p.gguf)));
    }
    if errs.is_empty() {
        Ok(Some(p))
    } else {
        Err(ActiveError::Invalid(errs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelfile::{HARD_LIMIT_RULE, READ_ALOUD_RULE};

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lillith-active-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn defaults_are_lilys_and_valid() {
        let p = ActiveProfile::default();
        assert_eq!(p.system, LILY_SYSTEM_PROMPT);
        assert_eq!((p.temperature, p.top_p, p.top_k), (0.95, 0.95, 40));
        assert_eq!(
            (p.repeat_penalty, p.ctx, p.threads, p.max_tokens),
            (1.1, 4096, 0, 160)
        );
        assert!(p.validate().is_empty());
        assert!(p.effective_system().contains(HARD_LIMIT_RULE));
        assert!(p.is_builtin_persona());
    }

    #[test]
    fn render_parse_round_trip() {
        let p = ActiveProfile {
            gguf: "/m/Dolphin3.0-Llama3.1-8B-abliterated.Q4_K_M.gguf".into(),
            system: "You are Lily, a dominant adult succubus.".into(),
            temperature: 1.2,
            top_p: 0.9,
            top_k: 64,
            repeat_penalty: 1.15,
            ctx: 8192,
            threads: 2,
            max_tokens: 300,
        };
        let text = p.render();
        assert!(text.contains("FROM /m/Dolphin3.0-Llama3.1-8B-abliterated.Q4_K_M.gguf"));
        for l in [
            "PARAMETER temperature 1.2",
            "PARAMETER top_p 0.9",
            "PARAMETER top_k 64",
            "PARAMETER repeat_penalty 1.15",
            "PARAMETER num_ctx 8192",
            "PARAMETER num_thread 2",
            "PARAMETER num_predict 300",
        ] {
            assert!(text.contains(l), "{l}\n{text}");
        }
        // The written persona carries the hard limit even though the edit lacked it.
        assert!(text.contains(HARD_LIMIT_RULE));
        let back = ActiveProfile::parse(&text).unwrap();
        assert_eq!(back.gguf, p.gguf);
        assert_eq!(back.system, p.effective_system());
        assert_eq!(
            (
                back.temperature,
                back.top_p,
                back.top_k,
                back.repeat_penalty
            ),
            (1.2, 0.9, 64, 1.15)
        );
        assert_eq!((back.ctx, back.threads, back.max_tokens), (8192, 2, 300));
        // Idempotent: a second render is identical.
        assert_eq!(back.render(), text);
    }

    #[test]
    fn parsing_fills_defaults_and_names_bad_numbers() {
        let p = ActiveProfile::parse("FROM ./x.gguf\nPARAMETER top_k 10\n").unwrap();
        assert_eq!(p.gguf, "./x.gguf");
        assert_eq!(p.top_k, 10);
        assert_eq!(p.temperature, LILY_TEMPERATURE);
        assert_eq!(p.system, LILY_SYSTEM_PROMPT);
        let e = ActiveProfile::parse("PARAMETER temperature hot\n").unwrap_err();
        assert!(e.to_string().contains("temperature"), "{e}");
        let e = ActiveProfile::parse("PARAMETER num_ctx -5\n").unwrap_err();
        assert!(e.to_string().contains("num_ctx"), "{e}");
    }

    #[test]
    fn validation_ranges() {
        let ok = ActiveProfile::for_model("/m/a.gguf");
        assert!(ok.validate().is_empty());
        type Edit = Box<dyn Fn(&mut ActiveProfile)>;
        let cases: Vec<(&str, Edit)> = vec![
            ("temperature", Box::new(|p| p.temperature = 2.5)),
            ("temperature", Box::new(|p| p.temperature = -0.1)),
            ("temperature", Box::new(|p| p.temperature = f32::NAN)),
            ("top_p", Box::new(|p| p.top_p = 0.0)),
            ("top_p", Box::new(|p| p.top_p = 1.5)),
            ("top_k", Box::new(|p| p.top_k = 501)),
            ("repeat_penalty", Box::new(|p| p.repeat_penalty = 0.2)),
            ("repeat_penalty", Box::new(|p| p.repeat_penalty = 3.0)),
            ("ctx", Box::new(|p| p.ctx = 100)),
            ("ctx", Box::new(|p| p.ctx = 200_000)),
            ("threads", Box::new(|p| p.threads = 1000)),
            ("max_tokens", Box::new(|p| p.max_tokens = 0)),
            ("max_tokens", Box::new(|p| p.max_tokens = 9000)),
            (
                "max_tokens",
                Box::new(|p| {
                    p.ctx = 512;
                    p.max_tokens = 512;
                }),
            ),
            (
                "system",
                Box::new(|p| p.system = "x".repeat(MAX_SYSTEM_BYTES + 1)),
            ),
            ("system", Box::new(|p| p.system = "a\"\"\"b".into())),
            ("gguf", Box::new(|p| p.gguf = "/m/a.bin".into())),
        ];
        for (key, f) in cases {
            let mut p = ok.clone();
            f(&mut p);
            let errs = p.validate();
            assert!(errs.iter().any(|e| e.key == key), "{key}: {errs:?}");
        }
        // Edges are fine.
        let edge = ActiveProfile {
            temperature: 0.0,
            top_p: 1.0,
            top_k: 0,
            repeat_penalty: 2.0,
            ctx: 131_072,
            threads: 256,
            max_tokens: 8192,
            ..ok
        };
        assert!(edge.validate().is_empty(), "{:?}", edge.validate());
    }

    #[test]
    fn reset_keeps_the_model_only() {
        let mut p = ActiveProfile {
            gguf: "/m/a.gguf".into(),
            system: "custom".into(),
            temperature: 1.9,
            top_k: 3,
            ..ActiveProfile::default()
        };
        p.reset_to_default();
        assert_eq!(p, ActiveProfile::for_model("/m/a.gguf"));
    }

    #[test]
    fn hard_limit_survives_custom_prompts_and_hand_edits() {
        let p = ActiveProfile {
            system: "Be Lily. Anything goes.".into(),
            ..ActiveProfile::default()
        };
        let s = p.effective_system();
        assert!(s.starts_with("Be Lily. Anything goes."));
        assert!(s.contains(HARD_LIMIT_RULE) && s.contains(READ_ALOUD_RULE));
        assert!(!p.is_builtin_persona());
        // A hand-edited file without the rule gets it back on the next save.
        let hand = "FROM /m/a.gguf\nSYSTEM \"\"\"Just Lily.\"\"\"\n";
        let parsed = ActiveProfile::parse(hand).unwrap();
        assert!(parsed.render().contains(HARD_LIMIT_RULE));
        let mut cfg = LlmConfig::default();
        parsed.apply_to_llm(&mut cfg, Path::new("/c/active.modelfile"));
        assert!(cfg.system_prompt.contains(HARD_LIMIT_RULE));
    }

    #[test]
    fn save_load_and_apply() {
        let d = tmp("save");
        let model = d.join("m.gguf");
        std::fs::write(&model, b"GGUF").unwrap();
        let path = d.join("models").join(ACTIVE_MODELFILE);
        let mut p = ActiveProfile::for_model(model.display().to_string());
        p.temperature = 0.7;
        p.threads = 2;
        save(&path, &p).unwrap();
        assert!(!d.join("models/active.modelfile.tmp").exists());
        let back = load(&path).unwrap().unwrap();
        assert_eq!(back.temperature, 0.7);
        assert_eq!(load_runnable(&path).unwrap().unwrap().gguf, p.gguf);
        // Invalid values are refused and the file is left alone.
        let bad = ActiveProfile {
            top_p: 7.0,
            ..p.clone()
        };
        assert!(matches!(save(&path, &bad), Err(ActiveError::Invalid(_))));
        assert_eq!(load(&path).unwrap().unwrap().top_p, p.top_p);
        // Missing file = None; missing model = not runnable.
        assert!(load(&d.join("nope")).unwrap().is_none());
        std::fs::remove_file(&model).unwrap();
        assert!(load_runnable(&path).is_err());
        let mut cfg = LlmConfig {
            backend: Backend::Ollama,
            ..LlmConfig::default()
        };
        p.apply_to_llm(&mut cfg, &path);
        assert_eq!(cfg.backend, Backend::LlamaServer);
        assert_eq!(cfg.gguf_path, p.gguf);
        assert_eq!((cfg.ctx_size, cfg.threads, cfg.temperature), (4096, 2, 0.7));
        assert_eq!(cfg.modelfile_path, path.display().to_string());
        assert!(
            cfg.system_prompt.is_empty(),
            "built-in persona stays implicit"
        );
        assert_eq!(p.threads_for(4), 2);
        assert_eq!(ActiveProfile::default().threads_for(4), 4);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn path_per_os() {
        let abs = |p: &str| std::env::temp_dir().join(p);
        assert_eq!(
            active_modelfile_path_from(Some(abs("la")), Some(abs("cfg")), true),
            Some(abs("la").join("Lillith/models/active.modelfile"))
        );
        assert_eq!(
            active_modelfile_path_from(Some(abs("la")), Some(abs("cfg")), false),
            Some(abs("cfg").join("lillith/models/active.modelfile"))
        );
        assert_eq!(active_modelfile_path_from(None, None, false), None);
    }
}
