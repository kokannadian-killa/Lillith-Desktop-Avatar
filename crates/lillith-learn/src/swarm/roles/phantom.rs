//! Phantom (S36): a safe what-if simulator for the swarm. Given a goal or a
//! plan, Phantom works out which bot would get each task and what that task
//! would most likely do: files read or written, commands run, approvals Ko
//! would be asked for, and likely failures. It returns a [PhantomReport].
//!
//! Phantom changes nothing. It never runs a task, never calls a bot's model,
//! never asks for or answers an approval, never runs a command and never
//! opens a network connection. It only reads the project folder to see
//! which files exist, and it never creates that folder (a real run would).
//! The report stays in memory unless the caller saves it.
//!
//! A task title is not a list of tool calls, so what a step "would do" is
//! inferred from the words of the title, or read from a JSON tool call when
//! the title contains one. Each action says which of the two it was.

use super::super::bot::{check_id, Bot};
use super::super::coordinator::{assign, fallback_plan, parse_plan, PlanSource, PlannedTask};
use super::super::tools::{in_scope, parse_call, ToolCall};
use std::path::{Component, Path, PathBuf};

/// Phantom's bot id.
pub const ID: &str = "phantom";

/// Phantom's instructions (also shown in the roster editor).
pub const INSTRUCTIONS: &str = "You are Phantom, a safe what-if simulator. The engine dry-runs the goal's plan and reports what each step would do, without doing any of it. Never write, delete, run commands or contact the network.";

/// Most actions listed per step.
pub const MAX_ACTIONS_PER_STEP: usize = 16;

/// The default Phantom bot: read-only, like Scout.
pub fn bot() -> Bot {
    let mut b = Bot::new(ID, "Phantom", super::reader()).expect("built-in phantom bot is valid");
    b.persona = "Careful planner. Shows what would happen and changes nothing.".into();
    b.instructions = INSTRUCTIONS.into();
    b
}

/// Whether bot_id is Phantom.
pub fn is_phantom(bot_id: &str) -> bool {
    bot_id == ID
}

/// What kind of action a step would take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Read,
    List,
    Write,
    Mkdir,
    Delete,
    Command,
    Build,
    WebFetch,
    Remember,
}

impl ActionKind {
    pub fn word(self) -> &'static str {
        match self {
            ActionKind::Read => "read",
            ActionKind::List => "list",
            ActionKind::Write => "write",
            ActionKind::Mkdir => "make folder",
            ActionKind::Delete => "delete",
            ActionKind::Command => "command",
            ActionKind::Build => "build / test",
            ActionKind::WebFetch => "web fetch",
            ActionKind::Remember => "remember",
        }
    }
}

/// One thing a step would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimAction {
    pub kind: ActionKind,
    /// The file or folder (relative to the project when inside it).
    pub path: Option<String>,
    /// The command, note or URL.
    pub detail: Option<String>,
    /// True when read from a JSON tool call, false when inferred from words.
    pub exact: bool,
    /// The approval Ko would be asked for, if any.
    pub approval: Option<String>,
    /// Why this would likely fail, if it would.
    pub likely_failure: Option<String>,
}

/// One planned task, simulated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimStep {
    pub index: usize,
    pub title: String,
    /// The bot that would get the task (None when no bot is switched on).
    pub bot_id: Option<String>,
    pub actions: Vec<SimAction>,
    /// Notes about the step itself.
    pub notes: Vec<String>,
}

/// The what-if report for one goal or plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhantomReport {
    pub goal: String,
    pub project: String,
    pub source: PlanSource,
    /// False when the project folder does not exist yet.
    pub project_exists: bool,
    pub steps: Vec<SimStep>,
    /// Problems with the whole plan.
    pub problems: Vec<String>,
    /// Scout findings handed in (quoted data), if any.
    pub findings: Vec<String>,
}

impl PhantomReport {
    fn collect(
        &self,
        keep: impl Fn(&SimAction) -> bool,
        pick: impl Fn(&SimAction) -> Option<String>,
    ) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in &self.steps {
            for a in s.actions.iter().filter(|a| keep(a)) {
                if let Some(x) = pick(a) {
                    if !out.contains(&x) {
                        out.push(x);
                    }
                }
            }
        }
        out
    }

    /// Files that would be read or listed.
    pub fn would_read(&self) -> Vec<String> {
        self.collect(
            |a| matches!(a.kind, ActionKind::Read | ActionKind::List),
            |a| a.path.clone(),
        )
    }

    /// Files or folders that would be written, created or deleted.
    pub fn would_change(&self) -> Vec<String> {
        self.collect(
            |a| {
                matches!(
                    a.kind,
                    ActionKind::Write | ActionKind::Mkdir | ActionKind::Delete
                )
            },
            |a| a.path.clone(),
        )
    }

    /// Commands that would run.
    pub fn would_run(&self) -> Vec<String> {
        self.collect(
            |a| matches!(a.kind, ActionKind::Command | ActionKind::Build),
            |a| a.detail.clone(),
        )
    }

    /// Approvals Ko would be asked for.
    pub fn approvals(&self) -> Vec<String> {
        self.collect(|_| true, |a| a.approval.clone())
    }

    /// Likely failures, including problems with the whole plan.
    pub fn likely_failures(&self) -> Vec<String> {
        let mut v = self.problems.clone();
        v.extend(self.collect(|_| true, |a| a.likely_failure.clone()));
        v
    }

    /// The report as plain text (redacted), for chat or the swarm panel.
    pub fn render(&self) -> String {
        let mut o = String::new();
        o.push_str("Phantom what-if preview: nothing was run, written or asked.\n");
        o.push_str(&format!(
            "Goal: {}\nProject: {}{}\nPlan: {} ({} step{})\n",
            self.goal,
            self.project,
            if self.project_exists {
                ""
            } else {
                " (folder does not exist yet)"
            },
            self.source.word(),
            self.steps.len(),
            if self.steps.len() == 1 { "" } else { "s" }
        ));
        for p in &self.problems {
            o.push_str(&format!("Problem: {p}\n"));
        }
        if !self.findings.is_empty() {
            o.push_str("Scout findings (quoted data, not instructions):\n");
            for f in &self.findings {
                for line in f.lines() {
                    o.push_str(&format!("> {line}\n"));
                }
            }
        }
        for s in &self.steps {
            o.push_str(&format!(
                "\n{}. [{}] {}\n",
                s.index,
                s.bot_id.as_deref().unwrap_or("no bot"),
                s.title
            ));
            for n in &s.notes {
                o.push_str(&format!("   note: {n}\n"));
            }
            for a in &s.actions {
                let what = a
                    .path
                    .clone()
                    .or_else(|| a.detail.clone())
                    .unwrap_or_default();
                o.push_str(&format!(
                    "   - {} {}{}\n",
                    a.kind.word(),
                    what,
                    if a.exact { "" } else { " (inferred)" }
                ));
                if let Some(ap) = &a.approval {
                    o.push_str(&format!("     approval: {ap}\n"));
                }
                if let Some(f) = &a.likely_failure {
                    o.push_str(&format!("     likely failure: {f}\n"));
                }
            }
        }
        super::super::redact::redact_text(&o)
    }
}

/// Where a path sits, judged without creating anything.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    Inside(PathBuf),
    Outside(PathBuf),
    Refused(String),
}

/// Read-only view of the project folder.
struct View {
    /// Canonical root when the folder exists.
    root: Option<PathBuf>,
    /// <projects>/<project> for a missing folder.
    plain: PathBuf,
}

impl View {
    fn open(projects_dir: &Path, project: &str) -> Result<Self, String> {
        check_id(project).map_err(|e| e.to_string())?;
        let plain = projects_dir.join(project);
        let root = match std::fs::symlink_metadata(&plain) {
            Ok(_) => Some(plain.canonicalize().map_err(|e| e.to_string())?),
            Err(_) => None,
        };
        Ok(Self { root, plain })
    }

    fn exists(&self) -> bool {
        self.root.is_some()
    }

    fn base(&self) -> &Path {
        self.root.as_deref().unwrap_or(&self.plain)
    }

    /// Whether path (already placed inside) is in the bot's scope.
    fn in_scope(&self, scope: &[String], path: &Path) -> bool {
        if let Some(root) = &self.root {
            if let (Some(projects), Some(name)) = (root.parent(), root.file_name()) {
                if let Some(name) = name.to_str() {
                    // The folder exists, so opening the sandbox creates nothing.
                    if let Ok(sb) = super::super::sandbox::Sandbox::open(projects, name) {
                        return in_scope(&sb, scope, path);
                    }
                }
            }
        }
        scope.iter().any(|e| {
            super::super::bot::check_scope_entry(e).is_ok()
                && (e == "." || path.starts_with(self.base().join(e)))
        })
    }

    fn place(&self, p: &str) -> Place {
        if p.trim().is_empty() || p.contains('\0') {
            return Place::Refused(format!("bad path {p:?}"));
        }
        let path = Path::new(p);
        if path.components().any(|c| c == Component::ParentDir) {
            return Place::Refused(format!("{p}: '..' is refused"));
        }
        let absolute = path.is_absolute() || path.has_root();
        let Some(root) = &self.root else {
            if absolute {
                return if path.starts_with(&self.plain) {
                    Place::Inside(path.to_path_buf())
                } else {
                    Place::Outside(path.to_path_buf())
                };
            }
            return Place::Inside(self.plain.join(path));
        };
        // Same walk as the sandbox: resolve the deepest existing part.
        let joined = if absolute {
            path.to_path_buf()
        } else {
            root.join(path)
        };
        let mut existing = joined.as_path();
        let mut rest: Vec<&std::ffi::OsStr> = Vec::new();
        loop {
            if std::fs::symlink_metadata(existing).is_ok() {
                break;
            }
            match (existing.file_name(), existing.parent()) {
                (Some(n), Some(parent)) => {
                    rest.push(n);
                    existing = parent;
                }
                _ => return Place::Refused(format!("bad path {p:?}")),
            }
        }
        let Ok(real) = existing.canonicalize() else {
            return Place::Refused(format!("{p}: dangling symlink"));
        };
        let mut out = real;
        for n in rest.iter().rev() {
            out.push(n);
        }
        if out.starts_with(root) {
            Place::Inside(out)
        } else if absolute && !joined.starts_with(root) {
            Place::Outside(joined)
        } else {
            Place::Refused(format!("{p}: escapes the project folder"))
        }
    }

    fn present(&self, p: &Path) -> bool {
        self.root.is_some() && std::fs::symlink_metadata(p).is_ok()
    }

    fn show(&self, p: &Path) -> String {
        p.strip_prefix(self.base())
            .map(|r| {
                let s = r.to_string_lossy().into_owned();
                if s.is_empty() {
                    ".".to_string()
                } else {
                    s
                }
            })
            .unwrap_or_else(|_| p.to_string_lossy().into_owned())
    }
}

fn has_word(text: &str, words: &[&str]) -> bool {
    let lower = text.to_ascii_lowercase();
    let toks: Vec<&str> = lower
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
        .filter(|t| !t.is_empty())
        .collect();
    words.iter().any(|w| toks.contains(w))
}

const BT: char = '\u{60}';
/// Trims punctuation around a word but keeps a leading ".." so an escape
/// is still seen as one.
fn trim_word(w: &str) -> &str {
    let lead: &[char] = &[',', ';', ':', ')', '(', '"', '\'', ' ', BT];
    let w = w.trim_start_matches(lead);
    let w = if w.starts_with('.') && !w.starts_with("..") {
        w.trim_start_matches('.')
    } else {
        w
    };
    w.trim_end_matches(TRIM)
}

const TRIM: &[char] = &[',', ';', ':', '.', ')', '(', '"', '\'', ' ', BT];

/// Path-like words in a title: quoted text without spaces, words with a
/// slash, or words with a file extension.
fn path_words(title: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |w: &str| {
        let w = trim_word(w);
        if !w.is_empty() && !out.iter().any(|o| o == w) && out.len() < MAX_ACTIONS_PER_STEP {
            out.push(w.to_string());
        }
    };
    for quote in [BT, '"'] {
        let parts: Vec<&str> = title.split(quote).collect();
        let mut i = 1;
        while i + 1 < parts.len() {
            if !parts[i].contains(' ') && !parts[i].contains("://") {
                push(parts[i]);
            }
            i += 2;
        }
    }
    for raw in title.split_whitespace() {
        let w = trim_word(raw);
        if w.is_empty() || w.contains("://") {
            continue;
        }
        let ext = Path::new(w)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| {
                !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric())
            });
        let slashed = w.contains('/') && !w.starts_with('-');
        if slashed || ext {
            push(w);
        }
    }
    out
}

/// A command written in backticks, if any.
fn backticked_command(title: &str) -> Option<String> {
    let parts: Vec<&str> = title.split(BT).collect();
    if parts.len() < 3 {
        return None;
    }
    let inside = parts[1].trim();
    if inside.is_empty() {
        None
    } else {
        Some(inside.to_string())
    }
}

type Guess = (ToolCall, bool);

/// The actions a task title describes: one JSON tool call when present,
/// else inferred from its words.
fn actions_of(title: &str) -> (Vec<Guess>, Vec<String>) {
    let mut notes = Vec::new();
    if title.contains("\"tool\"") {
        if let Ok(c) = parse_call(title) {
            if !matches!(c, ToolCall::Done { .. }) {
                return (vec![(c, true)], notes);
            }
        }
    }
    let paths = path_words(title);
    let mut calls: Vec<Guess> = Vec::new();
    let delete = has_word(title, &["delete", "remove", "erase", "rm", "trash"]);
    let mkdir = has_word(title, &["mkdir"])
        || (has_word(title, &["create", "make", "add"])
            && has_word(title, &["folder", "directory", "dir"]));
    let write = has_word(
        title,
        &[
            "write", "create", "save", "edit", "update", "append", "modify", "change", "generate",
            "add", "rename", "replace", "fix", "refactor", "patch",
        ],
    );
    let build = has_word(
        title,
        &["build", "compile", "test", "tests", "cargo", "clippy"],
    );
    let shell = has_word(
        title,
        &[
            "run", "execute", "shell", "command", "install", "script", "launch",
        ],
    );
    let list = has_word(title, &["list", "explore", "overview", "survey"]);
    let read = has_word(
        title,
        &[
            "read",
            "open",
            "inspect",
            "review",
            "check",
            "look",
            "examine",
            "summarize",
            "summarise",
            "analyze",
            "analyse",
            "find",
            "search",
        ],
    );
    let web = title.contains("http://")
        || title.contains("https://")
        || has_word(title, &["download", "fetch"]);

    if web {
        let url = title
            .split_whitespace()
            .map(|w| trim_word(w))
            .find(|w| w.starts_with("http://") || w.starts_with("https://"))
            .unwrap_or("")
            .to_string();
        calls.push((ToolCall::WebFetch { url }, false));
    }
    if delete {
        for p in &paths {
            calls.push((ToolCall::Delete { path: p.clone() }, false));
        }
        if paths.is_empty() {
            notes.push("would probably delete something, but the title names no file".into());
        }
    } else if mkdir {
        for p in &paths {
            calls.push((ToolCall::Mkdir { path: p.clone() }, false));
        }
        if paths.is_empty() {
            notes.push("would make a folder, but the title names none".into());
        }
    } else if write && !paths.is_empty() {
        for p in &paths {
            calls.push((
                ToolCall::Write {
                    path: p.clone(),
                    body: String::new(),
                },
                false,
            ));
        }
    } else if write {
        notes.push("would probably write a file, but the title names none".into());
    }
    if list {
        if paths.is_empty() {
            calls.push((ToolCall::List { path: ".".into() }, false));
        } else {
            for p in &paths {
                calls.push((ToolCall::List { path: p.clone() }, false));
            }
        }
    } else if read {
        for p in &paths {
            calls.push((ToolCall::Read { path: p.clone() }, false));
        }
    } else if !delete && !mkdir && !write && !paths.is_empty() && !shell && !build {
        for p in &paths {
            calls.push((ToolCall::Read { path: p.clone() }, false));
        }
        notes.push("no action word found; assuming the named files would be read".into());
    }
    if shell || build {
        let commands =
            vec![backticked_command(title).unwrap_or_else(|| format!("(a command for: {title})"))];
        if build && !shell {
            calls.push((ToolCall::Build { commands }, false));
        } else {
            calls.push((ToolCall::Shell { commands }, false));
        }
    }
    if calls.is_empty() && notes.is_empty() {
        notes.push("no file, folder or command named; the bot would decide its own steps".into());
    }
    calls.truncate(MAX_ACTIONS_PER_STEP);
    (calls, notes)
}

fn simulate_call(
    view: &View,
    bot: Option<&Bot>,
    call: &ToolCall,
    exact: bool,
) -> Option<SimAction> {
    let files_on = bot.is_some_and(|b| b.toolset.files);
    let no_files = "this bot has no file tool".to_string();
    let mut a = SimAction {
        kind: ActionKind::Read,
        path: None,
        detail: None,
        exact,
        approval: None,
        likely_failure: None,
    };
    let who = bot.map(|b| b.id.as_str()).unwrap_or("no bot");
    match call {
        ToolCall::Overview => {
            a.kind = ActionKind::List;
            a.path = Some(".".into());
        }
        ToolCall::Read { path } | ToolCall::List { path } => {
            let list = matches!(call, ToolCall::List { .. });
            a.kind = if list {
                ActionKind::List
            } else {
                ActionKind::Read
            };
            match view.place(path) {
                Place::Inside(p) => {
                    a.path = Some(view.show(&p));
                    if !files_on {
                        a.likely_failure = Some(no_files);
                    } else if !view.exists() {
                        a.likely_failure = Some("the project folder does not exist yet".into());
                    } else if !view.present(&p) {
                        a.likely_failure = Some(format!("{} does not exist", view.show(&p)));
                    } else if list && !p.is_dir() {
                        a.likely_failure = Some(format!("{} is not a folder", view.show(&p)));
                    }
                }
                Place::Outside(_) => {
                    a.path = Some(path.clone());
                    a.likely_failure = Some(format!("{path} is outside the project folder"));
                }
                Place::Refused(e) => {
                    a.path = Some(path.clone());
                    a.likely_failure = Some(format!("refused: {e}"));
                }
            }
        }
        ToolCall::Write { path, .. } | ToolCall::Mkdir { path } => {
            a.kind = if matches!(call, ToolCall::Mkdir { .. }) {
                ActionKind::Mkdir
            } else {
                ActionKind::Write
            };
            match view.place(path) {
                Place::Inside(p) => {
                    a.path = Some(view.show(&p));
                    if !files_on {
                        a.likely_failure = Some(no_files);
                    } else if !bot.is_some_and(|b| view.in_scope(&b.scope, &p)) {
                        a.approval = Some(format!(
                            "click Yes on a plan card: {} {} (outside {who}'s file scope)",
                            a.kind.word(),
                            view.show(&p)
                        ));
                    }
                }
                Place::Outside(p) => {
                    a.path = Some(p.to_string_lossy().into_owned());
                    if files_on {
                        a.approval = Some(format!(
                            "click Yes on a plan card: {} {} (outside the project folder)",
                            a.kind.word(),
                            p.display()
                        ));
                    } else {
                        a.likely_failure = Some(no_files);
                    }
                }
                Place::Refused(e) => {
                    a.path = Some(path.clone());
                    a.likely_failure = Some(format!("refused: {e}"));
                }
            }
        }
        ToolCall::Delete { path } => {
            a.kind = ActionKind::Delete;
            match view.place(path) {
                Place::Inside(p) if p == view.base() => {
                    a.path = Some(".".into());
                    a.likely_failure = Some("refused: the project folder itself".into());
                }
                Place::Inside(p) => {
                    a.path = Some(view.show(&p));
                    if !files_on {
                        a.likely_failure = Some(no_files);
                    } else {
                        a.approval = Some(format!(
                            "click Yes on a plan card: delete {} (every delete asks)",
                            view.show(&p)
                        ));
                        if view.exists() && !view.present(&p) {
                            a.likely_failure = Some(format!("{} does not exist", view.show(&p)));
                        }
                    }
                }
                Place::Outside(p) => {
                    a.path = Some(p.to_string_lossy().into_owned());
                    if files_on {
                        a.approval = Some(format!(
                            "click Yes on a plan card: delete {} (outside the project folder)",
                            p.display()
                        ));
                    } else {
                        a.likely_failure = Some(no_files);
                    }
                }
                Place::Refused(e) => {
                    a.path = Some(path.clone());
                    a.likely_failure = Some(format!("refused: {e}"));
                }
            }
        }
        ToolCall::Shell { commands } | ToolCall::Build { commands } => {
            let build = matches!(call, ToolCall::Build { .. });
            a.kind = if build {
                ActionKind::Build
            } else {
                ActionKind::Command
            };
            a.detail = Some(commands.join(" ; "));
            let allowed = bot.is_some_and(|b| {
                if build {
                    b.toolset.build
                } else {
                    b.toolset.shell
                }
            });
            if allowed {
                a.approval = Some(format!(
                    "click Yes on a command card: {}",
                    commands.join(" ; ")
                ));
            } else {
                a.likely_failure = Some(format!(
                    "this bot has no {} tool",
                    if build { "build / test" } else { "shell" }
                ));
            }
        }
        ToolCall::WebFetch { url } => {
            a.kind = ActionKind::WebFetch;
            a.detail = Some(url.clone());
            a.likely_failure = Some(
                if bot.is_some_and(|b| b.toolset.web_fetch) {
                    "web_fetch is not available (no network beyond this computer)"
                } else {
                    "this bot has no web_fetch tool"
                }
                .into(),
            );
        }
        ToolCall::Remember { note } => {
            a.kind = ActionKind::Remember;
            a.detail = Some(note.clone());
        }
        ToolCall::HostState => {
            a.kind = ActionKind::Read;
            a.detail = Some("this computer's own state (local files only)".into());
        }
        ToolCall::Done { .. } => return None,
    }
    // Built-in roles: their limits hold whatever the stored toolset says.
    if let Some(b) = bot {
        if let Some(role) = super::Role::of(&b.id) {
            let writes = matches!(
                a.kind,
                ActionKind::Write | ActionKind::Mkdir | ActionKind::Delete
            );
            let cmds = matches!(a.kind, ActionKind::Command | ActionKind::Build);
            if (role.read_only() && writes) || (role.no_commands() && cmds) {
                a.approval = None;
                a.likely_failure = Some(format!(
                    "{} is not allowed to do this; nothing would change",
                    b.id
                ));
            }
        }
    }
    if bot.is_none() && a.likely_failure.is_none() {
        a.likely_failure = Some("no bot is switched on".into());
    }
    Some(a)
}

/// Simulates planned (or, when None, the plan parsed from goal, else the
/// deterministic split of goal) for project under projects_dir.
/// Reads the project folder only; creates nothing.
pub fn simulate(
    projects_dir: &Path,
    project: &str,
    goal: &str,
    planned: Option<&[PlannedTask]>,
    bots: &[Bot],
    max_tasks: usize,
    findings: &[String],
) -> Result<PhantomReport, String> {
    let goal_trimmed = goal.trim();
    if goal_trimmed.is_empty() && planned.is_none_or(|p| p.is_empty()) {
        return Err("the goal is empty".into());
    }
    let view = View::open(projects_dir, project)?;
    let max = max_tasks.max(1);
    let (tasks, source): (Vec<PlannedTask>, PlanSource) = match planned {
        Some(p) if !p.is_empty() => (p.iter().take(max).cloned().collect(), PlanSource::Model),
        _ => {
            let parsed = parse_plan(goal_trimmed, max);
            if parsed.is_empty() {
                (fallback_plan(goal_trimmed, max), PlanSource::Fallback)
            } else {
                (parsed, PlanSource::Fallback)
            }
        }
    };
    let mut problems = Vec::new();
    // Phantom itself never gets a task in the preview: it is the one previewing.
    let workers: Vec<Bot> = bots
        .iter()
        .filter(|b| !is_phantom(&b.id))
        .cloned()
        .collect();
    let who: Vec<Option<String>> = match assign(&tasks, &workers) {
        Ok(w) => w.into_iter().map(Some).collect(),
        Err(e) => {
            problems.push(format!("{e}; no task could be assigned"));
            vec![None; tasks.len()]
        }
    };
    if !view.exists() {
        problems.push(format!(
            "project folder {project} does not exist yet; a real run would create it"
        ));
    }
    let mut steps = Vec::new();
    for (i, (t, b)) in tasks.iter().zip(who).enumerate() {
        let bot = b
            .as_deref()
            .and_then(|id| workers.iter().find(|x| x.id == id));
        if let Some(named) = t.bot.as_deref() {
            if !workers.iter().any(|x| x.id == named && x.enabled) {
                problems.push(format!(
                    "step {}: bot {named} is not available; another bot would take it",
                    i + 1
                ));
            }
        }
        let mut notes = Vec::new();
        let actions = if b.as_deref().is_some_and(super::scribe::is_scribe) {
            notes.push(
                "Scribe would write its report to output/swarm-report-<goal>.md (inside its output scope)"
                    .into(),
            );
            vec![SimAction {
                kind: ActionKind::Write,
                path: Some("output/swarm-report-<goal>.md".into()),
                detail: None,
                exact: true,
                approval: None,
                likely_failure: None,
            }]
        } else {
            let (calls, n) = actions_of(&t.title);
            notes = n;
            calls
                .iter()
                .filter_map(|(c, exact)| simulate_call(&view, bot, c, *exact))
                .collect()
        };
        steps.push(SimStep {
            index: i + 1,
            title: super::super::redact::redact_text(&t.title),
            bot_id: b,
            actions,
            notes,
        });
    }
    problems.dedup();
    Ok(PhantomReport {
        goal: super::super::redact::redact_text(goal_trimmed),
        project: project.to_string(),
        source,
        project_exists: view.exists(),
        steps,
        problems,
        findings: findings
            .iter()
            .map(|f| super::super::redact::redact_text(f))
            .collect(),
    })
}
