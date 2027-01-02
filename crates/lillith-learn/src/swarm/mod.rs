//! Swarm bots (docs/BOTS.md, "Swarm"), slice 1: the engine behind
//! Lillith's bot swarm. Nothing here has a UI yet (slice 2).
//!
//! - [`bot`]: a bot (id, name, persona, instructions, toolset, model alias,
//!   declared file scope, memory, task list). The model endpoint is fixed at
//!   `http://127.0.0.1:8080`; anything else is refused.
//! - [`store`]: bots, memory and tasks in `<data>/swarm/bots.json`
//!   (versioned, 0600 / 0700), reloaded on start.
//! - [`sandbox`]: one folder per project; `..`, symlink escapes and
//!   absolute paths outside are refused.
//! - [`tools`]: what a bot may do. Edits inside the bot's file scope run;
//!   edits outside it (or outside the sandbox) and every delete become a
//!   one-item Soul Contract plan ([`lillith_core::access::plan::ChangePlan`],
//!   risk tiers from [`lillith_core::access::risk`]) that only a clicked Yes
//!   runs. Commands go as a batch on one card; the click is bound to a hash
//!   of a fresh single-use nonce and the exact ordered command list, and they
//!   run through the existing command runner. `web_fetch` is off by default
//!   and has no network path in slice 1.
//! - [`queue`]: one model request at a time (one llama-server), FIFO,
//!   cancellable; it also takes the shared [`crate::LlmGate`] so chat wins.
//! - [`runner`] / [`coordinator`]: Lillith splits a goal (model plan or a
//!   deterministic split), assigns tasks, runs them in parallel within the
//!   CPU / RAM budget, retries with [`crate::workers::backoff_delay`],
//!   emits [`SwarmEvent`]s and writes `SWARM` audit lines (fail closed).
//!
//! **Stopping.** Every [`Cancel`] also watches the process-wide kill
//! switch ([`lillith_core::access::kill_switch::stopped_since`]): Ctrl-C,
//! Stop all, SIGTERM and a stop from another Lillith process (the
//! cross-process stop barrier) cancel every bot, every queued request and
//! the in-flight model call; commands Ko approved run under the command
//! runner, which kills its process tree on the same stop. The safeword
//! ("red" / "OOC: stop") only hushes her voice and does **not** stop bots.

pub mod bot;
pub mod control;
pub mod coordinator;
pub mod history;
pub mod queue;
pub mod redact;
pub mod roles;
pub mod runner;
pub mod sandbox;
pub mod store;
pub mod tools;

#[cfg(test)]
mod tests;

pub use bot::{Bot, ModelSpec, Task, TaskState, Toolset};
pub use coordinator::{Coordinator, GoalReport, PlanSource, PlannedTask, TaskReport};
pub use queue::{LlmError, LlmQueue, LocalLlm, SwarmLlm};
pub use sandbox::Sandbox;
pub use store::BotStore;
pub use tools::{
    ApprovalOutcome, ApprovalRequest, Approvals, BatchAnswer, BatchError, BatchLedger,
    BatchRequest, CommandBatch, NoCardSurface, ToolCall,
};

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Default lifespan of one swarm run, and of each bot's task: 30 minutes.
pub const DEFAULT_TIME_LIMIT: Duration = Duration::from_secs(30 * 60);
/// Hard upper bound on the lifespan, whatever the setting says: 4 hours.
pub const MAX_TIME_LIMIT: Duration = Duration::from_secs(4 * 60 * 60);
/// Shortest lifespan the Settings panel accepts (the engine takes less, for tests).
pub const MIN_TIME_LIMIT: Duration = Duration::from_secs(60);

/// Hard cap on parallel bots, whatever the config says.
pub const HARD_MAX_WORKERS: usize = 16;
/// RAM kept free for the model server and the desktop (MiB).
pub const RAM_RESERVE_MB: u64 = 2048;

/// A stop token: its own flag, its parent's, and the process-wide kill
/// switch (never the safeword's hush).
#[derive(Clone)]
pub struct Cancel {
    flags: Vec<Arc<AtomicBool>>,
    /// Lifespan flags, one per token level (a child sees its parents').
    timeouts: Vec<Arc<AtomicBool>>,
    kill: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl std::fmt::Debug for Cancel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cancel")
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}

impl Default for Cancel {
    fn default() -> Self {
        Self::new()
    }
}

impl Cancel {
    /// A token that also fires on any kill-switch stop after now.
    pub fn new() -> Self {
        let start = lillith_core::access::kill_switch::epoch();
        Self::with_kill_switch_probe(Arc::new(move || {
            lillith_core::access::kill_switch::stopped_since(start)
        }))
    }

    /// A token whose kill-switch check is `probe` (tests).
    pub fn with_kill_switch_probe(probe: Arc<dyn Fn() -> bool + Send + Sync>) -> Self {
        Self {
            flags: vec![Arc::new(AtomicBool::new(false))],
            timeouts: vec![Arc::new(AtomicBool::new(false))],
            kill: probe,
        }
    }

    /// A child: cancelled with this one, or on its own.
    pub fn child(&self) -> Self {
        let mut c = self.clone();
        c.flags.push(Arc::new(AtomicBool::new(false)));
        c.timeouts.push(Arc::new(AtomicBool::new(false)));
        c
    }

    /// The lifespan ran out: marks this token timed out and cancels it, so
    /// everything that stops on [`Cancel::is_cancelled`] stops the same way.
    pub fn time_out(&self) {
        if let Some(f) = self.timeouts.last() {
            f.store(true, Ordering::SeqCst);
        }
        self.cancel();
    }

    /// This token (or a parent) was cancelled by its lifespan running out.
    pub fn timed_out(&self) -> bool {
        self.timeouts.iter().any(|f| f.load(Ordering::SeqCst))
    }

    /// Cancels this token through [`Cancel::time_out`] once `limit` has
    /// passed, unless it is cancelled earlier or `done` is set (the run or
    /// task ended). Returns the `done` flag to set when finished.
    pub fn arm_lifespan(&self, limit: Duration) -> Arc<AtomicBool> {
        let done = Arc::new(AtomicBool::new(false));
        let (c, d) = (self.clone(), done.clone());
        let step = Duration::from_millis(20).min(limit.max(Duration::from_millis(1)));
        let _ = std::thread::Builder::new()
            .name("swarm-lifespan".into())
            .spawn(move || {
                let end = std::time::Instant::now() + limit;
                loop {
                    if d.load(Ordering::SeqCst) || c.is_cancelled() {
                        return;
                    }
                    if std::time::Instant::now() >= end {
                        if !d.load(Ordering::SeqCst) && !c.is_cancelled() {
                            c.time_out();
                        }
                        return;
                    }
                    std::thread::sleep(step);
                }
            });
        done
    }

    /// Cancels this token (and its children).
    pub fn cancel(&self) {
        if let Some(f) = self.flags.last() {
            f.store(true, Ordering::SeqCst);
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.flags.iter().any(|f| f.load(Ordering::SeqCst)) || (self.kill)()
    }
}

/// Why a goal could not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwarmError {
    EmptyGoal,
    NoBots,
    Stopped,
    Sandbox(String),
    /// The audit line could not be written (the swarm stops; fail closed).
    Audit(String),
}

impl std::fmt::Display for SwarmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SwarmError::EmptyGoal => write!(f, "the goal is empty"),
            SwarmError::NoBots => write!(f, "no bot is switched on"),
            SwarmError::Stopped => write!(f, "the swarm is stopped"),
            SwarmError::Sandbox(e) => write!(f, "project sandbox: {e}"),
            SwarmError::Audit(e) => write!(f, "audit log: {e}; the swarm stopped"),
        }
    }
}

/// Progress, for chat and the future Bots panel. Never file contents or
/// command text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwarmEvent {
    Planned {
        goal_id: String,
        source: &'static str,
        /// (task id, bot id, title)
        tasks: Vec<(String, String, String)>,
    },
    Started {
        task_id: String,
        bot_id: String,
        attempt: u32,
    },
    Tool {
        task_id: String,
        bot_id: String,
        tool: &'static str,
        tier: &'static str,
        ok: bool,
    },
    Retry {
        task_id: String,
        attempt: u32,
        delay: Duration,
    },
    Finished {
        task_id: String,
        bot_id: String,
        state: &'static str,
        result: String,
    },
    GoalDone {
        goal_id: String,
        done: usize,
        failed: usize,
        cancelled: usize,
    },
}

/// Swarm settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwarmConfig {
    /// Where project sandboxes live (`<data>/swarm/projects`).
    pub projects_dir: PathBuf,
    /// Lillith's audit log (`SWARM` lines).
    pub audit_log: PathBuf,
    /// Parallel bots; `None` = from cores and free RAM ([`derive_max_workers`]).
    pub max_workers: Option<usize>,
    /// RAM budget per running bot (MiB).
    pub per_worker_mb: u64,
    pub max_attempts: u32,
    pub backoff_base: Duration,
    /// Model turns per attempt.
    pub max_steps: u32,
    pub max_tasks: usize,
    /// Model alias for Lillith's own planning call.
    pub planner_alias: Option<String>,
    /// Lifespan of one run and of each bot's task ([`SwarmConfig::time_limit`]).
    /// Time spent waiting on an approval card counts: a forgotten card
    /// expires with the run.
    pub time_limit: Duration,
}

impl SwarmConfig {
    /// Defaults under `data` (Lillith's data dir).
    pub fn under(data: &std::path::Path) -> Self {
        Self {
            projects_dir: data.join("swarm").join("projects"),
            audit_log: data.join("audit.log"),
            max_workers: None,
            per_worker_mb: 512,
            max_attempts: 3,
            backoff_base: Duration::from_secs(2),
            max_steps: 12,
            max_tasks: 12,
            planner_alias: None,
            time_limit: DEFAULT_TIME_LIMIT,
        }
    }

    /// The lifespan in force: `time_limit` capped at [`MAX_TIME_LIMIT`]
    /// (zero means the default).
    pub fn time_limit(&self) -> Duration {
        if self.time_limit.is_zero() {
            DEFAULT_TIME_LIMIT
        } else {
            self.time_limit.min(MAX_TIME_LIMIT)
        }
    }

    /// The parallel-bot limit: the configured one (clamped to
    /// 1..=[`HARD_MAX_WORKERS`]), else derived from this machine.
    pub fn max_workers(&self) -> usize {
        match self.max_workers {
            Some(n) => n.clamp(1, HARD_MAX_WORKERS),
            None => derive_max_workers(
                std::thread::available_parallelism().map_or(1, |n| n.get()),
                available_ram_mb(),
                self.per_worker_mb,
                HARD_MAX_WORKERS,
            ),
        }
    }
}

/// Parallel bots for `cores` CPUs and `avail_mb` free RAM: one core is left
/// for the desktop and the model, [`RAM_RESERVE_MB`] stays free, each bot
/// gets `per_worker_mb`; at least 1, at most `cap`.
pub fn derive_max_workers(
    cores: usize,
    avail_mb: Option<u64>,
    per_worker_mb: u64,
    cap: usize,
) -> usize {
    let by_cpu = cores.saturating_sub(1).max(1);
    let by_ram = avail_mb
        .map(|m| (m.saturating_sub(RAM_RESERVE_MB) / per_worker_mb.max(1)) as usize)
        .unwrap_or(by_cpu)
        .max(1);
    by_cpu.min(by_ram).min(cap.max(1))
}

/// `MemAvailable` in MiB (Linux `/proc/meminfo`; `None` elsewhere).
pub fn available_ram_mb() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/meminfo").ok()?;
    parse_meminfo(&s)
}

/// The `MemAvailable:` line of a `/proc/meminfo` text, in MiB.
pub fn parse_meminfo(s: &str) -> Option<u64> {
    let l = s.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kb: u64 = l.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}
