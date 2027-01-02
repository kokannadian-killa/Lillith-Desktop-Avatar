//! S25 run history and S27 cancel-one-task. Synthetic temp folders and a
//! fake model only (no network, no real model). Temp folders are never
//! removed (Ko's no-delete rule).

use lillith_learn::swarm::control::TaskControls;
use lillith_learn::swarm::history::{self, RunOutcome};
use lillith_learn::swarm::queue::LlmError;
use lillith_learn::swarm::*;
use lillith_mind::llm::Message;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn tmp(name: &str) -> PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let d = std::env::temp_dir().join(format!(
        "lillith-swarm-hc-{name}-{}-{ns:x}",
        std::process::id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

fn text(m: &[Message]) -> String {
    m.iter()
        .map(|x| x.content.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Planner: two tasks, "alpha" and "beta". Workers follow `worker`.
struct Model<F>(F);

impl<F> SwarmLlm for Model<F>
where
    F: Fn(&str) -> String + Send + Sync,
{
    fn complete(
        &self,
        _a: Option<&str>,
        m: &[Message],
        cancel: &dyn Fn() -> bool,
    ) -> Result<String, LlmError> {
        let t = text(m);
        if t.contains("coordinating helper bots") {
            return Ok(r#"[{"task":"alpha"},{"task":"beta"}]"#.into());
        }
        // Wait while watching cancel, like a real request.
        let end = Instant::now() + Duration::from_millis(30);
        while Instant::now() < end {
            if cancel() {
                return Err(LlmError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok((self.0)(&t))
    }
}

fn setup(data: &Path, llm: Arc<dyn SwarmLlm>) -> (BotStore, Arc<LlmQueue>, SwarmConfig) {
    let store_dir = data.join("swarm");
    let mut store = BotStore::open(&store_dir).unwrap();
    store
        .upsert(
            Bot::new("coder", "Coder", Toolset::coder())
                .unwrap()
                .with_scope(&["."])
                .unwrap(),
        )
        .unwrap();
    store.save().unwrap();
    let mut cfg = SwarmConfig::under(data);
    cfg.max_workers = Some(2);
    cfg.backoff_base = Duration::from_millis(5);
    (store, Arc::new(LlmQueue::new(llm)), cfg)
}

#[test]
fn history_saves_runs_privately_and_skips_corrupt_entries() {
    let data = tmp("hist");
    let llm = Arc::new(Model(|t: &str| {
        if t.contains("Result (") {
            r#"{"tool":"done","summary":"wrote it"}"#.into()
        } else {
            r#"{"tool":"write_file","path":"out.txt","body":"hello"}"#.into()
        }
    }));
    let (store, queue, cfg) = setup(&data, llm);
    let store_dir = data.join("swarm");
    let c = Coordinator::new(store, queue, Arc::new(NoCardSurface), cfg)
        .with_cancel(Cancel::with_kill_switch_probe(Arc::new(|| false)));
    let rep = c.run_goal("proj", "make out").unwrap();
    assert_eq!(rep.count(TaskState::Done), 2, "{rep:?}");

    let l = history::list(&store_dir);
    assert!(l.notes.is_empty(), "{:?}", l.notes);
    assert_eq!(l.entries.len(), 1);
    let e = &l.entries[0];
    assert_eq!(e.goal_id, rep.goal_id);
    assert_eq!(e.outcome, RunOutcome::Finished);
    assert_eq!(e.tasks.len(), 2);
    assert!(e.tasks.iter().all(|t| t.output.contains("wrote it")));
    assert!(
        e.produced.iter().any(|f| f == "out.txt"),
        "{:?}",
        e.produced
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let hdir = store_dir.join("history");
        assert_eq!(mode(&hdir), 0o700);
        for f in std::fs::read_dir(&hdir).unwrap().flatten() {
            assert_eq!(mode(&f.path()), 0o600, "{}", f.path().display());
        }
    }

    // A second run adds an entry; nothing old is removed.
    c.run_goal("proj", "make out again").unwrap();
    assert_eq!(history::list(&store_dir).entries.len(), 2);

    // Corrupt entry: skipped with a plain note, no crash, others still listed.
    let hdir = store_dir.join("history");
    std::fs::write(hdir.join("gbroken.json"), b"{not json").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/hostname", hdir.join("glink.json")).unwrap();
    let l = history::list(&store_dir);
    assert_eq!(l.entries.len(), 2);
    assert!(
        l.notes.iter().any(|n| n.contains("gbroken.json")),
        "{:?}",
        l.notes
    );
    #[cfg(unix)]
    assert!(
        l.notes.iter().any(|n| n.contains("glink.json")),
        "{:?}",
        l.notes
    );

    // A symlinked history folder is refused.
    #[cfg(unix)]
    {
        let other = tmp("hist-link");
        let sd = other.join("swarm");
        std::fs::create_dir_all(&sd).unwrap();
        std::os::unix::fs::symlink(&hdir, sd.join("history")).unwrap();
        let l = history::list(&sd);
        assert!(l.entries.is_empty());
        assert!(
            l.notes.iter().any(|n| n.contains("symlink")),
            "{:?}",
            l.notes
        );
    }
}

/// Approval surface that holds every batch card until the task's token
/// fires, and records which tasks asked.
#[derive(Default)]
struct HoldingCards {
    asked: Mutex<Vec<String>>,
    returned_cancelled: Mutex<Vec<String>>,
}

impl Approvals for HoldingCards {
    fn submit(&self, _r: ApprovalRequest, _c: &Cancel) -> ApprovalOutcome {
        ApprovalOutcome::Declined
    }
    fn submit_batch(&self, r: BatchRequest, c: &Cancel) -> BatchAnswer {
        self.asked.lock().unwrap().push(r.task_id.clone());
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            if c.is_cancelled() {
                self.returned_cancelled
                    .lock()
                    .unwrap()
                    .push(r.task_id.clone());
                return BatchAnswer::Cancelled;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        BatchAnswer::Declined
    }
}

#[test]
fn cancel_one_task_leaves_the_other_running_and_withdraws_its_card() {
    let data = tmp("cancel");
    let llm = Arc::new(Model(|t: &str| {
        if t.contains("Your task: alpha") && !t.contains("Result (") {
            r#"{"tool":"shell","commands":["echo alpha"]}"#.into()
        } else {
            r#"{"tool":"done","summary":"beta done"}"#.into()
        }
    }));
    let (store, queue, cfg) = setup(&data, llm);
    let cards = Arc::new(HoldingCards::default());
    let controls = TaskControls::new();
    let run_cancel = Cancel::with_kill_switch_probe(Arc::new(|| false));
    let c = Coordinator::new(store, queue, cards.clone(), cfg)
        .with_cancel(run_cancel.clone())
        .with_controls(controls.clone());
    let ctl = controls.clone();
    let seen = cards.clone();
    let canceller = std::thread::spawn(move || {
        let end = Instant::now() + Duration::from_secs(15);
        while Instant::now() < end {
            let asked = seen.asked.lock().unwrap().clone();
            if let Some(id) = asked.first() {
                assert!(ctl.cancel_task(id));
                assert!(!ctl.cancel_task(id), "second cancel is a no-op");
                return Some(id.clone());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    });
    let rep = c.run_goal("proj", "two things").unwrap();
    let cancelled = canceller.join().unwrap().expect("alpha asked for a card");
    assert!(
        !run_cancel.is_cancelled(),
        "cancelling one task is not Stop all"
    );
    let a = rep.tasks.iter().find(|t| t.task_id == cancelled).unwrap();
    assert_eq!(a.state, TaskState::Cancelled, "{rep:?}");
    assert_eq!(a.result, "cancelled");
    let others: Vec<_> = rep
        .tasks
        .iter()
        .filter(|t| t.task_id != cancelled)
        .collect();
    assert_eq!(others.len(), 1);
    assert_eq!(others[0].state, TaskState::Done, "{rep:?}");
    assert!(cards
        .returned_cancelled
        .lock()
        .unwrap()
        .contains(&cancelled));
    // Written to the audit log like other endings.
    let audit = std::fs::read_to_string(data.join("audit.log")).unwrap_or_default();
    assert!(
        audit.contains(&format!("task={cancelled}")) && audit.contains("state=cancelled"),
        "{audit}"
    );
    // History records the run as cancelled.
    let l = history::list(&data.join("swarm"));
    assert_eq!(l.entries.len(), 1);
    assert_eq!(l.entries[0].outcome, RunOutcome::Cancelled);
}

#[test]
fn cancel_a_queued_task_before_it_starts() {
    let controls = TaskControls::new();
    assert!(controls.cancel_task("g1-2"));
    let t = Cancel::with_kill_switch_probe(Arc::new(|| false)).child();
    controls.register("g1-2", t.clone());
    assert!(
        t.is_cancelled(),
        "a task cancelled while queued starts cancelled"
    );
    let other = Cancel::with_kill_switch_probe(Arc::new(|| false)).child();
    controls.register("g1-1", other.clone());
    assert!(!other.is_cancelled(), "other tasks are untouched");
}
