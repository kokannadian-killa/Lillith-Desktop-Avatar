//! Lillith the coordinator: splits a goal into tasks (the model's plan, or a
//! deterministic split when the model is down or answers nonsense), assigns
//! each to a bot, runs them in parallel within the CPU / RAM budget, retries
//! failures (bounded attempts, backoff), saves every state change to the
//! store, emits [`SwarmEvent`]s and writes `SWARM` audit lines.

use super::bot::{Bot, Task, TaskState};
use super::queue::LlmQueue;
use super::runner::{self, Attempt, TaskFail};
use super::sandbox::Sandbox;
use super::store::BotStore;
use super::tools::{Approvals, BatchLedger};
use super::{Cancel, SwarmConfig, SwarmError, SwarmEvent};
use crate::workers::backoff_delay;
use lillith_mind::llm::Message;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Where a plan came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanSource {
    Model,
    Fallback,
}

impl PlanSource {
    pub fn word(self) -> &'static str {
        match self {
            PlanSource::Model => "model",
            PlanSource::Fallback => "fallback",
        }
    }
}

/// One planned task: its title and the bot the plan asked for (if any).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedTask {
    pub title: String,
    pub bot: Option<String>,
}

/// Longest task title kept.
pub const MAX_TITLE: usize = 300;

fn clean_title(s: &str) -> String {
    let mut t = s.trim();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && t[digits..].starts_with(['.', ')']) {
        t = &t[digits + 1..];
    } else if let Some(r) = ["- ", "* ", "• "].iter().find_map(|p| t.strip_prefix(p)) {
        t = r;
    }
    lillith_core::launch_audit::one_column(t.trim())
        .chars()
        .take(MAX_TITLE)
        .collect()
}

fn is_list_line(l: &str) -> bool {
    let t = l.trim_start();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    (digits > 0 && t[digits..].starts_with(['.', ')']))
        || t.starts_with("- ")
        || t.starts_with("* ")
        || t.starts_with("• ")
}

/// Parses a model plan: a JSON array (of strings or `{"task"|"title",
/// "bot"}` objects) anywhere in the text, else numbered / bulleted lines.
/// At most `max` tasks; empty titles dropped.
pub fn parse_plan(text: &str, max: usize) -> Vec<PlannedTask> {
    let mut out = Vec::new();
    for (i, _) in text.match_indices('[') {
        let mut it = serde_json::Deserializer::from_str(&text[i..]).into_iter::<Value>();
        let Some(Ok(Value::Array(a))) = it.next() else {
            continue;
        };
        for v in a {
            let (title, bot) = match &v {
                Value::String(s) => (s.clone(), None),
                Value::Object(o) => (
                    o.get("task")
                        .or_else(|| o.get("title"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    o.get("bot").and_then(Value::as_str).map(str::to_string),
                ),
                _ => continue,
            };
            let title = clean_title(&title);
            if !title.is_empty() {
                out.push(PlannedTask { title, bot });
            }
        }
        if !out.is_empty() {
            out.truncate(max);
            return out;
        }
    }
    for l in text.lines().filter(|l| is_list_line(l)) {
        let title = clean_title(l);
        if !title.is_empty() {
            out.push(PlannedTask { title, bot: None });
        }
    }
    out.truncate(max);
    out
}

/// The deterministic split: lines, then `;`, then " then "; the whole goal
/// when nothing splits it.
pub fn fallback_plan(goal: &str, max: usize) -> Vec<PlannedTask> {
    let mut parts: Vec<String> = goal
        .lines()
        .flat_map(|l| l.split(';'))
        .flat_map(|p| p.split(" then "))
        .map(clean_title)
        .filter(|t| !t.is_empty())
        .collect();
    if parts.is_empty() {
        parts.push(clean_title(goal));
    }
    parts.retain(|t| !t.is_empty());
    parts.truncate(max.max(1));
    parts
        .into_iter()
        .map(|title| PlannedTask { title, bot: None })
        .collect()
}

fn wants_build(t: &str) -> bool {
    let t = t.to_ascii_lowercase();
    ["test", "build", "compile", "cargo", "run "]
        .iter()
        .any(|k| t.contains(k))
}

/// Picks a bot for every task: the one the plan named (when it exists and
/// is on), else a build-capable bot for build/test work, else round robin
/// over the enabled bots.
pub fn assign(tasks: &[PlannedTask], bots: &[Bot]) -> Result<Vec<String>, SwarmError> {
    let on: Vec<&Bot> = bots.iter().filter(|b| b.enabled).collect();
    if on.is_empty() {
        return Err(SwarmError::NoBots);
    }
    // Unnamed tasks go to the ordinary bots when one is on; the built-in
    // roles (Scout, Scribe) get tasks the plan names them for.
    let ordinary: Vec<&Bot> = on
        .iter()
        .copied()
        .filter(|b| super::roles::Role::of(&b.id).is_none())
        .collect();
    let pool: Vec<&Bot> = if ordinary.is_empty() {
        on.clone()
    } else {
        ordinary
    };
    let builders: Vec<&Bot> = pool.iter().copied().filter(|b| b.toolset.build).collect();
    let (mut rr, mut rb) = (0usize, 0usize);
    Ok(tasks
        .iter()
        .map(|t| {
            if let Some(b) = t.bot.as_deref().and_then(|n| on.iter().find(|b| b.id == n)) {
                return b.id.clone();
            }
            if wants_build(&t.title) && !builders.is_empty() {
                rb += 1;
                return builders[(rb - 1) % builders.len()].id.clone();
            }
            rr += 1;
            pool[(rr - 1) % pool.len()].id.clone()
        })
        .collect())
}

/// One finished task in a [`GoalReport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskReport {
    pub task_id: String,
    pub bot_id: String,
    pub title: String,
    pub state: TaskState,
    pub attempts: u32,
    pub result: String,
}

/// What a goal came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalReport {
    pub goal_id: String,
    pub source: PlanSource,
    pub workers: usize,
    pub tasks: Vec<TaskReport>,
}

impl GoalReport {
    pub fn count(&self, s: TaskState) -> usize {
        self.tasks.iter().filter(|t| t.state == s).count()
    }
}

static GOALS: AtomicU64 = AtomicU64::new(0);

fn new_goal_id() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("g{ms:x}-{}", GOALS.fetch_add(1, Ordering::Relaxed))
}

/// The swarm coordinator.
pub struct Coordinator {
    store: Mutex<BotStore>,
    queue: Arc<LlmQueue>,
    approvals: Arc<dyn Approvals>,
    ledger: BatchLedger,
    cfg: SwarmConfig,
    events: Option<Mutex<Sender<SwarmEvent>>>,
    cancel: Cancel,
    /// S27: per-task stop tokens (cancel one task without Stop all).
    controls: super::control::TaskControls,
}

/// Information from earlier phases of the same goal.
#[derive(Clone, Copy)]
struct TaskContext<'a> {
    findings: &'a [String],
    earlier: &'a [TaskReport],
}

impl Coordinator {
    pub fn new(
        store: BotStore,
        queue: Arc<LlmQueue>,
        approvals: Arc<dyn Approvals>,
        cfg: SwarmConfig,
    ) -> Self {
        Self {
            store: Mutex::new(store),
            queue,
            approvals,
            ledger: BatchLedger::default(),
            cfg,
            events: None,
            cancel: Cancel::new(),
            controls: super::control::TaskControls::new(),
        }
    }

    /// S27: uses `controls` for per-task cancel (shared with the Bots tab).
    pub fn with_controls(mut self, controls: super::control::TaskControls) -> Self {
        self.controls = controls;
        self
    }

    /// Progress events go to `tx` (chat / the future Bots panel).
    pub fn with_events(mut self, tx: Sender<SwarmEvent>) -> Self {
        self.events = Some(Mutex::new(tx));
        self
    }

    /// Replaces the swarm's stop token (tests inject a kill-switch probe).
    pub fn with_cancel(mut self, c: Cancel) -> Self {
        self.cancel = c;
        self
    }

    /// The swarm's stop: [`Cancel::cancel`] on it ends every bot and every
    /// queued model request of this coordinator.
    pub fn stop_handle(&self) -> Cancel {
        self.cancel.clone()
    }

    pub fn config(&self) -> &SwarmConfig {
        &self.cfg
    }

    /// A copy of the stored bots.
    pub fn bots(&self) -> Vec<Bot> {
        self.lock_store().bots().to_vec()
    }

    fn lock_store(&self) -> std::sync::MutexGuard<'_, BotStore> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn emit(&self, e: SwarmEvent) {
        if let Some(tx) = &self.events {
            let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(e);
        }
    }

    fn audit(&self, op: &str, fields: &[String]) -> Result<(), SwarmError> {
        crate::audit::record_swarm(&self.cfg.audit_log, op, fields).map_err(|e| {
            // Fail closed: no audit line, no more work.
            self.cancel.cancel();
            SwarmError::Audit(e.to_string())
        })
    }

    /// Splits `goal` into tasks: the model's plan, else [`fallback_plan`].
    pub fn plan(&self, goal: &str) -> (Vec<PlannedTask>, PlanSource) {
        let max = self.cfg.max_tasks.max(1);
        let bots = self.bots();
        let roster: Vec<String> = bots
            .iter()
            .filter(|b| b.enabled)
            .map(|b| {
                let t = b.toolset;
                format!(
                    "- {} ({}): files={} shell={} build={} scope={}",
                    b.id,
                    b.name,
                    t.files,
                    t.shell,
                    t.build,
                    b.scope.join(",")
                )
            })
            .collect();
        let msgs = vec![
            Message::system(format!(
                "You are Lillith, coordinating helper bots. Split the goal into at most {max} small, \
                 concrete tasks. Reply with only a JSON array like \
                 [{{\"task\":\"…\",\"bot\":\"<bot id>\"}}].\nBots:\n{}",
                roster.join("\n")
            )),
            Message::user(super::redact::redact_text(goal)),
        ];
        if let Ok(text) = self
            .queue
            .ask(self.cfg.planner_alias.as_deref(), &msgs, &self.cancel)
        {
            let p = parse_plan(&text, max);
            if !p.is_empty() {
                return (p, PlanSource::Model);
            }
        }
        (fallback_plan(goal, max), PlanSource::Fallback)
    }

    fn set_task(&self, bot_id: &str, task: &Task) {
        let mut s = self.lock_store();
        if let Some(b) = s.get_mut(bot_id) {
            match b.tasks.iter_mut().find(|t| t.id == task.id) {
                Some(t) => *t = task.clone(),
                None => b.tasks.push(task.clone()),
            }
        }
        if let Err(e) = s.save() {
            tracing::warn!("swarm: saving the bot store failed: {e}");
        }
    }

    fn remember(&self, bot_id: &str, notes: &[String]) {
        if notes.is_empty() {
            return;
        }
        let mut s = self.lock_store();
        if let Some(b) = s.get_mut(bot_id) {
            for n in notes {
                b.remember(n);
            }
        }
        if let Err(e) = s.save() {
            tracing::warn!("swarm: saving the bot store failed: {e}");
        }
    }

    /// Phantom (S36): dry-runs goal in project and reports what each step
    /// would do, without doing any of it. Uses the plan written in the goal
    /// (a JSON array or a list) or the deterministic split; it never asks
    /// the model, runs a task, writes the store or the audit log, asks for
    /// an approval, or creates the project folder. findings are Scout
    /// findings to quote in the report (may be empty).
    pub fn simulate_goal(
        &self,
        project: &str,
        goal: &str,
        findings: &[String],
    ) -> Result<super::roles::phantom::PhantomReport, SwarmError> {
        if goal.trim().is_empty() {
            return Err(SwarmError::EmptyGoal);
        }
        let bots = self.bots();
        super::roles::phantom::simulate(
            &self.cfg.projects_dir,
            project,
            goal,
            None,
            &bots,
            self.cfg.max_tasks,
            findings,
        )
        .map_err(SwarmError::Sandbox)
    }

    /// Simulate mode for a plan the caller already has (see simulate_goal).
    pub fn simulate_plan(
        &self,
        project: &str,
        goal: &str,
        planned: &[PlannedTask],
    ) -> Result<super::roles::phantom::PhantomReport, SwarmError> {
        if goal.trim().is_empty() && planned.is_empty() {
            return Err(SwarmError::EmptyGoal);
        }
        let bots = self.bots();
        super::roles::phantom::simulate(
            &self.cfg.projects_dir,
            project,
            goal,
            Some(planned),
            &bots,
            self.cfg.max_tasks,
            &[],
        )
        .map_err(SwarmError::Sandbox)
    }

    /// Plans, assigns and runs `goal` in project `project`'s sandbox.
    /// Returns when every task is done, failed or cancelled.
    pub fn run_goal(&self, project: &str, goal: &str) -> Result<GoalReport, SwarmError> {
        let goal = goal.trim();
        if goal.is_empty() {
            return Err(SwarmError::EmptyGoal);
        }
        if self.cancel.is_cancelled() {
            return Err(SwarmError::Stopped);
        }
        let sandbox = Sandbox::open(&self.cfg.projects_dir, project)
            .map_err(|e| SwarmError::Sandbox(e.to_string()))?;
        // S25: files present before the run, to list what the run produced.
        let files_before = super::history::snapshot(sandbox.root());
        let goal_id = new_goal_id();
        self.audit(
            "goal",
            &[format!("goal={goal_id}"), format!("project={project}")],
        )?;
        let (planned, source) = self.plan(goal);
        let bots = self.bots();
        let who = assign(&planned, &bots)?;
        let mut tasks: Vec<(String, Task)> = Vec::new();
        for (n, (p, bot)) in planned.iter().zip(who).enumerate() {
            let t = Task {
                id: format!("{goal_id}-{}", n + 1),
                goal_id: goal_id.clone(),
                title: super::redact::redact_text(&p.title),
                state: TaskState::Pending,
                attempts: 0,
                result: String::new(),
            };
            self.set_task(&bot, &t);
            tasks.push((bot, t));
        }
        let workers = self.cfg.max_workers().min(tasks.len()).max(1);
        self.audit(
            "plan",
            &[
                format!("goal={goal_id}"),
                format!("source={}", source.word()),
                format!("tasks={}", tasks.len()),
                format!("workers={workers}"),
            ],
        )?;
        self.emit(SwarmEvent::Planned {
            goal_id: goal_id.clone(),
            source: source.word(),
            tasks: tasks
                .iter()
                .map(|(b, t)| (t.id.clone(), b.clone(), t.title.clone()))
                .collect(),
        });
        // Lifespan of the whole run (planning already counted).
        let run_done = self.cancel.arm_lifespan(self.cfg.time_limit());
        let results: Mutex<Vec<Option<TaskReport>>> = Mutex::new(vec![None; tasks.len()]);
        // Roles run in phases: Scout first (its findings go to the others),
        // then the other bots, then Scribe (its report covers every result).
        let phase = |i: usize| -> u8 {
            let b = tasks[i].0.as_str();
            if super::roles::scout::is_scout(b) {
                0
            } else if super::roles::scribe::is_scribe(b) {
                2
            } else {
                1
            }
        };
        let findings: Mutex<Vec<String>> = Mutex::new(Vec::new());
        for ph in 0..3u8 {
            let idx: VecDeque<usize> = (0..tasks.len()).filter(|&i| phase(i) == ph).collect();
            if idx.is_empty() {
                continue;
            }
            let todo: Mutex<VecDeque<usize>> = Mutex::new(idx);
            std::thread::scope(|s| {
                for _ in 0..workers {
                    s.spawn(|| loop {
                        let next = todo.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
                        let Some(i) = next else { break };
                        let (bot_id, task) = &tasks[i];
                        let seen = findings.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        let earlier: Vec<TaskReport> = results
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .iter()
                            .flatten()
                            .cloned()
                            .collect();
                        let r = self.run_task(
                            goal,
                            bot_id,
                            task.clone(),
                            &bots,
                            &sandbox,
                            TaskContext {
                                findings: &seen,
                                earlier: &earlier,
                            },
                        );
                        if ph == 0 && r.state == TaskState::Done {
                            findings
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .extend(super::roles::scout::facts_of(&r.result));
                        }
                        results.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(r);
                    });
                }
            });
        }
        run_done.store(true, Ordering::SeqCst);
        let tasks: Vec<TaskReport> = results
            .into_inner()
            .unwrap_or_else(|e| e.into_inner())
            .into_iter()
            .flatten()
            .collect();
        let report = GoalReport {
            goal_id: goal_id.clone(),
            source,
            workers,
            tasks,
        };
        let (d, f, c) = (
            report.count(TaskState::Done),
            report.count(TaskState::Failed),
            report.count(TaskState::Cancelled),
        );
        let _ = self.audit(
            "end",
            &[
                format!("goal={goal_id}"),
                format!("done={d}"),
                format!("failed={f}"),
                format!("cancelled={c}"),
            ],
        );
        self.emit(SwarmEvent::GoalDone {
            goal_id,
            done: d,
            failed: f,
            cancelled: c,
        });
        // S25: keep the finished run in the local history (best effort;
        // a history problem never changes the run's result).
        if let Some(store_dir) = self.cfg.projects_dir.parent() {
            let produced = super::history::produced_since(
                &files_before,
                &super::history::snapshot(sandbox.root()),
            );
            let outcome = super::history::RunOutcome::of(
                &report,
                self.cancel.timed_out(),
                self.cancel.is_cancelled(),
            );
            let entry = super::history::entry_for(&report, project, goal, outcome, produced);
            if let Err(e) = super::history::save(store_dir, &entry) {
                tracing::warn!("swarm: saving the run history failed: {e}");
            }
        }
        Ok(report)
    }

    fn sleep_cancellable_on(&self, cancel: &Cancel, d: Duration) -> bool {
        let end = std::time::Instant::now() + d;
        while std::time::Instant::now() < end {
            if cancel.is_cancelled() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20).min(d));
        }
        !cancel.is_cancelled()
    }

    fn run_task(
        &self,
        goal: &str,
        bot_id: &str,
        mut task: Task,
        bots: &[Bot],
        sandbox: &Sandbox,
        context: TaskContext<'_>,
    ) -> TaskReport {
        let TaskContext { findings, earlier } = context;
        let finish = |task: &Task| {
            self.set_task(bot_id, task);
            let _ = self.audit(
                "task",
                &[
                    format!("task={}", task.id),
                    format!("bot={bot_id}"),
                    format!("state={}", task.state.word()),
                    format!("attempts={}", task.attempts),
                ],
            );
            self.emit(SwarmEvent::Finished {
                task_id: task.id.clone(),
                bot_id: bot_id.into(),
                state: task.state.word(),
                result: task.result.clone(),
            });
            TaskReport {
                task_id: task.id.clone(),
                bot_id: bot_id.into(),
                title: task.title.clone(),
                state: task.state,
                attempts: task.attempts,
                result: task.result.clone(),
            }
        };
        let Some(bot) = bots.iter().find(|b| b.id == bot_id) else {
            task.state = TaskState::Failed;
            task.result = "no such bot".into();
            return finish(&task);
        };
        let max = self.cfg.max_attempts.max(1);
        let events = |e: SwarmEvent| self.emit(e);
        // This bot's own lifespan for this task, inside the run's.
        let bot_cancel = self.cancel.child();
        // S27: this task's own token, a child of the bot's, so cancelling
        // this one task leaves the bot's lifespan and the run alone.
        let bot_cancel = bot_cancel.child();
        self.controls.register(&task.id, bot_cancel.clone());
        let bot_done = bot_cancel.arm_lifespan(self.cfg.time_limit());
        let stopped_word = |c: &Cancel| {
            if c.timed_out() {
                "timed out".to_string()
            } else if self.controls.is_cancel_requested(&task.id) {
                "cancelled".to_string()
            } else {
                "stopped".to_string()
            }
        };
        loop {
            if bot_cancel.is_cancelled() {
                bot_done.store(true, Ordering::SeqCst);
                task.state = TaskState::Cancelled;
                task.result = stopped_word(&bot_cancel);
                return finish(&task);
            }
            task.attempts += 1;
            task.state = TaskState::Running;
            self.set_task(bot_id, &task);
            self.emit(SwarmEvent::Started {
                task_id: task.id.clone(),
                bot_id: bot_id.into(),
                attempt: task.attempts,
            });
            let out = if super::roles::phantom::is_phantom(bot_id) {
                // Phantom's task: a what-if preview of the whole goal, kept
                // in memory as the task result. No model, no tools, no writes.
                if bot_cancel.is_cancelled() {
                    Err(TaskFail::Cancelled)
                } else {
                    let project = sandbox
                        .root()
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("");
                    self.simulate_goal(project, goal, findings)
                        .map(|r| runner::TaskDone {
                            summary: r.render(),
                            notes: Vec::new(),
                        })
                        .map_err(|e| TaskFail::Final(e.to_string()))
                }
            } else if super::roles::scribe::is_scribe(bot_id) {
                self.scribe_attempt(bot, &task, goal, sandbox, &bot_cancel, earlier)
            } else {
                runner::run(&Attempt {
                    bot,
                    task: &task,
                    goal,
                    queue: &self.queue,
                    sandbox,
                    approvals: self.approvals.as_ref(),
                    ledger: &self.ledger,
                    audit_log: Some(&self.cfg.audit_log),
                    cancel: &bot_cancel,
                    max_steps: self.cfg.max_steps,
                    events: &events,
                    findings,
                })
            };
            match out {
                Ok(done) => {
                    bot_done.store(true, Ordering::SeqCst);
                    self.remember(bot_id, &done.notes);
                    task.state = TaskState::Done;
                    task.result = if super::roles::scout::is_scout(bot_id) {
                        super::roles::scout::structured_findings(&done.summary)
                    } else {
                        super::redact::redact_text(&done.summary)
                    };
                    return finish(&task);
                }
                Err(TaskFail::Cancelled) => {
                    bot_done.store(true, Ordering::SeqCst);
                    task.state = TaskState::Cancelled;
                    task.result = stopped_word(&bot_cancel);
                    return finish(&task);
                }
                Err(TaskFail::Final(e)) => {
                    bot_done.store(true, Ordering::SeqCst);
                    task.state = TaskState::Failed;
                    task.result = super::redact::redact_text(&e);
                    return finish(&task);
                }
                Err(TaskFail::Retry(e)) => {
                    task.result = super::redact::redact_text(&e);
                    if task.attempts >= max {
                        bot_done.store(true, Ordering::SeqCst);
                        task.state = TaskState::Failed;
                        return finish(&task);
                    }
                    let delay = backoff_delay(self.cfg.backoff_base, task.attempts);
                    self.emit(SwarmEvent::Retry {
                        task_id: task.id.clone(),
                        attempt: task.attempts,
                        delay,
                    });
                    if !self.sleep_cancellable_on(&bot_cancel, delay) {
                        bot_done.store(true, Ordering::SeqCst);
                        task.state = TaskState::Cancelled;
                        task.result = stopped_word(&bot_cancel);
                        return finish(&task);
                    }
                }
            }
        }
    }

    /// Scribe's task: build the report from the recorded results of the
    /// other tasks and write it into the project's output area through the
    /// tool layer. No model call, so nothing in the results can steer it.
    fn scribe_attempt(
        &self,
        bot: &Bot,
        task: &Task,
        goal: &str,
        sandbox: &Sandbox,
        cancel: &Cancel,
        earlier: &[TaskReport],
    ) -> Result<runner::TaskDone, TaskFail> {
        if cancel.is_cancelled() {
            return Err(TaskFail::Cancelled);
        }
        let body = super::roles::scribe::render(&task.goal_id, goal, earlier);
        let path = super::roles::scribe::report_path(&task.goal_id);
        let none: Vec<String> = Vec::new();
        let ctx = super::tools::ToolCtx {
            bot_id: &bot.id,
            task_id: &task.id,
            toolset: bot.toolset,
            scope: &bot.scope,
            sandbox,
            approvals: self.approvals.as_ref(),
            ledger: &self.ledger,
            audit_log: Some(&self.cfg.audit_log),
            cancel,
            recent_writes: &none,
        };
        let out = super::roles::scribe::write_report(&ctx, &body, &path);
        if cancel.is_cancelled() {
            return Err(TaskFail::Cancelled);
        }
        match out {
            Ok(summary) => Ok(runner::TaskDone {
                summary,
                notes: Vec::new(),
            }),
            Err(e) => Err(TaskFail::Final(e)),
        }
    }
}
