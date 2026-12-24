//! Swarm bots against the real process-wide kill switch, and the one-click
//! command batch with a real click token. Its own test binary: the stop
//! moves this process's stop epoch, so it must not share a process with
//! other tests. One test, in phases, because the epoch is process-global.
//!
//! Synthetic only: temp folders, a fake model, harmless `echo` / `sleep`
//! commands inside the temp sandbox (unix).

use lillith_core::access::kill_switch;
use lillith_core::soul_contract::ClickConfirm;
use lillith_learn::swarm::tools::{self, BatchError, ToolCtx};
use lillith_learn::swarm::*;
use lillith_mind::llm::Message;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn tmp(name: &str) -> PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let d = std::env::temp_dir().join(format!(
        "lillith-swarm-it-{name}-{}-{ns:x}",
        std::process::id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

/// Stands in for Ko's click on the batch card: clicks Yes for exactly the
/// batch it was shown.
#[derive(Default)]
struct ClickingSurface {
    batches: AtomicUsize,
}

impl Approvals for ClickingSurface {
    fn submit(&self, _r: ApprovalRequest, _c: &Cancel) -> ApprovalOutcome {
        ApprovalOutcome::Declined
    }
    fn submit_batch(&self, r: BatchRequest, _c: &Cancel) -> BatchAnswer {
        self.batches.fetch_add(1, Ordering::SeqCst);
        BatchAnswer::Clicked(ClickConfirm::pointer_clicked(
            "test batch card",
            r.batch.click_fingerprint(),
        ))
    }
}

struct Fake<F>(F);

impl<F> SwarmLlm for Fake<F>
where
    F: Fn(&[Message]) -> String + Send + Sync,
{
    fn complete(
        &self,
        _a: Option<&str>,
        m: &[Message],
        cancel: &dyn Fn() -> bool,
    ) -> Result<String, LlmError> {
        for _ in 0..10 {
            if cancel() {
                return Err(LlmError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        Ok((self.0)(m))
    }
}

fn list(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[cfg(unix)]
fn batch_phase(base: &std::path::Path) {
    let sb = Sandbox::open(&base.join("projects"), "batch").unwrap();
    let ledger = BatchLedger::default();
    let cancel = Cancel::new();
    let audit = base.join("audit.log");
    let scope = list(&["."]);
    let ctx = ToolCtx {
        bot_id: "b",
        task_id: "t",
        toolset: Toolset::coder(),
        scope: &scope,
        sandbox: &sb,
        approvals: &NoCardSurface,
        ledger: &ledger,
        audit_log: Some(&audit),
        cancel: &cancel,
        recent_writes: &[],
    };
    let log = || std::fs::read_to_string(sb.root().join("log.txt")).unwrap_or_default();
    let a = CommandBatch::new(
        &sb,
        list(&["echo one >> log.txt", "echo two >> log.txt"]),
        10,
    )
    .unwrap();
    let click =
        |b: &CommandBatch| ClickConfirm::pointer_clicked("test batch card", b.click_fingerprint());

    // One click runs the whole list, in order, in the sandbox.
    let out = tools::run_batch(&ctx, &a, click(&a)).unwrap();
    assert_eq!(log(), "one\ntwo\n", "{out}");
    // Replay: the same approval again runs nothing.
    assert_eq!(
        tools::run_batch(&ctx, &a, click(&a)),
        Err(BatchError::Replay)
    );
    assert_eq!(log(), "one\ntwo\n");

    // A click for the shown list does not run an edited or reordered one.
    let shown = CommandBatch::new(
        &sb,
        list(&["echo three >> log.txt", "echo four >> log.txt"]),
        10,
    )
    .unwrap();
    for changed in [
        list(&["echo three >> log.txt", "echo FOUR >> log.txt"]),
        list(&["echo four >> log.txt", "echo three >> log.txt"]),
        list(&[
            "echo three >> log.txt",
            "echo four >> log.txt",
            "echo five >> log.txt",
        ]),
        list(&["echo three >> log.txt"]),
    ] {
        let swapped = CommandBatch::new(&sb, changed, 10).unwrap();
        assert_eq!(
            tools::run_batch(&ctx, &swapped, click(&shown)),
            Err(BatchError::Mismatch)
        );
        // The swapped batch's nonce is burnt: even its own click is refused now.
        assert_eq!(
            tools::run_batch(&ctx, &swapped, click(&swapped)),
            Err(BatchError::Replay)
        );
    }
    assert_eq!(log(), "one\ntwo\n", "nothing ran");
    // The batch that was really shown still runs once.
    tools::run_batch(&ctx, &shown, click(&shown)).unwrap();
    assert_eq!(log(), "one\ntwo\nthree\nfour\n");

    // A failing command stops the rest of the batch.
    let f = CommandBatch::new(&sb, list(&["false", "echo after >> log.txt"]), 10).unwrap();
    let out = tools::run_batch(&ctx, &f, click(&f)).unwrap();
    assert!(out.contains("[stopped after command 1]"), "{out}");
    assert!(!log().contains("after"));

    // Through the tool: the surface clicks the batch it was shown.
    let surface = ClickingSurface::default();
    let ctx2 = ToolCtx {
        approvals: &surface,
        ..ctx
    };
    let r = tools::run(
        &ctx2,
        &ToolCall::Shell {
            commands: list(&["echo five >> log.txt"]),
        },
    );
    assert!(r.ok, "{}", r.text);
    assert!(log().ends_with("five\n"));
    let audit = std::fs::read_to_string(&audit).unwrap();
    for s in ["state=approved", "state=replay", "state=mismatch"] {
        assert!(audit.contains(s), "{s}: {audit}");
    }
    assert!(!audit.contains("echo"), "no command text in the audit log");
}

/// True when a bwrap sandbox can start here. CI has no bubblewrap, so tests
/// that run real sandboxed commands skip there, like the workers' ones.
fn sandbox_works(test: &str) -> bool {
    let ok = lillith_core::proc::command("bwrap")
        .args(["--ro-bind", "/", "/", "--unshare-user", "--unshare-pid"])
        .args(["--unshare-net", "--proc", "/proc", "--dev", "/dev", "true"])
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        eprintln!("SKIP {test}: bwrap can't create a sandbox here");
    }
    ok
}

#[test]
fn batches_need_their_own_click_and_stop_cancels_every_bot_but_red_does_not() {
    if !sandbox_works("batches_need_their_own_click_and_stop_cancels_every_bot_but_red_does_not") {
        return;
    }
    let base = tmp("stop");
    #[cfg(unix)]
    batch_phase(&base);

    // ---- the swarm under the real kill switch ----
    let data = base.join("data");
    let mut store = BotStore::open(&data.join("swarm")).unwrap();
    for id in ["s1", "s2", "s3"] {
        store
            .upsert(
                Bot::new(id, id, Toolset::coder())
                    .unwrap()
                    .with_scope(&["."])
                    .unwrap(),
            )
            .unwrap();
    }
    store.save().unwrap();
    let mut cfg = SwarmConfig::under(&data);
    cfg.max_workers = Some(3);
    cfg.max_steps = 100_000;
    cfg.backoff_base = Duration::from_millis(5);
    let calls = Arc::new(AtomicUsize::new(0));
    let c2 = calls.clone();
    let fake = Fake(move |m: &[Message]| {
        c2.fetch_add(1, Ordering::SeqCst);
        if m[0].content.starts_with("You are Lillith, coordinating") {
            return r#"["sleeper", "lister a", "lister b", "lister c"]"#.into();
        }
        if cfg!(unix) && m[1].content.ends_with("Your task: sleeper") && m.len() == 2 {
            return r#"{"tool":"shell","commands":["sleep 30"]}"#.into();
        }
        r#"{"tool":"list_dir","path":"."}"#.into()
    });
    let surface = Arc::new(ClickingSurface::default());
    let (tx, rx) = std::sync::mpsc::channel();
    let coord = Coordinator::new(
        store,
        Arc::new(LlmQueue::new(Arc::new(fake))),
        surface.clone(),
        cfg,
    )
    .with_events(tx);
    let real = Cancel::new();
    let report = Mutex::new(None);
    std::thread::scope(|s| {
        let h = s.spawn(|| *report.lock().unwrap() = Some(coord.run_goal("p", "work forever")));
        std::thread::sleep(Duration::from_millis(400));
        // "red" / "OOC: stop": hushes her voice, nothing else.
        assert!(kill_switch::is_safeword("red"));
        kill_switch::hush();
        std::thread::sleep(Duration::from_millis(400));
        assert!(!h.is_finished(), "the safeword stopped the bots");
        assert!(!real.is_cancelled(), "the safeword cancelled a token");
        let before = calls.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            calls.load(Ordering::SeqCst) > before,
            "bots kept working after red"
        );
        // Ctrl-C / Stop / the kill switch.
        let t = Instant::now();
        kill_switch::stop_process();
        h.join().unwrap();
        // `sleep 30` was killed by the runner, not waited out.
        assert!(
            t.elapsed() < Duration::from_secs(8),
            "stop took {:?}",
            t.elapsed()
        );
    });
    assert!(real.is_cancelled());
    let rep = report.into_inner().unwrap().unwrap().unwrap();
    assert_eq!(rep.tasks.len(), 4);
    assert!(
        rep.tasks.iter().all(|t| t.state == TaskState::Cancelled),
        "{rep:?}"
    );
    if cfg!(unix) {
        assert_eq!(
            surface.batches.load(Ordering::SeqCst),
            1,
            "the sleeper's batch was approved"
        );
    }
    let n = calls.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        n,
        "nothing asks the model after the stop"
    );
    assert!(rx
        .try_iter()
        .any(|e| matches!(e, SwarmEvent::GoalDone { cancelled: 4, .. })));
    let saved = BotStore::open(&data.join("swarm")).unwrap();
    assert!(saved
        .bots()
        .iter()
        .flat_map(|b| &b.tasks)
        .all(|t| t.state == TaskState::Cancelled));
    assert_eq!(coord.run_goal("p", "again"), Err(SwarmError::Stopped));
}
