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
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Live log lines kept in memory.
pub const LOG_CAP: usize = 500;
/// How often a waiting card re-checks the stop token.
const CARD_POLL: Duration = Duration::from_millis(50);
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
        }
    }

    pub fn finished(self) -> bool {
        matches!(
            self,
            BoardStatus::Done | BoardStatus::Failed | BoardStatus::Stopped
        )
    }

    fn color(self) -> egui::Color32 {
        c32(match self {
            BoardStatus::Done => pal::TEXT,
            BoardStatus::Failed | BoardStatus::Stopped => pal::BLOOD_NEON,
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

/// A gated step waiting for Ko's click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCard {
    pub kind: CardKind,
    pub bot_id: String,
    pub task_id: String,
    pub summary: String,
    /// Every command / plan item, in order, escaped, one per line.
    pub lines: Vec<String>,
    /// The value the click must carry (the batch's or plan's fingerprint).
    pub fingerprint: u64,
}

impl PendingCard {
    /// The card detail: every line numbered, escaped.
    pub fn detail(&self) -> String {
        let mut s = format!(
            "Bot {} · task {}\n",
            one_line(&self.bot_id),
            one_line(&self.task_id)
        );
        for (i, l) in self.lines.iter().enumerate() {
            s.push_str(&format!("\n{}. {}", i + 1, l));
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
        let card = PendingCard {
            kind: CardKind::Batch,
            bot_id: req.bot_id.clone(),
            task_id: req.task_id.clone(),
            summary: format!(
                "Run {} command(s) in {} (each up to {} s), in this order",
                req.batch.commands().len(),
                one_line(&req.batch.cwd().display().to_string()),
                req.batch.timeout_s()
            ),
            lines: req.batch.commands().iter().map(|c| one_line(c)).collect(),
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
    logs: VecDeque<LogLine>,
    pub log_filter: String,
    cards: VecDeque<(PendingCard, Sender<CardAnswer>)>,
    run: Option<Running>,
    runner: Arc<dyn GoalRunner>,
    opened: Instant,
}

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
            logs: VecDeque::new(),
            log_filter: String::new(),
            cards: VecDeque::new(),
            run: None,
            runner,
            opened: Instant::now(),
        };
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
            approvals: Arc::new(UiApprovals {
                tx: Mutex::new(ctx),
                audit: self.audit.clone(),
            }),
        };
        let runner = self.runner.clone();
        std::thread::Builder::new()
            .name("swarm-goal".into())
            .spawn(move || {
                let _ = dtx.send(runner.run(job));
            })
            .map_err(|e| format!("could not start the swarm: {e}"))?;
        self.board.clear();
        self.cards.clear();
        self.run = Some(Running {
            cancel,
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
            self.set_status(&m.card.task_id, BoardStatus::WaitingApproval, None);
            self.cards.push_back((m.card, m.reply));
        }
        if stopped {
            self.cards.clear();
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
                self.status = match res {
                    Ok(rep) => format!(
                        "goal {} finished: {} done, {} failed",
                        rep.goal_id,
                        rep.count(swarm::TaskState::Done),
                        rep.count(swarm::TaskState::Failed)
                    ),
                    Err(e) => format!("goal did not run: {e}"),
                };
                let line = self.status.clone();
                self.log(line);
                // The coordinator saved tasks and memory: show them.
                self.reload();
            }
            Err(mpsc::TryRecvError::Empty) => self.run = Some(r),
            Err(mpsc::TryRecvError::Disconnected) => {
                self.status = "the swarm thread ended without a result".into();
                self.reload();
            }
        }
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
                let word = if on { "■ Switch off" } else { "▶ Switch on" };
                if ui.add_enabled(!running, egui::Button::new(word)).clicked() {
                    if let Err(e) = self.set_enabled(i, !on) {
                        self.status = e;
                    }
                }
                if ui.add_enabled(!running, egui::Button::new("Edit")).clicked() {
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
        });
        if start {
            if let Err(e) = self.run_goal() {
                self.status = e;
            }
        }
        if stop {
            self.stop_all("Stop all bots");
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
                &[BoardStatus::Done, BoardStatus::Failed, BoardStatus::Stopped],
            ),
        ];
        let board = &self.board;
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
                    });
                }
            }
        });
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
