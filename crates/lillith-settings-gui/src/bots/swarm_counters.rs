//! Live counters for Settings > Bots > Swarm.
//!
//! Every number here is derived from what the swarm engine really reported
//! to the panel: the task board (fed by the engine's progress events), the
//! approval cards the engine sent back, the roster, and the running goal's
//! own clock and stop token. Nothing is estimated or filled in.
//!
//! Model requests queued / running and tokens per second are deliberately
//! not shown: the model queue lives inside the goal's worker thread and the
//! engine emits no event or counter for it, and the model backend returns
//! only reply text (no token timings). Showing either would be a guess.

use super::{BoardStatus, SwarmUi};
use egui::RichText;
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// Clock of the latest goal started from this panel.
#[derive(Debug, Clone, Default)]
pub(crate) struct RunClock {
    started: Option<Instant>,
    /// Set when the goal's result arrived; elapsed stops growing then.
    ended: Option<Instant>,
    /// The time limit that goal ran with.
    limit: Duration,
    timed_out: bool,
}

impl RunClock {
    pub(crate) fn start(&mut self, now: Instant, limit: Duration) {
        self.started = Some(now);
        self.ended = None;
        self.limit = limit;
        self.timed_out = false;
    }

    pub(crate) fn finish(&mut self, now: Instant, timed_out: bool) {
        if self.started.is_some() && self.ended.is_none() {
            self.ended = Some(now);
            self.timed_out = timed_out;
        }
    }
}

/// The counters shown in the Swarm view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveCounters {
    /// Bots with a task running, retrying or waiting for a click.
    pub bots_working: usize,
    /// Switched-on bots that are not working.
    pub bots_idle: usize,
    /// Tasks queued or waiting to retry.
    pub tasks_waiting: usize,
    /// Tasks running or waiting for an approval click.
    pub tasks_running: usize,
    pub tasks_done: usize,
    pub tasks_failed: usize,
    /// Tasks stopped (Stop all, the kill switch, the time limit, or one
    /// task cancelled while the rest of the goal goes on).
    pub tasks_stopped: usize,
    pub approvals_waiting: usize,
    /// Time the latest goal has run (frozen when it ended); `None` before
    /// any goal ran in this window.
    pub elapsed: Option<Duration>,
    /// The latest goal's time limit; `None` before any goal ran.
    pub limit: Option<Duration>,
    pub timed_out: bool,
    pub goal_running: bool,
}

/// One board row, as far as the counters care: (bot id, status).
pub type Row<'a> = (&'a str, BoardStatus);

/// Counts from board rows, the roster of switched-on bot ids, and the
/// number of approval cards waiting.
pub fn count(
    rows: &[Row<'_>],
    enabled_bots: &[&str],
    approvals_waiting: usize,
    goal_running: bool,
) -> LiveCounters {
    let mut c = LiveCounters {
        bots_working: 0,
        bots_idle: 0,
        tasks_waiting: 0,
        tasks_running: 0,
        tasks_done: 0,
        tasks_failed: 0,
        tasks_stopped: 0,
        approvals_waiting,
        elapsed: None,
        limit: None,
        timed_out: false,
        goal_running,
    };
    let mut working: BTreeSet<&str> = BTreeSet::new();
    for (bot, st) in rows {
        match st {
            BoardStatus::Queued => c.tasks_waiting += 1,
            BoardStatus::Retrying => {
                c.tasks_waiting += 1;
                working.insert(bot);
            }
            BoardStatus::Running | BoardStatus::WaitingApproval => {
                c.tasks_running += 1;
                working.insert(bot);
            }
            BoardStatus::Done => c.tasks_done += 1,
            BoardStatus::Failed => c.tasks_failed += 1,
            BoardStatus::Stopped => c.tasks_stopped += 1,
        }
    }
    // A goal that is over has no bot working, whatever a stale row says.
    if !goal_running {
        working.clear();
    }
    let roster: BTreeSet<&str> = enabled_bots.iter().copied().collect();
    c.bots_working = working.len();
    c.bots_idle = roster.difference(&working).count();
    c
}

fn mmss(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}", s / 60, s % 60)
}

impl LiveCounters {
    /// The lines drawn in the panel.
    pub fn lines(&self) -> Vec<String> {
        let mut v = vec![
            format!(
                "Bots: {} working, {} idle",
                self.bots_working, self.bots_idle
            ),
            format!(
                "Tasks: {} waiting, {} running, {} done, {} failed, {} stopped",
                self.tasks_waiting,
                self.tasks_running,
                self.tasks_done,
                self.tasks_failed,
                self.tasks_stopped
            ),
            format!(
                "Approvals waiting for your click: {}",
                self.approvals_waiting
            ),
        ];
        v.push(match (self.elapsed, self.limit) {
            (Some(e), Some(l)) => {
                let state = if self.timed_out {
                    " (timed out)"
                } else if self.goal_running {
                    ""
                } else {
                    " (goal ended)"
                };
                format!("Time: {} of {} limit{state}", mmss(e), mmss(l))
            }
            _ => "Time: no goal has run in this window yet".to_string(),
        });
        v
    }
}

impl SwarmUi {
    /// The live counters, from the board, cards, roster and goal clock.
    pub fn live_counters(&self) -> LiveCounters {
        self.live_counters_at(Instant::now())
    }

    pub(crate) fn live_counters_at(&self, now: Instant) -> LiveCounters {
        let rows: Vec<Row<'_>> = self
            .board
            .iter()
            .map(|t| (t.bot_id.as_str(), t.status))
            .collect();
        let enabled: Vec<&str> = self
            .bots()
            .iter()
            .filter(|b| b.enabled)
            .map(|b| b.id.as_str())
            .collect();
        let mut c = count(&rows, &enabled, self.cards.len(), self.running());
        let clock = &self.counter_clock;
        if let Some(s) = clock.started {
            let end = clock.ended.unwrap_or(now);
            c.elapsed = Some(end.saturating_duration_since(s));
            c.limit = Some(clock.limit);
            c.timed_out = clock.timed_out;
        }
        c
    }

    /// Draws the live counters.
    pub(crate) fn counters_ui(&mut self, ui: &mut egui::Ui) {
        let c = self.live_counters();
        ui.add_space(4.0);
        ui.label(RichText::new("LIVE COUNTERS").strong());
        for l in c.lines() {
            ui.label(RichText::new(l).small().color(c32(pal::TEXT_DIM)));
        }
        if c.goal_running {
            // Keep the elapsed time ticking while a goal runs.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BoardStatus::*;

    #[test]
    fn counts_each_state_and_bots_working_or_idle() {
        let rows = [
            ("a", Running),
            ("a", WaitingApproval),
            ("b", Queued),
            ("c", Retrying),
            ("d", Done),
            ("e", Failed),
            ("f", Stopped),
        ];
        let c = count(&rows, &["a", "b", "c", "d", "e", "f", "g"], 1, true);
        assert_eq!(c.tasks_waiting, 2);
        assert_eq!(c.tasks_running, 2);
        assert_eq!(c.tasks_done, 1);
        assert_eq!(c.tasks_failed, 1);
        assert_eq!(c.tasks_stopped, 1);
        assert_eq!(c.approvals_waiting, 1);
        assert_eq!(c.bots_working, 2, "bot a once, plus retrying bot c");
        assert_eq!(c.bots_idle, 5);
    }

    #[test]
    fn one_task_cancelled_while_the_goal_goes_on_counts_as_stopped() {
        let rows = [("a", Stopped), ("b", Running), ("c", Queued)];
        let c = count(&rows, &["a", "b", "c"], 0, true);
        assert_eq!(c.tasks_stopped, 1);
        assert_eq!(c.tasks_running, 1);
        assert_eq!(c.tasks_waiting, 1);
        assert_eq!(c.bots_working, 1);
        assert_eq!(c.bots_idle, 2);
        assert!(c.goal_running);
    }

    #[test]
    fn stop_all_leaves_nothing_running_or_working() {
        let rows = [("a", Stopped), ("b", Stopped), ("c", Done)];
        let c = count(&rows, &["a", "b", "c"], 0, false);
        assert_eq!(c.tasks_stopped, 2);
        assert_eq!(c.tasks_running, 0);
        assert_eq!(c.bots_working, 0);
        assert_eq!(c.bots_idle, 3);
    }

    #[test]
    fn failure_and_time_out_are_counted_from_rows() {
        let failed = count(&[("a", Failed), ("b", Done)], &["a", "b"], 0, false);
        assert_eq!((failed.tasks_failed, failed.tasks_done), (1, 1));
        let timed = count(&[("a", Stopped), ("b", Stopped)], &["a", "b"], 0, false);
        assert_eq!(timed.tasks_stopped, 2);
        assert_eq!(timed.bots_working, 0);
    }

    #[test]
    fn lines_show_no_time_before_a_goal_and_real_time_after() {
        let mut c = count(&[], &["a"], 0, false);
        assert!(c.lines()[3].contains("no goal has run"));
        c.elapsed = Some(Duration::from_secs(65));
        c.limit = Some(Duration::from_secs(1800));
        c.timed_out = true;
        assert_eq!(c.lines()[3], "Time: 1:05 of 30:00 limit (timed out)");
        assert_eq!(c.bots_idle, 1);
    }

    #[test]
    fn clock_freezes_when_the_goal_ends() {
        let t0 = Instant::now();
        let mut k = RunClock::default();
        k.start(t0, Duration::from_secs(60));
        k.finish(t0 + Duration::from_secs(5), false);
        k.finish(t0 + Duration::from_secs(50), true);
        assert_eq!(k.ended, Some(t0 + Duration::from_secs(5)));
        assert!(!k.timed_out);
    }
}

#[cfg(test)]
mod panel_tests {
    use super::*;
    use crate::bots::swarm_ui::{GoalRunner, RunJob};
    use lillith_learn::swarm::{BotStore, SwarmConfig, SwarmEvent};
    use std::sync::Arc;

    struct NoRunner;
    impl GoalRunner for NoRunner {
        fn run(&self, _job: RunJob) -> Result<lillith_learn::swarm::GoalReport, String> {
            Err("not run in tests".into())
        }
    }

    /// Test runner that keeps the goal running until its stop token is set,
    /// with a time limit so a test can never hang on it.
    struct WaitRunner;
    impl GoalRunner for WaitRunner {
        fn run(&self, job: RunJob) -> Result<lillith_learn::swarm::GoalReport, String> {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !job.cancel.is_cancelled() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err("stopped in tests".into())
        }
    }

    fn panel(tag: &str) -> (std::path::PathBuf, SwarmUi) {
        let d = std::env::temp_dir().join(format!(
            "lillith-swarm-counters-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut store = BotStore::open(&d.join("swarm")).unwrap();
        for id in ["ann", "bob", "cat"] {
            store
                .upsert(
                    lillith_learn::swarm::Bot::new(id, id, lillith_learn::swarm::Toolset::coder())
                        .unwrap(),
                )
                .unwrap();
        }
        store.save().unwrap();
        let s = SwarmUi::open(
            d.join("swarm"),
            SwarmConfig::under(&d),
            None,
            Arc::new(NoRunner),
        );
        (d, s)
    }

    fn planned() -> SwarmEvent {
        SwarmEvent::Planned {
            goal_id: "g1".into(),
            source: "test",
            tasks: vec![
                ("t1".into(), "ann".into(), "one".into()),
                ("t2".into(), "bob".into(), "two".into()),
                ("t3".into(), "cat".into(), "three".into()),
            ],
        }
    }

    fn finished(task: &str, bot: &str, state: &'static str) -> SwarmEvent {
        SwarmEvent::Finished {
            task_id: task.into(),
            bot_id: bot.into(),
            state,
            result: String::new(),
        }
    }

    #[test]
    fn panel_counters_follow_engine_events_including_one_cancelled_task() {
        let (d, mut s) = panel("events");
        assert_eq!(s.live_counters().elapsed, None);
        s.on_event(planned());
        let c = s.live_counters();
        assert_eq!(c.tasks_waiting, 3);
        s.on_event(SwarmEvent::Started {
            task_id: "t1".into(),
            bot_id: "ann".into(),
            attempt: 1,
        });
        s.on_event(SwarmEvent::Started {
            task_id: "t2".into(),
            bot_id: "bob".into(),
            attempt: 1,
        });
        // One task cancelled while the rest of the goal continues.
        s.on_event(finished("t2", "bob", "cancelled"));
        s.on_event(finished("t3", "cat", "failed"));
        // The goal is not running in this test (no thread), so no bot counts
        // as working; the task states still come from the events.
        let c = s.live_counters();
        assert_eq!(c.tasks_running, 1);
        assert_eq!(c.tasks_stopped, 1);
        assert_eq!(c.tasks_failed, 1);
        assert_eq!(c.tasks_waiting, 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stop_all_marks_unfinished_tasks_stopped_in_the_counters() {
        let (d, mut s) = panel("stop");
        // Keep the goal running until stop_all, so poll cannot collect a
        // finished result before the goal_running check.
        s.runner = Arc::new(WaitRunner);
        s.goal = "do things".into();
        s.run_goal().unwrap();
        s.on_event(planned());
        s.poll();
        s.on_event(SwarmEvent::Started {
            task_id: "t1".into(),
            bot_id: "ann".into(),
            attempt: 1,
        });
        // Events are only read by poll; feed directly for the board.
        let c = s.live_counters();
        assert!(c.goal_running);
        assert!(c.elapsed.is_some() && c.limit == Some(s.time_limit()));
        s.stop_all("test");
        let c = s.live_counters();
        assert_eq!(c.tasks_stopped, 3);
        assert_eq!(c.bots_working, 0);
        s.poll();
        let _ = std::fs::remove_dir_all(&d);
    }
}
