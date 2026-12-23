//! The bot model: who a swarm bot is, what it may use, which model it asks,
//! what it remembers and which tasks it holds.

use serde_json::{json, Value};

/// The only model endpoint a bot may use (loopback llama-server).
pub const ENDPOINT: &str = "http://127.0.0.1:8080";
/// Longest name / alias / persona / instructions accepted.
pub const MAX_NAME: usize = 64;
pub const MAX_ALIAS: usize = 128;
pub const MAX_TEXT: usize = 8000;
/// Most memory notes a bot keeps (oldest drop first).
pub const MAX_MEMORY: usize = 200;
/// Most entries in a bot's file scope.
pub const MAX_SCOPE: usize = 64;

/// What a bot may touch. Everything is off unless set; `web_fetch` is off
/// by default even for the built-in bots and is enabled per bot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Toolset {
    /// Read / list / write / mkdir inside the project sandbox.
    pub files: bool,
    /// Shell commands (cwd = the sandbox; every one needs a clicked Yes).
    pub shell: bool,
    /// Build / test commands (same gate as `shell`).
    pub build: bool,
    /// Web fetch. Off by default. Slice 1 has no fetch path at all: a call
    /// is refused even when this is on (see docs/BOTS.md).
    pub web_fetch: bool,
}

impl Toolset {
    /// Files + shell + build, no web.
    pub fn coder() -> Self {
        Self {
            files: true,
            shell: true,
            build: true,
            web_fetch: false,
        }
    }

    fn to_json(self) -> Value {
        json!({"files": self.files, "shell": self.shell, "build": self.build, "web_fetch": self.web_fetch})
    }

    fn from_json(v: &Value) -> Self {
        let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        Self {
            files: b("files"),
            shell: b("shell"),
            build: b("build"),
            web_fetch: b("web_fetch"),
        }
    }
}

/// Which model a bot asks. The endpoint is fixed ([`ENDPOINT`]); a bot can
/// only pick a model alias / GGUF name that llama-server serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSpec {
    pub endpoint: String,
    /// `model` field sent to llama-server (`None` = the chat model).
    pub alias: Option<String>,
}

impl Default for ModelSpec {
    fn default() -> Self {
        Self {
            endpoint: ENDPOINT.into(),
            alias: None,
        }
    }
}

/// Why a bot definition was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BotError {
    NotLoopback(String),
    BadAlias(String),
    BadName(String),
    BadScope(String),
    TooLong(&'static str),
}

impl std::fmt::Display for BotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BotError::NotLoopback(e) => write!(
                f,
                "model endpoint {e:?} refused: bots only talk to {ENDPOINT}"
            ),
            BotError::BadAlias(a) => write!(f, "model alias {a:?} refused"),
            BotError::BadName(n) => write!(f, "bot name / id {n:?} refused"),
            BotError::BadScope(e) => write!(f, "file scope entry {e:?} refused"),
            BotError::TooLong(what) => write!(f, "{what} is too long"),
        }
    }
}

/// `Ok(ENDPOINT)` for exactly `http://127.0.0.1:8080` (one trailing `/`
/// allowed); everything else, other loopback ports and `localhost` included,
/// is refused (one model server, one address).
pub fn check_endpoint(e: &str) -> Result<&'static str, BotError> {
    use std::net::ToSocketAddrs;
    let t = e.trim();
    let t = t.strip_suffix('/').unwrap_or(t);
    if t != ENDPOINT {
        return Err(BotError::NotLoopback(e.to_string()));
    }
    let parsed = lillith_mind::llm::local_base(t)
        .map_err(|_| BotError::NotLoopback(e.to_string()))?;
    let host_port = parsed
        .strip_prefix("http://")
        .ok_or_else(|| BotError::NotLoopback(e.to_string()))?;
    let addrs: Vec<_> = host_port
        .to_socket_addrs()
        .map_err(|_| BotError::NotLoopback(e.to_string()))?
        .collect();
    if addrs.is_empty() || !addrs.iter().all(|a| a.ip().is_loopback()) {
        return Err(BotError::NotLoopback(e.to_string()));
    }
    Ok(ENDPOINT)
}

/// A model alias: 1..=128 of `[A-Za-z0-9._:-]` (a GGUF file *name*, never a
/// path; it is only sent as the request's `model` string).
pub fn check_alias(a: &str) -> Result<(), BotError> {
    let ok = !a.is_empty()
        && a.len() <= MAX_ALIAS
        && !a.starts_with('.')
        && a.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(BotError::BadAlias(a.to_string()))
    }
}

/// A scope entry: a relative path inside the project sandbox (`.` = all
/// of it), no `..`, not absolute, at most 256 bytes.
pub fn check_scope_entry(e: &str) -> Result<(), BotError> {
    let p = std::path::Path::new(e);
    let ok = !e.trim().is_empty()
        && e.len() <= 256
        && !e.contains('\0')
        && !p.is_absolute()
        && !p.has_root()
        && p.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        });
    if ok {
        Ok(())
    } else {
        Err(BotError::BadScope(e.to_string()))
    }
}

/// A bot id: 1..=64 of `[a-z0-9_-]` (used in file names and audit lines).
pub fn check_id(id: &str) -> Result<(), BotError> {
    let ok = !id.is_empty()
        && id.len() <= MAX_NAME
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(BotError::BadName(id.to_string()))
    }
}

/// Where a task is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Pending,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl TaskState {
    pub fn word(self) -> &'static str {
        match self {
            TaskState::Pending => "pending",
            TaskState::Running => "running",
            TaskState::Done => "done",
            TaskState::Failed => "failed",
            TaskState::Cancelled => "cancelled",
        }
    }

    fn from_word(w: &str) -> Option<Self> {
        Some(match w {
            "pending" => TaskState::Pending,
            "running" => TaskState::Running,
            "done" => TaskState::Done,
            "failed" => TaskState::Failed,
            "cancelled" => TaskState::Cancelled,
            _ => return None,
        })
    }
}

/// One task on a bot's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub goal_id: String,
    pub title: String,
    pub state: TaskState,
    pub attempts: u32,
    /// The bot's last answer or the last error (short).
    pub result: String,
}

impl Task {
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "goal": self.goal_id, "title": self.title,
               "state": self.state.word(), "attempts": self.attempts, "result": self.result})
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(String::from);
        let mut state = TaskState::from_word(&s("state")?)?;
        // A task that was running when the app died did not finish.
        if state == TaskState::Running {
            state = TaskState::Pending;
        }
        Some(Self {
            id: s("id")?,
            goal_id: s("goal").unwrap_or_default(),
            title: s("title")?,
            state,
            attempts: v
                .get("attempts")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(u64::from(u32::MAX)) as u32,
            result: s("result").unwrap_or_default(),
        })
    }
}

/// A swarm bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bot {
    pub id: String,
    pub name: String,
    pub persona: String,
    pub instructions: String,
    pub toolset: Toolset,
    pub model: ModelSpec,
    /// The files and folders (relative to the project sandbox) this bot may
    /// edit without asking. An edit anywhere else needs Ko's click on the
    /// plan card; an empty scope means every edit needs a click.
    pub scope: Vec<String>,
    pub enabled: bool,
    /// Short notes the bot keeps between tasks (newest last).
    pub memory: Vec<String>,
    pub tasks: Vec<Task>,
}

impl Bot {
    /// A checked bot with an empty memory and task list.
    pub fn new(id: &str, name: &str, toolset: Toolset) -> Result<Self, BotError> {
        let b = Self {
            id: id.into(),
            name: name.into(),
            persona: String::new(),
            instructions: String::new(),
            toolset,
            model: ModelSpec::default(),
            scope: Vec::new(),
            enabled: true,
            memory: Vec::new(),
            tasks: Vec::new(),
        };
        b.check()?;
        Ok(b)
    }

    /// Sets the model alias (checked).
    pub fn with_alias(mut self, alias: &str) -> Result<Self, BotError> {
        check_alias(alias)?;
        self.model.alias = Some(alias.into());
        Ok(self)
    }

    /// Sets the file scope (checked).
    pub fn with_scope(mut self, scope: &[&str]) -> Result<Self, BotError> {
        self.scope = scope.iter().map(|s| s.to_string()).collect();
        self.check()?;
        Ok(self)
    }

    /// Every field rule ([`check_id`], [`check_endpoint`], [`check_alias`],
    /// [`check_scope_entry`], lengths).
    pub fn check(&self) -> Result<(), BotError> {
        check_id(&self.id)?;
        if self.name.trim().is_empty() || self.name.chars().count() > MAX_NAME {
            return Err(BotError::BadName(self.name.clone()));
        }
        if self.persona.len() > MAX_TEXT {
            return Err(BotError::TooLong("persona"));
        }
        if self.instructions.len() > MAX_TEXT {
            return Err(BotError::TooLong("instructions"));
        }
        check_endpoint(&self.model.endpoint)?;
        if let Some(a) = &self.model.alias {
            check_alias(a)?;
        }
        if self.scope.len() > MAX_SCOPE {
            return Err(BotError::TooLong("scope"));
        }
        for e in &self.scope {
            check_scope_entry(e)?;
        }
        Ok(())
    }

    /// Adds a memory note (one line, capped; oldest drop first).
    pub fn remember(&mut self, note: &str) {
        let clean = super::redact::redact_text(note);
        let n: String = lillith_core::launch_audit::one_column(&clean)
            .chars()
            .take(400)
            .collect();
        if n.trim().is_empty() {
            return;
        }
        self.memory.push(n);
        let over = self.memory.len().saturating_sub(MAX_MEMORY);
        self.memory.drain(..over);
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id, "name": self.name, "persona": self.persona,
            "instructions": self.instructions, "toolset": self.toolset.to_json(),
            "model": {"endpoint": self.model.endpoint, "alias": self.model.alias},
            "scope": self.scope, "enabled": self.enabled, "memory": self.memory,
            "tasks": self.tasks.iter().map(Task::to_json).collect::<Vec<_>>(),
        })
    }

    /// Parses and [`Self::check`]s a stored bot.
    pub fn from_json(v: &Value) -> Result<Self, BotError> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let model = v.get("model").cloned().unwrap_or(Value::Null);
        let b = Self {
            id: s("id"),
            name: s("name"),
            persona: s("persona"),
            instructions: s("instructions"),
            toolset: Toolset::from_json(v.get("toolset").unwrap_or(&Value::Null)),
            model: ModelSpec {
                endpoint: model
                    .get("endpoint")
                    .and_then(Value::as_str)
                    .unwrap_or(ENDPOINT)
                    .to_string(),
                alias: model.get("alias").and_then(Value::as_str).map(String::from),
            },
            // Schema 1 files have no scope: empty, so every edit asks.
            scope: v
                .get("scope")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|m| m.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            memory: v
                .get("memory")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|m| m.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            tasks: v
                .get("tasks")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Task::from_json).collect())
                .unwrap_or_default(),
        };
        b.check()?;
        Ok(b)
    }
}
