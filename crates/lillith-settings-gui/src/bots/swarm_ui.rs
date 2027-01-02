//! Bots tab → Swarm (slice 2): state and controller for Lillith's local
//! bot swarm ([`lillith_learn::swarm`]).
//!
//! - The roster is the swarm [`BotStore`] (`<data>/swarm/bots.json`), loaded on
//!   open. A missing store is an empty roster; an unreadable one is shown as
//!   an error and left untouched (editing is off until it is fixed).
//! - **Run goal** builds a fresh [`Coordinator`] and a fresh stop token for
//!   each goal (so a goal can run again after Stop all or a kill-switch
//!   stop) and runs it on a background thread through a [`GoalRunner`]: the
//!   real one talks only to the loopback llama-server ([`LoopbackRunner`]);
//!   tests plug in a fake.
//! - Progress events feed the task board and a bounded live log (Clear only
//!   empties this view; the audit log is never touched).
//! - Gated steps (command batches, plans outside a bot's scope) come back as
//!   [`PendingCard`]s. The tab shows them on the Soul Contract card; only its
//!   primary-pointer Yes mints the click (in `tabs/bots.rs`), and
//!   [`SwarmUi::approve`] refuses a click minted for any other card. Keys,
//!   typed or spoken yes never approve.
//! - **Stop all** cancels the goal's stop token: every bot and every queued
//!   model request ends, cards are dropped. The safeword ("red") only hushes
//!   speech and is not wired here.

use egui::RichText;
use lillith_core::access::plan::PlanApproval;
use lillith_core::soul_contract::{card_safe, ClickConfirm, PendingAction, SoulContract};
use lillith_learn::swarm::{
    self, ApprovalOutcome, ApprovalRequest, Approvals, BatchAnswer, BatchRequest, Bot, BotStore,
    Cancel, Coordinator, GoalReport, SwarmConfig, SwarmEvent, Toolset,
};
use lillith_learn::swarm_templates as tpl;
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[path = "swarm_counters.rs"]
pub mod counters;
#[path = "swarm_phantom_ui.rs"]
pub mod phantom_ui;
#[path = "swarm_results_ui.rs"]
pub mod results;

/// Live log lines kept in memory.
pub const LOG_CAP: usize = 500;
/// How often a waiting card re-checks the stop token.
const CARD_POLL: Duration = Duration::from_millis(50);
/// File in the swarm store folder holding the lifespan setting (minutes).
pub const LIMITS_FILE: &str = "limits.txt";

/// Reads the lifespan (minutes) saved in `store_dir`; the default when
/// missing or unreadable, clamped to 1 minute..=the hard upper bound.
pub fn load_limit_minutes(store_dir: &Path) -> u64 {
    let def = swarm::DEFAULT_TIME_LIMIT.as_secs() / 60;
    let max = swarm::MAX_TIME_LIMIT.as_secs() / 60;
    std::fs::read_to_string(store_dir.join(LIMITS_FILE))
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.trim().strip_prefix("time_limit_minutes="))
                .and_then(|v| v.trim().parse::<u64>().ok())
        })
        .map_or(def, |m| m.clamp(1, max))
}

/// Saves the lifespan (minutes), clamped to 1 minute..=the hard upper bound.
pub fn save_limit_minutes(store_dir: &Path, minutes: u64) -> Result<u64, String> {
    let m = minutes.clamp(1, swarm::MAX_TIME_LIMIT.as_secs() / 60);
    std::fs::create_dir_all(store_dir).map_err(|e| e.to_string())?;
    std::fs::write(
        store_dir.join(LIMITS_FILE),
        format!(
            "time_limit_minutes={m}
"
        ),
    )
    .map_err(|e| e.to_string())?;
    Ok(m)
}

/// Default project sandbox name.
pub const DEFAULT_PROJECT: &str = "default";

/// Where a task on the board is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardStatus {
    Queued,
    Running,
    Retrying,
    WaitingApproval,
    Done,
    Failed,
    Stopped,
    /// S27: this one task was cancelled from the board.
    Cancelled,
}

impl BoardStatus {
    pub fn label(self) -> &'static str {
        match self {
            BoardStatus::Queued => "Queued",
            BoardStatus::Running => "Running",
            BoardStatus::Retrying => "Retrying",
            BoardStatus::WaitingApproval => "Waiting approval",
            BoardStatus::Done => "Done",
            BoardStatus::Failed => "Failed",
            BoardStatus::Stopped => "Stopped",
            BoardStatus::Cancelled => "Cancelled",
        }
    }

    pub fn finished(self) -> bool {
        matches!(
            self,
            BoardStatus::Done | BoardStatus::Failed | BoardStatus::Stopped | BoardStatus::Cancelled
        )
    }

    fn color(self) -> egui::Color32 {
        c32(match self {
            BoardStatus::Done => pal::TEXT,
            BoardStatus::Failed | BoardStatus::Stopped | BoardStatus::Cancelled => pal::BLOOD_NEON,
            _ => pal::TEXT_DIM,
        })
    }
}

/// One task card on the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardTask {
    pub id: String,
    pub title: String,
    pub bot_id: String,
    pub status: BoardStatus,
    pub attempts: u32,
    /// The last output or error (short).
    pub latest: String,
}

/// One live log line (`at` = time since the panel opened).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub at: Duration,
    pub text: String,
}

impl LogLine {
    pub fn render(&self) -> String {
        let s = self.at.as_secs();
        format!("+{:02}:{:02}  {}", s / 60, s % 60, self.text)
    }
}

/// What a gated step is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    /// A command batch: one click runs every listed command, in order.
    Batch,
    /// A plan (edit outside the bot's scope, trash, …).
    Plan,
}

/// Maximum number of recently written file names shown inline on a batch card
/// before summarizing the remainder with an explicit count (nothing is hidden silently).
const MAX_INLINE_RECENT_WRITES: usize = 20;

/// A gated step waiting for Ko's click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCard {
    pub kind: CardKind,
    pub bot_id: String,
    pub task_id: String,
    pub summary: String,
    /// Every command / plan item, in order, escaped, one per line.
    pub lines: Vec<String>,
    /// Files this bot recently wrote in this task, escaped (shown on batch cards; QA L1).
    pub recent_writes: Vec<String>,
    /// The value the click must carry (the batch's or plan's fingerprint).
    pub fingerprint: u64,
}

impl PendingCard {
    /// The card detail: every line numbered, escaped, plus any files this bot
    /// recently wrote (with an explicit count if the list is long).
    pub fn detail(&self) -> String {
        let mut s = format!(
            "Bot {} · task {}\n",
            one_line(&self.bot_id),
            one_line(&self.task_id)
        );
        for (i, l) in self.lines.iter().enumerate() {
            s.push_str(&format!("\n{}. {}", i + 1, l));
        }
        if !self.recent_writes.is_empty() {
            let total = self.recent_writes.len();
            s.push_str(&format!(
                "\n\nRecently written by this bot ({total} file(s)):"
            ));
            for w in self.recent_writes.iter().take(MAX_INLINE_RECENT_WRITES) {
                s.push_str(&format!("\n  - {}", one_line(w)));
            }
            if total > MAX_INLINE_RECENT_WRITES {
                let more = total - MAX_INLINE_RECENT_WRITES;
                s.push_str(&format!(
                    "\n  … and {more} more ({total} recently written files total)"
                ));
            }
        }
        card_safe(&s)
    }
}

/// One line of card text: hidden characters shown visibly and line breaks
/// escaped, so one command can never look like two.
pub fn one_line(s: &str) -> String {
    card_safe(s).replace('\n', "\\n").replace('\r', "\\r")
}

enum CardAnswer {
    Click(ClickConfirm),
    Deny,
}

struct CardMsg {
    card: PendingCard,
    reply: Sender<CardAnswer>,
}

/// The swarm's approval surface: hands cards to the panel and waits for the
/// answer (or the stop token). Plans run only through
/// [`SoulContract::approve_plan`] with the clicked token.
pub struct UiApprovals {
    tx: Mutex<Sender<CardMsg>>,
    audit: Option<PathBuf>,
}

const STOPPED: &str = "stopped";

impl UiApprovals {
    fn wait(&self, card: PendingCard, cancel: &Cancel) -> Result<CardAnswer, &'static str> {
        let (reply, rx) = mpsc::channel();
        let sent = self
            .tx
            .lock()
            .map(|t| t.send(CardMsg { card, reply }).is_ok())
            .unwrap_or(false);
        if !sent {
            return Err("the Bots panel is closed");
        }
        loop {
            if cancel.is_cancelled() {
                return Err(STOPPED);
            }
            match rx.recv_timeout(CARD_POLL) {
                Ok(a) => return Ok(a),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(if cancel.is_cancelled() {
                        STOPPED
                    } else {
                        "the card was dropped"
                    })
                }
            }
        }
    }
}

impl Approvals for UiApprovals {
    fn submit_batch(&self, req: BatchRequest, cancel: &Cancel) -> BatchAnswer {
        let recent_writes: Vec<String> = req
            .batch
            .recent_writes()
            .iter()
            .map(|p| one_line(p))
            .collect();
        let writes_note = if recent_writes.is_empty() {
            String::new()
        } else {
            format!("; {} recently written file(s)", recent_writes.len())
        };
        let card = PendingCard {
            kind: CardKind::Batch,
            bot_id: req.bot_id.clone(),
            task_id: req.task_id.clone(),
            summary: format!(
                "Run {} command(s) in {} (sandboxed, no network, scrubbed env; each up to {} s{}), in this order",
                req.batch.commands().len(),
                one_line(&req.batch.cwd().display().to_string()),
                req.batch.timeout_s(),
                writes_note,
            ),
            lines: req.batch.commands().iter().map(|c| one_line(c)).collect(),
            recent_writes,
            fingerprint: req.batch.click_fingerprint(),
        };
        match self.wait(card, cancel) {
            Ok(CardAnswer::Click(c)) => BatchAnswer::Clicked(c),
            Ok(CardAnswer::Deny) => BatchAnswer::Declined,
            Err(STOPPED) => BatchAnswer::Cancelled,
            Err(e) => BatchAnswer::Unavailable(format!("{e}; nothing ran")),
        }
    }

    fn submit(&self, req: ApprovalRequest, cancel: &Cancel) -> ApprovalOutcome {
        let plan = req.plan.clone();
        let card = PendingCard {
            kind: CardKind::Plan,
            bot_id: req.bot_id.clone(),
            task_id: req.task_id.clone(),
            summary: one_line(&plan.totals(None)),
            lines: plan.items.iter().map(|i| one_line(&i.line)).collect(),
            recent_writes: Vec::new(),
            fingerprint: plan.fingerprint,
        };
        let mut sc = SoulContract::new(self.audit.clone());
        match self.wait(card, cancel) {
            Ok(CardAnswer::Click(c)) => {
                let id = sc.request(PendingAction::Plan { plan: plan.clone() });
                match sc.approve_plan(id, PlanApproval::all(&plan).clicked(c), None) {
                    Ok(done) => ApprovalOutcome::Ran(done.output.unwrap_or_else(|| "done".into())),
                    // A permanent delete needs the typed phrase, which this
                    // panel does not take: nothing ran.
                    Err(e) => ApprovalOutcome::Unavailable(format!("{e}")),
                }
            }
            Ok(CardAnswer::Deny) => {
                let id = sc.request(PendingAction::Plan { plan });
                let _ = sc.deny(id);
                ApprovalOutcome::Declined
            }
            Err(STOPPED) => ApprovalOutcome::Cancelled,
            Err(e) => ApprovalOutcome::Unavailable(format!("{e}; nothing ran")),
        }
    }
}

/// One goal run, as handed to a [`GoalRunner`].
pub struct RunJob {
    pub store_dir: PathBuf,
    pub cfg: SwarmConfig,
    pub project: String,
    pub goal: String,
    pub events: Sender<SwarmEvent>,
    pub cancel: Cancel,
    pub approvals: Arc<dyn Approvals>,
    /// S27: per-task cancel tokens of this run.
    pub controls: swarm::control::TaskControls,
}

/// Runs one goal (on a background thread).
pub trait GoalRunner: Send + Sync {
    fn run(&self, job: RunJob) -> Result<GoalReport, String>;
}

/// The real runner: a fresh [`Coordinator`] per goal over the loopback
/// llama-server (`http://127.0.0.1:8080` only; one model, requests queued).
pub struct LoopbackRunner {
    pub chat: lillith_core::config::ChatConfig,
}

impl GoalRunner for LoopbackRunner {
    fn run(&self, job: RunJob) -> Result<GoalReport, String> {
        let store = BotStore::open(&job.store_dir).map_err(|e| e.to_string())?;
        let gate = lillith_learn::LlmGate::shared()
            .ok_or_else(|| "the model gate is unavailable (no data dir)".to_string())?;
        let llm = swarm::LocalLlm::new(&self.chat, gate).map_err(|e| format!("{e:?}"))?;
        let queue = Arc::new(swarm::LlmQueue::new(Arc::new(llm)));
        Coordinator::new(store, queue, job.approvals, job.cfg)
            .with_events(job.events)
            .with_cancel(job.cancel)
            .with_controls(job.controls)
            .run_goal(&job.project, &job.goal)
            .map_err(|e| e.to_string())
    }
}

/// The create / edit form.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BotForm {
    /// Empty = a new bot (id from the name).
    pub id: String,
    pub name: String,
    pub persona: String,
    pub instructions: String,
    pub files: bool,
    pub shell: bool,
    pub build: bool,
    /// Kept as saved; the fetch path is refused in this version.
    pub web_fetch: bool,
    /// One entry per line, relative to the project sandbox.
    pub scope: String,
    /// Empty = the chat model.
    pub alias: String,
    pub enabled: bool,
}

impl BotForm {
    pub fn new_bot() -> Self {
        let t = Toolset::coder();
        Self {
            files: t.files,
            shell: t.shell,
            build: t.build,
            enabled: true,
            ..Self::default()
        }
    }

    pub fn from_bot(b: &Bot) -> Self {
        Self {
            id: b.id.clone(),
            name: b.name.clone(),
            persona: b.persona.clone(),
            instructions: b.instructions.clone(),
            files: b.toolset.files,
            shell: b.toolset.shell,
            build: b.toolset.build,
            web_fetch: b.toolset.web_fetch,
            scope: b.scope.join("\n"),
            alias: b.model.alias.clone().unwrap_or_default(),
            enabled: b.enabled,
        }
    }

    /// The checked bot (memory and tasks kept from `old`).
    pub fn to_bot(&self, id: &str, old: Option<&Bot>) -> Result<Bot, String> {
        let toolset = Toolset {
            files: self.files,
            shell: self.shell,
            build: self.build,
            web_fetch: self.web_fetch,
        };
        let mut b = match old {
            Some(o) => o.clone(),
            None => Bot::new(id, self.name.trim(), toolset).map_err(|e| format!("{e:?}"))?,
        };
        b.name = self.name.trim().to_string();
        b.persona = self.persona.clone();
        b.instructions = self.instructions.clone();
        b.toolset = toolset;
        b.enabled = self.enabled;
        b.scope = self
            .scope
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        let alias = self.alias.trim();
        b.model.alias = None;
        if !alias.is_empty() {
            swarm::bot::check_alias(alias).map_err(|e| format!("{e:?}"))?;
            b.model.alias = Some(alias.to_string());
        }
        b.check().map_err(|e| format!("{e:?}"))?;
        Ok(b)
    }
}

/// A bot id from a name: `[a-z0-9-]`, unique among `taken`.
pub fn id_for(name: &str, taken: &[Bot]) -> String {
    let mut base: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    base = base.trim_matches('-').chars().take(48).collect();
    if base.is_empty() {
        base = "bot".into();
    }
    let mut id = base.clone();
    let mut n = 2;
    while taken.iter().any(|b| b.id == id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

struct Running {
    cancel: Cancel,
    controls: swarm::control::TaskControls,
    events: Receiver<SwarmEvent>,
    cards: Receiver<CardMsg>,
    done: Receiver<Result<GoalReport, String>>,
}

/// The Swarm section's state.
pub struct SwarmUi {
    store_dir: PathBuf,
    cfg: SwarmConfig,
    audit: Option<PathBuf>,
    store: Option<BotStore>,
    /// Load problems, shown in red.
    pub error: Option<String>,
    /// Last status line.
    pub status: String,
    pub form: BotForm,
    /// Index of the bot in the form (`None` = new).
    pub editing: Option<usize>,
    pub project: String,
    pub goal: String,
    pub board: Vec<BoardTask>,
    /// Saved swarm jobs: the folder holding them.
    tpl_dir: PathBuf,
    tpl_loaded: bool,
    tpl_saved: Vec<tpl::Template>,
    tpl_notes: Vec<String>,
    /// The picked saved job (or starter) and the values typed for its blanks.
    tpl_pick: Option<tpl::Template>,
    tpl_values: tpl::Values,
    /// Name for "Save goal as job".
    tpl_name: String,
    /// A saved job waiting for the delete confirmation: (id, name).
    tpl_delete: Option<(String, String)>,
    logs: VecDeque<LogLine>,
    pub log_filter: String,
    cards: VecDeque<(PendingCard, Sender<CardAnswer>)>,
    run: Option<Running>,
    runner: Arc<dyn GoalRunner>,
    opened: Instant,
    /// Lifespan in minutes shown in the panel (Settings > Bots > Swarm).
    pub limit_minutes: u64,
    /// The running goal's stop token timed out (logged once).
    timeout_logged: bool,
    /// Sandbox files (relative path, size, modified) when the goal started,
    /// to list the files it produced.
    results_before: results::Snapshot,
    /// The goal text of the running (or latest) goal.
    results_goal: String,
    /// Full results shown in the Bots tab.
    pub(crate) results_open: bool,
    /// Clock of the latest goal, for the live counters.
    pub(crate) counter_clock: counters::RunClock,
    /// S25: saved runs, newest first (read from `<store>/history/`).
    pub history: Vec<swarm::history::HistoryEntry>,
    /// S25: plain notes about skipped history entries.
    pub history_notes: Vec<String>,
    history_loaded: bool,
    /// S25: first entry shown on the current history page.
    pub history_page: usize,
    /// S25: the run opened in the read-only detail view (goal id).
    pub history_open: Option<String>,
    /// Phantom (S36): the latest what-if preview text, if shown.
    pub(crate) phantom_preview: Option<String>,
}

/// S25: saved runs shown per history page.
pub const HISTORY_PAGE: usize = 10;

impl SwarmUi {
    /// Opens the store under `store_dir` (`<data>/swarm`); never fails.
    pub fn open(
        store_dir: PathBuf,
        cfg: SwarmConfig,
        audit: Option<PathBuf>,
        runner: Arc<dyn GoalRunner>,
    ) -> Self {
        let mut s = Self {
            store_dir,
            cfg,
            audit,
            store: None,
            error: None,
            status: String::new(),
            form: BotForm::new_bot(),
            editing: None,
            project: DEFAULT_PROJECT.into(),
            goal: String::new(),
            board: Vec::new(),
            tpl_dir: tpl::default_dir().unwrap_or_else(|| PathBuf::from("templates")),
            tpl_loaded: false,
            tpl_saved: Vec::new(),
            tpl_notes: Vec::new(),
            tpl_pick: None,
            tpl_values: tpl::Values::new(),
            tpl_name: String::new(),
            tpl_delete: None,
            logs: VecDeque::new(),
            log_filter: String::new(),
            cards: VecDeque::new(),
            run: None,
            runner,
            opened: Instant::now(),
            limit_minutes: 30,
            timeout_logged: false,
            results_before: Default::default(),
            results_goal: String::new(),
            results_open: false,
            counter_clock: Default::default(),
            history: Vec::new(),
            history_notes: Vec::new(),
            history_loaded: false,
            history_page: 0,
            history_open: None,
            phantom_preview: None,
        };
        s.limit_minutes = load_limit_minutes(&s.store_dir);
        s.cfg.time_limit = Duration::from_secs(s.limit_minutes * 60);
        s.reload();
        s
    }

    /// The default: `<data>/swarm`, Lillith's audit log, the loopback model
    /// from `config`'s `[chat]`.
    pub fn from_config(config: &Path) -> Self {
        let data = lillith_core::config::data_dir()
            .unwrap_or_else(|| std::env::temp_dir().join("lillith-data"));
        let chat = lillith_core::config::Config::load(config)
            .map(|c| c.chat)
            .unwrap_or_default();
        let cfg = SwarmConfig::under(&data);
        let audit = Some(cfg.audit_log.clone());
        Self::open(
            data.join("swarm"),
            cfg,
            audit,
            Arc::new(LoopbackRunner { chat }),
        )
    }

    /// Re-reads the store (a broken file stays as it is; editing is off).
    pub fn reload(&mut self) {
        match BotStore::open(&self.store_dir) {
            Ok(s) => {
                self.store = Some(s);
                self.error = None;
            }
            Err(e) => {
                self.store = None;
                self.error = Some(format!(
                    "{e} ({}): left as it is; fix or move it aside to edit bots here",
                    self.store_dir.join(swarm::store::STORE_FILE).display()
                ));
            }
        }
    }

    pub fn bots(&self) -> &[Bot] {
        self.store.as_ref().map_or(&[], |s| s.bots())
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    /// Sets the lifespan (minutes), clamped to 1..=the hard upper bound
    /// (4 hours), saves it and applies it to the next goal.
    pub fn set_limit_minutes(&mut self, minutes: u64) -> Result<u64, String> {
        let m = save_limit_minutes(&self.store_dir, minutes)?;
        self.limit_minutes = m;
        self.cfg.time_limit = Duration::from_secs(m * 60);
        Ok(m)
    }

    /// The lifespan the next goal will use.
    pub fn time_limit(&self) -> Duration {
        self.cfg.time_limit()
    }

    pub fn sandbox_dir(&self) -> PathBuf {
        self.cfg.projects_dir.join(self.project.trim())
    }

    /// Puts bot `i` (or a new bot) in the form.
    pub fn edit(&mut self, i: Option<usize>) {
        self.editing = i.filter(|&i| i < self.bots().len());
        self.form = match self.editing {
            Some(i) => BotForm::from_bot(&self.bots()[i]),
            None => BotForm::new_bot(),
        };
    }

    /// Saves the form to the store (refused while a goal runs: the
    /// coordinator owns the store file then).
    pub fn save_form(&mut self) -> Result<String, String> {
        if self.running() {
            return Err("a goal is running; stop it or wait before editing bots".into());
        }
        let Some(store) = self.store.as_mut() else {
            return Err("the bot store did not load; nothing saved".into());
        };
        let old = self.editing.and_then(|i| store.bots().get(i)).cloned();
        let id = match &old {
            Some(o) => o.id.clone(),
            None => id_for(&self.form.name, store.bots()),
        };
        let bot = self.form.to_bot(&id, old.as_ref())?;
        store.upsert(bot).map_err(|e| format!("{e:?}"))?;
        store.save().map_err(|e| format!("saving bots: {e}"))?;
        self.editing = store.bots().iter().position(|b| b.id == id);
        self.form.id = id.clone();
        self.status = format!("saved bot {id}");
        Ok(id)
    }

    /// Switches bot `i` on or off (saved).
    pub fn set_enabled(&mut self, i: usize, on: bool) -> Result<(), String> {
        if self.running() {
            return Err("a goal is running".into());
        }
        let Some(store) = self.store.as_mut() else {
            return Err("the bot store did not load".into());
        };
        let Some(id) = store.bots().get(i).map(|b| b.id.clone()) else {
            return Err("no such bot".into());
        };
        if let Some(b) = store.get_mut(&id) {
            b.enabled = on;
        }
        store.save().map_err(|e| format!("saving bots: {e}"))
    }

    /// Starts the goal on a background thread with a fresh stop token
    /// (which also fires on any later kill-switch stop) and a fresh
    /// coordinator.
    pub fn run_goal(&mut self) -> Result<(), String> {
        self.run_goal_with(Cancel::new())
    }

    /// [`Self::run_goal`] with a given stop token (tests).
    pub fn run_goal_with(&mut self, cancel: Cancel) -> Result<(), String> {
        if self.running() {
            return Err("a goal is already running".into());
        }
        let goal = self.goal.trim().to_string();
        if goal.is_empty() {
            return Err("type a goal first".into());
        }
        if self.store.is_none() {
            return Err("the bot store did not load".into());
        }
        if !self.bots().iter().any(|b| b.enabled) {
            return Err("no bot is switched on".into());
        }
        let (etx, erx) = mpsc::channel();
        let (ctx, crx) = mpsc::channel();
        let (dtx, drx) = mpsc::channel();
        let job = RunJob {
            store_dir: self.store_dir.clone(),
            cfg: self.cfg.clone(),
            project: self.project.trim().to_string(),
            goal: goal.clone(),
            events: etx,
            cancel: cancel.clone(),
            controls: swarm::control::TaskControls::new(),
            approvals: Arc::new(UiApprovals {
                tx: Mutex::new(ctx),
                audit: self.audit.clone(),
            }),
        };
        let job_controls = job.controls.clone();
        let runner = self.runner.clone();
        std::thread::Builder::new()
            .name("swarm-goal".into())
            .spawn(move || {
                let _ = dtx.send(runner.run(job));
            })
            .map_err(|e| format!("could not start the swarm: {e}"))?;
        self.board.clear();
        self.cards.clear();
        self.timeout_logged = false;
        self.log(format!(
            "time limit: {} min per run and per bot (waiting for your click counts)",
            self.cfg.time_limit().as_secs() / 60
        ));
        self.results_before = results::snapshot(&self.sandbox_dir());
        self.results_goal = goal.clone();
        self.counter_clock
            .start(Instant::now(), self.cfg.time_limit());
        let controls = job_controls.clone();
        self.run = Some(Running {
            cancel,
            controls,
            events: erx,
            cards: crx,
            done: drx,
        });
        self.log(format!("goal started in project {}: {goal}", self.project));
        self.status = "running".into();
        Ok(())
    }

    /// Stop all: cancels every bot of the running goal and drops its cards.
    /// The next Run goal gets a new token and coordinator.
    pub fn stop_all(&mut self, why: &str) {
        let Some(r) = &self.run else {
            return;
        };
        r.cancel.cancel();
        self.cards.clear();
        for t in &mut self.board {
            if !t.status.finished() {
                t.status = BoardStatus::Stopped;
            }
        }
        self.log(format!("■ stop: {why}"));
        self.status = format!("stopping ({why})…");
    }

    /// S27: cancels one running or queued task of the running goal. Other
    /// tasks, other bots and the goal's own stop token are untouched, so
    /// Stop all, Ctrl-C, the kill switch and the time limits work as before.
    pub fn cancel_task(&mut self, task_id: &str) -> bool {
        let Some(r) = &self.run else {
            return false;
        };
        let Some(t) = self.board.iter().find(|t| t.id == task_id) else {
            return false;
        };
        if t.status.finished() || r.cancel.is_cancelled() {
            return false;
        }
        if !r.controls.cancel_task(task_id) {
            return false;
        }
        self.cards.retain(|(c, _)| c.task_id != task_id);
        if let Some(t) = self.board.iter_mut().find(|t| t.id == task_id) {
            t.status = BoardStatus::Cancelled;
            t.latest = "cancelled".into();
        }
        self.log(format!(
            "■ cancelled task {task_id} (other tasks keep running)"
        ));
        true
    }

    /// The card to show (front of the queue).
    pub fn card(&self) -> Option<&PendingCard> {
        self.cards.front().map(|(c, _)| c)
    }

    pub fn cards_waiting(&self) -> usize {
        self.cards.len()
    }

    /// The front card's clicked Yes. A click minted for any other card is
    /// refused (the card stays).
    pub fn approve(&mut self, click: ClickConfirm) -> bool {
        let Some((card, _)) = self.cards.front() else {
            return false;
        };
        if click.shown() != card.fingerprint {
            self.log("✕ click was for a different card; nothing approved".into());
            return false;
        }
        let Some((card, reply)) = self.cards.pop_front() else {
            return false;
        };
        self.log(format!(
            "✓ approved by click: {} {} ({} line(s))",
            card.bot_id,
            card.task_id,
            card.lines.len()
        ));
        self.set_status(&card.task_id, BoardStatus::Running, None);
        let _ = reply.send(CardAnswer::Click(click));
        true
    }

    /// The front card's No.
    pub fn deny(&mut self) {
        if let Some((card, reply)) = self.cards.pop_front() {
            self.log(format!("✕ declined: {} {}", card.bot_id, card.task_id));
            self.set_status(&card.task_id, BoardStatus::Running, None);
            let _ = reply.send(CardAnswer::Deny);
        }
    }

    pub fn logs(&self) -> impl Iterator<Item = &LogLine> {
        let f = self.log_filter.to_lowercase();
        self.logs
            .iter()
            .filter(move |l| f.is_empty() || l.text.to_lowercase().contains(&f))
    }

    /// Empties this view's log buffer only (the audit log is untouched).
    pub fn clear_logs(&mut self) {
        self.logs.clear();
    }

    fn log(&mut self, text: String) {
        if self.logs.len() >= LOG_CAP {
            self.logs.pop_front();
        }
        self.logs.push_back(LogLine {
            at: self.opened.elapsed(),
            text: one_line(&text),
        });
    }

    fn set_status(&mut self, task: &str, st: BoardStatus, latest: Option<String>) {
        if let Some(t) = self.board.iter_mut().find(|t| t.id == task) {
            if t.status.finished() {
                return;
            }
            t.status = st;
            if let Some(l) = latest {
                t.latest = l;
            }
        }
    }

    fn on_event(&mut self, e: SwarmEvent) {
        match e {
            SwarmEvent::Planned {
                goal_id,
                source,
                tasks,
            } => {
                self.log(format!(
                    "goal {goal_id}: {} task(s), plan from {source}",
                    tasks.len()
                ));
                self.board = tasks
                    .into_iter()
                    .map(|(id, bot_id, title)| BoardTask {
                        id,
                        title,
                        bot_id,
                        status: BoardStatus::Queued,
                        attempts: 0,
                        latest: String::new(),
                    })
                    .collect();
            }
            SwarmEvent::Started {
                task_id,
                bot_id,
                attempt,
            } => {
                self.log(format!("{bot_id} started {task_id} (attempt {attempt})"));
                if let Some(t) = self.board.iter_mut().find(|t| t.id == task_id) {
                    t.attempts = attempt;
                }
                self.set_status(&task_id, BoardStatus::Running, None);
            }
            SwarmEvent::Tool {
                task_id,
                bot_id,
                tool,
                tier,
                ok,
            } => {
                let r = if ok { "ok" } else { "refused/failed" };
                self.log(format!("{bot_id} {task_id}: {tool} [{tier}] {r}"));
                self.set_status(
                    &task_id,
                    BoardStatus::Running,
                    Some(format!("{tool} [{tier}] {r}")),
                );
            }
            SwarmEvent::Retry {
                task_id,
                attempt,
                delay,
            } => {
                self.log(format!(
                    "{task_id}: retry {attempt} in {} ms",
                    delay.as_millis()
                ));
                self.set_status(&task_id, BoardStatus::Retrying, None);
            }
            SwarmEvent::Finished {
                task_id,
                bot_id,
                state,
                result,
            } => {
                let st = match state {
                    "done" => BoardStatus::Done,
                    "cancelled" if result == "cancelled" => BoardStatus::Cancelled,
                    "cancelled" => BoardStatus::Stopped,
                    _ => BoardStatus::Failed,
                };
                self.log(format!("{bot_id} {task_id}: {state}"));
                if let Some(t) = self.board.iter_mut().find(|t| t.id == task_id) {
                    t.status = st;
                    t.latest = result;
                }
            }
            SwarmEvent::GoalDone {
                goal_id,
                done,
                failed,
                cancelled,
            } => self.log(format!(
                "goal {goal_id} finished: {done} done, {failed} failed, {cancelled} stopped"
            )),
        }
    }

    /// Moves events, cards and the result into the panel. Call every frame.
    pub fn poll(&mut self) {
        let Some(r) = self.run.take() else {
            return;
        };
        let stopped = r.cancel.is_cancelled();
        if r.cancel.timed_out() && !self.timeout_logged {
            self.timeout_logged = true;
            self.log(format!(
                "⏱ timed out: the {} min time limit ran out; bots stop, running commands end and waiting cards are dropped",
                self.cfg.time_limit().as_secs().div_ceil(60)
            ));
        }
        while let Ok(e) = r.events.try_recv() {
            self.on_event(e);
        }
        while let Ok(m) = r.cards.try_recv() {
            if stopped {
                continue; // dropped: the bot sees "stopped"
            }
            self.log(format!(
                "card waiting: {} {} ({} line(s))",
                m.card.bot_id,
                m.card.task_id,
                m.card.lines.len()
            ));
            if r.controls.is_cancel_requested(&m.card.task_id) {
                continue; // S27: this task was cancelled; its card is withdrawn
            }
            self.set_status(&m.card.task_id, BoardStatus::WaitingApproval, None);
            self.cards.push_back((m.card, m.reply));
        }
        if stopped {
            self.cards.clear();
        } else {
            // S27: withdraw the cards of tasks cancelled one by one. The
            // waiting bot sees its own token cancelled; a later click on a
            // withdrawn card finds nothing to approve.
            let gone = r.controls.cancelled_ids();
            if !gone.is_empty() {
                self.cards.retain(|(c, _)| !gone.contains(&c.task_id));
            }
        }
        match r.done.try_recv() {
            Ok(res) => {
                while let Ok(e) = r.events.try_recv() {
                    self.on_event(e);
                }
                self.cards.clear();
                for t in &mut self.board {
                    if !t.status.finished() {
                        t.status = BoardStatus::Stopped;
                    }
                }
                let timed_out = r.cancel.timed_out();
                self.status = match &res {
                    Ok(rep) if timed_out => format!(
                        "goal {} timed out after the time limit: {} done, {} failed, {} stopped",
                        rep.goal_id,
                        rep.count(swarm::TaskState::Done),
                        rep.count(swarm::TaskState::Failed),
                        rep.count(swarm::TaskState::Cancelled)
                    ),
                    Ok(rep) => format!(
                        "goal {} finished: {} done, {} failed",
                        rep.goal_id,
                        rep.count(swarm::TaskState::Done),
                        rep.count(swarm::TaskState::Failed)
                    ),
                    Err(e) => format!("goal did not run: {e}"),
                };
                self.results_record(&res, timed_out, stopped);
                self.counter_clock.finish(Instant::now(), timed_out);
                let line = self.status.clone();
                self.log(line);
                // The coordinator saved tasks and memory: show them.
                self.reload();
                self.history_loaded = false;
            }
            Err(mpsc::TryRecvError::Empty) => self.run = Some(r),
            Err(mpsc::TryRecvError::Disconnected) => {
                self.counter_clock
                    .finish(Instant::now(), r.cancel.timed_out());
                self.status = "the swarm thread ended without a result".into();
                self.reload();
            }
        }
    }

    /// S25: re-reads the saved runs (read-only; nothing is run or approved).
    pub fn history_reload(&mut self) {
        let l = swarm::history::list(&self.store_dir);
        self.history = l.entries;
        self.history_notes = l.notes;
        self.history_loaded = true;
        let pages = self.history.len().div_ceil(HISTORY_PAGE).max(1);
        if self.history_page >= pages {
            self.history_page = pages - 1;
        }
        if let Some(id) = &self.history_open {
            if !self.history.iter().any(|e| &e.goal_id == id) {
                self.history_open = None;
            }
        }
    }

    /// S25: number of history pages (at least 1).
    pub fn history_pages(&self) -> usize {
        self.history.len().div_ceil(HISTORY_PAGE).max(1)
    }

    /// S25: read-only list of past runs plus a detail view. Browsing never
    /// re-runs a goal and never replays an approval.
    pub fn history_ui(&mut self, ui: &mut egui::Ui) {
        if !self.history_loaded {
            self.history_reload();
        }
        let dim = c32(pal::TEXT_DIM);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.strong("Run history");
            if ui.button("Refresh").clicked() {
                self.history_reload();
            }
            ui.label(
                RichText::new("saved runs stay on this computer; older runs are kept")
                    .small()
                    .color(dim),
            );
        });
        for n in &self.history_notes {
            ui.label(
                RichText::new(one_line(n))
                    .small()
                    .color(c32(pal::BLOOD_NEON)),
            );
        }
        if self.history.is_empty() {
            ui.label(RichText::new("No saved runs yet.").color(dim));
            return;
        }
        let pages = self.history_pages();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.history_page > 0, egui::Button::new("◀ Newer"))
                .clicked()
            {
                self.history_page -= 1;
            }
            ui.label(format!("Page {} of {pages}", self.history_page + 1));
            if ui
                .add_enabled(self.history_page + 1 < pages, egui::Button::new("Older ▶"))
                .clicked()
            {
                self.history_page += 1;
            }
        });
        let start = self.history_page * HISTORY_PAGE;
        let rows: Vec<(String, String)> = self
            .history
            .iter()
            .skip(start)
            .take(HISTORY_PAGE)
            .map(|e| {
                let g: String = one_line(&e.goal).chars().take(80).collect();
                (
                    e.goal_id.clone(),
                    format!(
                        "{} · {} · {} task(s) · {}",
                        e.goal_id,
                        e.outcome.word(),
                        e.tasks.len(),
                        g
                    ),
                )
            })
            .collect();
        for (id, label) in rows {
            let open = self.history_open.as_deref() == Some(id.as_str());
            if ui.selectable_label(open, label).clicked() {
                self.history_open = if open { None } else { Some(id) };
            }
        }
        let Some(id) = self.history_open.clone() else {
            return;
        };
        let Some(e) = self.history.iter().find(|e| e.goal_id == id).cloned() else {
            return;
        };
        ui.group(|ui| {
            ui.strong(format!("Run {} · {}", e.goal_id, e.outcome.word()));
            ui.label(format!("Project: {}", one_line(&e.project)));
            ui.label(format!("Goal: {}", one_line(&e.goal)));
            for t in &e.tasks {
                ui.label(format!(
                    "{} · {} · {} · attempt {}",
                    one_line(&t.task_id),
                    one_line(&t.bot_id),
                    t.state,
                    t.attempts
                ));
                ui.label(one_line(&t.title));
                if !t.output.is_empty() {
                    ui.label(RichText::new(&t.output).small().color(dim));
                }
            }
            ui.label("Files produced or changed by this run:");
            if e.produced.is_empty() {
                ui.label(RichText::new("(none)").small().color(dim));
            }
            for f in &e.produced {
                ui.label(RichText::new(one_line(f)).small());
            }
            if ui.button("Close details").clicked() {
                self.history_open = None;
            }
        });
    }

    // ---- drawing (the approval card itself is drawn by the tab) ----

    /// The Swarm section: roster + form, task board, live logs.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let dim = c32(pal::TEXT_DIM);
        ui.label(
            RichText::new(
                "Swarm: Lillith splits a goal into tasks for these bots and runs them in parallel \
                 on this computer (one local model on 127.0.0.1:8080, requests queued). Commands, \
                 deletes and edits outside a bot's scope wait for your mouse click on the card.",
            )
            .small()
            .color(dim),
        );
        if let Some(e) = &self.error {
            ui.label(RichText::new(e).small().color(c32(pal::BLOOD_NEON)));
        }
        if !self.status.is_empty() {
            ui.label(RichText::new(&self.status).small().color(dim));
        }
        self.counters_ui(ui);
        egui::ScrollArea::vertical()
            .id_salt("swarm-scroll")
            .show(ui, |ui| {
                egui::CollapsingHeader::new("Bots")
                    .id_salt("swarm-bots")
                    .default_open(true)
                    .show(ui, |ui| self.roster_ui(ui));
                egui::CollapsingHeader::new("Task board")
                    .id_salt("swarm-board")
                    .default_open(true)
                    .show(ui, |ui| self.board_ui(ui));
                egui::CollapsingHeader::new("Live logs")
                    .id_salt("swarm-logs")
                    .default_open(true)
                    .show(ui, |ui| self.logs_ui(ui));
                self.results_ui(ui);
            });
    }

    fn roster_ui(&mut self, ui: &mut egui::Ui) {
        let dim = c32(pal::TEXT_DIM);
        let running = self.running();
        let rows: Vec<(String, String, bool, String)> = self
            .bots()
            .iter()
            .map(|b| {
                (
                    b.id.clone(),
                    b.name.clone(),
                    b.enabled,
                    b.model.alias.clone().unwrap_or_else(|| "chat model".into()),
                )
            })
            .collect();
        if rows.is_empty() && self.error.is_none() {
            ui.label(RichText::new("No swarm bots yet: fill in the form below.").color(dim));
        }
        for (i, (id, name, on, model)) in rows.into_iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(one_line(&format!("{name} ({id}) · {model}")));
                let word = if on {
                    "■ Switch off"
                } else {
                    "▶ Switch on"
                };
                if ui.add_enabled(!running, egui::Button::new(word)).clicked() {
                    if let Err(e) = self.set_enabled(i, !on) {
                        self.status = e;
                    }
                }
                if ui
                    .add_enabled(!running, egui::Button::new("Edit"))
                    .clicked()
                {
                    self.edit(Some(i));
                }
            });
        }
        if ui
            .add_enabled(!running, egui::Button::new("+ New swarm bot"))
            .clicked()
        {
            self.edit(None);
        }
        ui.separator();
        let editable = !running && self.store.is_some();
        let mut save = false;
        ui.add_enabled_ui(editable, |ui| {
            let f = &mut self.form;
            ui.label(match self.editing {
                Some(_) => format!("Edit bot {}", f.id),
                None => "New bot".into(),
            });
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut f.name);
            });
            ui.label("Persona");
            ui.add(egui::TextEdit::multiline(&mut f.persona).desired_rows(2));
            ui.label("Instructions");
            ui.add(egui::TextEdit::multiline(&mut f.instructions).desired_rows(3));
            ui.horizontal(|ui| {
                ui.checkbox(&mut f.files, "Files (in the sandbox)");
                ui.checkbox(&mut f.shell, "Shell (in the sandbox, click per batch)");
                ui.checkbox(&mut f.build, "Build / test");
            });
            ui.add_enabled_ui(false, |ui| {
                ui.checkbox(
                    &mut f.web_fetch,
                    "Web fetch: refused in this version (no fetch path yet)",
                );
            });
            ui.label(
                "Scope: files / folders this bot may edit, one per line, relative to the project sandbox",
            );
            ui.add(egui::TextEdit::multiline(&mut f.scope).desired_rows(2));
            ui.label(
                RichText::new("Empty scope = every edit needs your click.")
                    .small()
                    .color(dim),
            );
            ui.horizontal(|ui| {
                ui.label("Model alias");
                ui.text_edit_singleline(&mut f.alias);
            });
            ui.label(
                RichText::new(
                    "Empty = the chat model. The default Dolphin 3B is weak at code; point a coder \
                     bot at a stronger local coder GGUF. One llama-server serves one model.",
                )
                .small()
                .color(dim),
            );
            ui.checkbox(&mut f.enabled, "Switched on");
            save = ui.button("Save bot").clicked();
        });
        if save {
            if let Err(e) = self.save_form() {
                self.status = e;
            }
        }
    }

    fn board_ui(&mut self, ui: &mut egui::Ui) {
        let running = self.running();
        ui.horizontal(|ui| {
            ui.label("Project sandbox");
            ui.add_enabled(
                !running,
                egui::TextEdit::singleline(&mut self.project).desired_width(140.0),
            );
        });
        ui.label(
            RichText::new(self.sandbox_dir().display().to_string())
                .small()
                .color(c32(pal::TEXT_DIM)),
        );
        let mut start = false;
        let mut stop = false;
        ui.horizontal(|ui| {
            ui.label("Goal");
            ui.add_enabled(
                !running,
                egui::TextEdit::singleline(&mut self.goal).desired_width(320.0),
            );
            start = ui
                .add_enabled(!running, egui::Button::new("▶ Run goal"))
                .clicked();
            stop = ui
                .add_enabled(running, egui::Button::new("■ Stop all bots"))
                .clicked();
            self.phantom_button(ui);
        });
        if start {
            if let Err(e) = self.run_goal() {
                self.status = e;
            }
        }
        if stop {
            self.stop_all("Stop all bots");
        }
        self.phantom_preview_ui(ui);
        let mut limit = self.limit_minutes;
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label("Time limit per run and per bot (minutes)");
            changed = ui
                .add_enabled(
                    !running,
                    egui::DragValue::new(&mut limit)
                        .range(1..=swarm::MAX_TIME_LIMIT.as_secs() / 60)
                        .speed(1),
                )
                .changed();
            ui.label(
                RichText::new(format!(
                    "default {} min, at most {} min; time waiting for your click counts",
                    swarm::DEFAULT_TIME_LIMIT.as_secs() / 60,
                    swarm::MAX_TIME_LIMIT.as_secs() / 60
                ))
                .small()
                .color(c32(pal::TEXT_DIM)),
            );
        });
        if changed && limit != self.limit_minutes {
            if let Err(e) = self.set_limit_minutes(limit) {
                self.status = format!("could not save the time limit: {e}");
            }
        }
        if self.cards_waiting() > 0 {
            ui.label(
                RichText::new(format!(
                    "{} step(s) wait for your click on the card",
                    self.cards_waiting()
                ))
                .color(c32(pal::BLOOD_NEON)),
            );
        }
        let cols: [(&str, &[BoardStatus]); 3] = [
            ("Queued", &[BoardStatus::Queued]),
            (
                "Active",
                &[
                    BoardStatus::Running,
                    BoardStatus::Retrying,
                    BoardStatus::WaitingApproval,
                ],
            ),
            (
                "Finished",
                &[
                    BoardStatus::Done,
                    BoardStatus::Failed,
                    BoardStatus::Stopped,
                    BoardStatus::Cancelled,
                ],
            ),
        ];
        let board = &self.board;
        let running = self.run.is_some();
        let mut cancel_one: Option<String> = None;
        ui.columns(cols.len(), |uis| {
            for (ui, (head, sts)) in uis.iter_mut().zip(cols) {
                ui.strong(head);
                for t in board.iter().filter(|t| sts.contains(&t.status)) {
                    ui.group(|ui| {
                        ui.label(one_line(&t.title));
                        ui.label(
                            RichText::new(format!(
                                "{} · {} · attempt {}",
                                one_line(&t.bot_id),
                                t.status.label(),
                                t.attempts
                            ))
                            .small()
                            .color(t.status.color()),
                        );
                        if !t.latest.is_empty() {
                            let l: String = one_line(&t.latest).chars().take(200).collect();
                            ui.label(RichText::new(l).small().color(c32(pal::TEXT_DIM)));
                        }
                        // S27: cancel just this task; the others keep going.
                        if running
                            && !t.status.finished()
                            && ui
                                .small_button("Cancel task")
                                .on_hover_text(
                                    "Cancel only this task. Other tasks and bots keep running.",
                                )
                                .clicked()
                        {
                            cancel_one = Some(t.id.clone());
                        }
                    });
                }
            }
        });
        if let Some(id) = cancel_one {
            self.cancel_task(&id);
        }
    }

    fn logs_ui(&mut self, ui: &mut egui::Ui) {
        let mut clear = false;
        ui.horizontal(|ui| {
            ui.label("Filter");
            ui.text_edit_singleline(&mut self.log_filter);
            clear = ui
                .button("Clear view")
                .on_hover_text("Empties this list only; the audit log is kept.")
                .clicked();
        });
        if clear {
            self.clear_logs();
        }
        let lines: Vec<String> = self.logs().map(LogLine::render).collect();
        egui::ScrollArea::vertical()
            .id_salt("swarm-log")
            .max_height(180.0)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for l in lines {
                    ui.label(RichText::new(l).monospace().small());
                }
            });
    }
}

impl SwarmUi {
    fn tpl_reload(&mut self) {
        self.tpl_loaded = true;
        match tpl::list(&self.tpl_dir) {
            Ok(l) => {
                self.tpl_saved = l.templates;
                self.tpl_notes = l.notes;
            }
            Err(e) => {
                self.tpl_saved.clear();
                self.tpl_notes = vec![format!("saved jobs: {e}")];
            }
        }
    }

    /// Test hook: use a temp folder for saved jobs.
    #[cfg(test)]
    pub fn tpl_set_dir(&mut self, dir: PathBuf) {
        self.tpl_dir = dir;
        self.tpl_loaded = false;
    }

    /// Picks a saved job or starter and pre-fills its blanks with their defaults.
    pub fn tpl_pick(&mut self, t: tpl::Template) {
        self.tpl_values = tpl::values_with_defaults(&t, &tpl::Values::new());
        self.tpl_pick = Some(t);
        self.tpl_delete = None;
    }

    /// "Use": puts the picked job's goal, with its blanks filled, into the
    /// Goal box. It never starts the goal: Run goal and every approval card
    /// still need the user's own click.
    pub fn tpl_use(&mut self) -> Result<(), String> {
        if self.running() {
            return Err("a goal is running; stop it or wait".into());
        }
        let Some(t) = self.tpl_pick.as_ref() else {
            return Err("pick a saved job first".into());
        };
        let run = tpl::run_again(t, &self.tpl_values).map_err(|e| e.to_string())?;
        self.goal = run.goal;
        self.status = format!(
            "saved job \"{}\" put in Goal; press Run goal to start",
            t.name
        );
        Ok(())
    }

    /// "Save goal as job": stores the Goal box text as a saved job.
    pub fn tpl_save_goal(&mut self) -> Result<String, String> {
        let goal = self.goal.trim().to_string();
        if goal.is_empty() {
            return Err("type a goal first".into());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let name = if self.tpl_name.trim().is_empty() {
            goal.chars().take(40).collect::<String>()
        } else {
            self.tpl_name.trim().to_string()
        };
        let t = tpl::from_run(&name, &goal, &[], now).map_err(|e| e.to_string())?;
        tpl::save(&self.tpl_dir, &t).map_err(|e| e.to_string())?;
        self.tpl_name.clear();
        self.tpl_reload();
        Ok(format!("saved job \"{}\"", t.name))
    }

    /// Asks before deleting a saved job (nothing is deleted yet).
    pub fn tpl_ask_delete(&mut self, id: &str) {
        if let Some(t) = self.tpl_saved.iter().find(|t| t.id == id) {
            self.tpl_delete = Some((t.id.clone(), t.name.clone()));
        }
    }

    /// Deletes the saved job the confirmation named. Called only from a real
    /// mouse click on "Yes, delete".
    pub fn tpl_confirm_delete(&mut self) -> bool {
        let Some((id, _)) = self.tpl_delete.take() else {
            return false;
        };
        let ok = tpl::delete(&self.tpl_dir, &id);
        if self.tpl_pick.as_ref().is_some_and(|t| t.id == id) {
            self.tpl_pick = None;
        }
        self.tpl_reload();
        ok
    }

    /// Saved swarm jobs: starters and saved jobs, blanks, Use, Save, Delete.
    pub(crate) fn templates_ui(&mut self, ui: &mut egui::Ui) {
        if !self.tpl_loaded {
            self.tpl_reload();
        }
        let running = self.running();
        let dim = c32(pal::TEXT_DIM);
        ui.add_space(6.0);
        ui.label(RichText::new("SAVED SWARM JOBS").strong());
        ui.label(
            RichText::new(
                "Pick a starter or a saved job, fill its blanks and press Use to put it in Goal. \
                 Nothing runs until you press Run goal, and every approval card still waits for your click.",
            )
            .small()
            .color(dim),
        );
        let mut pick: Option<tpl::Template> = None;
        let mut ask: Option<String> = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("Starters:");
            for t in tpl::starters() {
                if ui
                    .add_enabled(!running, egui::Button::new(&t.name))
                    .clicked()
                {
                    pick = Some(t);
                }
            }
        });
        if self.tpl_saved.is_empty() {
            ui.label(RichText::new("No saved jobs yet.").small().color(dim));
        }
        for t in &self.tpl_saved {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!running, egui::Button::new(&t.name))
                    .clicked()
                {
                    pick = Some(t.clone());
                }
                ui.label(RichText::new(&t.goal).small().color(dim));
                if ui.small_button("Delete").clicked() {
                    ask = Some(t.id.clone());
                }
            });
        }
        for n in &self.tpl_notes {
            ui.label(RichText::new(n).small().color(c32(pal::BLOOD_NEON)));
        }
        if let Some(t) = pick {
            self.tpl_pick(t);
        }
        if let Some(id) = ask {
            self.tpl_ask_delete(&id);
        }
        if let Some(t) = self.tpl_pick.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Picked: {}", t.name));
                for s in &t.slots {
                    ui.label(if s.label.is_empty() {
                        s.key.as_str()
                    } else {
                        s.label.as_str()
                    });
                    let v = self.tpl_values.entry(s.key.clone()).or_default();
                    ui.add_enabled(!running, egui::TextEdit::singleline(v).desired_width(120.0));
                }
                if ui.add_enabled(!running, egui::Button::new("Use")).clicked() {
                    if let Err(e) = self.tpl_use() {
                        self.status = e;
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label("Save goal as job:");
            ui.add(
                egui::TextEdit::singleline(&mut self.tpl_name)
                    .hint_text("name")
                    .desired_width(140.0),
            );
            if ui
                .add_enabled(
                    !running && !self.goal.trim().is_empty(),
                    egui::Button::new("Save"),
                )
                .clicked()
            {
                self.status = match self.tpl_save_goal() {
                    Ok(m) => m,
                    Err(e) => format!("not saved: {e}"),
                };
            }
        });
        if let Some((id, name)) = self.tpl_delete.clone() {
            let file = self.tpl_dir.join(format!("{id}.json"));
            let mut yes = false;
            let mut no = false;
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(format!(
                    "Delete the saved job \"{name}\"? This removes 1 file:"
                ));
                ui.label(
                    RichText::new(file.display().to_string())
                        .monospace()
                        .small(),
                );
                ui.horizontal(|ui| {
                    yes = ui
                        .button("Yes, delete")
                        .clicked_by(egui::PointerButton::Primary);
                    no = ui.button("Keep").clicked();
                });
            });
            if yes {
                self.status = if self.tpl_confirm_delete() {
                    format!("deleted saved job \"{name}\"")
                } else {
                    format!("could not delete saved job \"{name}\"")
                };
            } else if no {
                self.tpl_delete = None;
            }
        }
    }
}

#[cfg(test)]
mod tpl_tests {
    use super::*;

    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let p = std::env::temp_dir()
                .join(format!("lillith-swarm-tpl-ui-{}-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            TempDir(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn ui_in(dir: &std::path::Path) -> SwarmUi {
        let mut s = SwarmUi::open(
            dir.join("swarm"),
            SwarmConfig::under(dir),
            None,
            Arc::new(NoRunner),
        );
        s.tpl_set_dir(dir.join("templates"));
        s
    }

    struct NoRunner;
    impl GoalRunner for NoRunner {
        fn run(&self, _job: RunJob) -> Result<GoalReport, String> {
            Err("not run in tests".into())
        }
    }

    #[test]
    fn saved_job_round_trip_use_fills_goal_without_running_and_delete_needs_confirm() {
        let d = TempDir::new("a");
        let mut s = ui_in(&d.0);
        s.goal = "Make a packing list for a trip".into();
        s.tpl_name = "Packing".into();
        s.tpl_save_goal().unwrap();
        s.tpl_reload();
        assert_eq!(s.tpl_saved.len(), 1);
        let t = s.tpl_saved[0].clone();
        s.goal.clear();
        s.tpl_pick(t.clone());
        s.tpl_use().unwrap();
        assert_eq!(s.goal, "Make a packing list for a trip");
        assert!(!s.running());
        // Asking does not delete.
        s.tpl_ask_delete(&t.id);
        assert!(s.tpl_dir.join(format!("{}.json", t.id)).exists());
        s.tpl_delete = None;
        assert!(s.tpl_dir.join(format!("{}.json", t.id)).exists());
        s.tpl_ask_delete(&t.id);
        assert!(s.tpl_confirm_delete());
        assert!(!s.tpl_dir.join(format!("{}.json", t.id)).exists());
    }

    #[test]
    fn starter_blanks_are_filled_into_goal() {
        let d = TempDir::new("b");
        let mut s = ui_in(&d.0);
        let st = tpl::starters()
            .into_iter()
            .find(|t| t.id == "starter-checklist")
            .unwrap();
        s.tpl_pick(st);
        s.tpl_values.insert("topic".into(), "moving house".into());
        s.tpl_use().unwrap();
        assert_eq!(s.goal, "Make a checklist for moving house");
        assert!(!s.running());
    }

    #[test]
    fn time_limit_defaults_saves_clamps_and_survives_reload() {
        let d = TempDir::new("limits");
        let mut ui = ui_in(&d.0);
        assert_eq!(ui.limit_minutes, 30);
        assert_eq!(ui.time_limit(), Duration::from_secs(30 * 60));
        assert_eq!(ui.set_limit_minutes(90).unwrap(), 90);
        assert_eq!(ui_in(&d.0).limit_minutes, 90);
        assert_eq!(ui.set_limit_minutes(10_000).unwrap(), 240);
        assert_eq!(ui.time_limit(), swarm::MAX_TIME_LIMIT);
        assert_eq!(ui.set_limit_minutes(0).unwrap(), 1);
        std::fs::write(d.0.join("swarm").join(LIMITS_FILE), "garbage").unwrap();
        assert_eq!(load_limit_minutes(&d.0.join("swarm")), 30);
    }

    #[test]
    fn batch_approval_card_lists_escaped_recent_writes_and_counts_long_lists() {
        let d = TempDir::new("batch-writes");
        let sb = swarm::Sandbox::open(&d.0.join("projects"), "demo").unwrap();
        let mut writes = vec![
            "build.rs".to_string(),
            "evil\u{202E}sh\nfake.sh".to_string(),
            "ctl\x1b[31m.py".to_string(),
        ];
        for i in 0..22 {
            writes.push(format!("src/gen_{i}.rs"));
        }
        let batch = swarm::CommandBatch::new_with_writes(
            &sb,
            vec!["cargo check".into()],
            30,
            writes.clone(),
        )
        .unwrap();
        let (tx, rx) = mpsc::channel();
        let approvals = UiApprovals {
            tx: Mutex::new(tx),
            audit: None,
        };
        let cancel = Cancel::new();
        let req = BatchRequest {
            bot_id: "builder-1".into(),
            task_id: "task-1".into(),
            batch,
        };
        let handle = std::thread::spawn(move || approvals.submit_batch(req, &cancel));
        let msg = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let detail = msg.card.detail();
        assert!(msg
            .card
            .summary
            .contains("sandboxed, no network, scrubbed env"));
        assert!(msg.card.summary.contains("25 recently written file(s)"));
        assert!(detail.contains("Recently written by this bot (25 file(s)):"));
        assert!(detail.contains("build.rs"));
        assert!(detail.contains("\\u{202E}"));
        assert!(detail.contains("\\nfake.sh"));
        assert!(detail.contains("\\u{001B}"));
        assert!(!detail.contains('\u{202E}'));
        assert!(!detail.contains('\x1b'));
        // Long list explicitly reports the remaining count rather than hiding silently.
        assert!(detail.contains("and 5 more (25 recently written files total)"));
        let _ = msg.reply.send(CardAnswer::Deny);
        assert!(matches!(handle.join().unwrap(), BatchAnswer::Declined));
    }
}
