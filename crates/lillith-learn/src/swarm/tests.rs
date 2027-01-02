//! Swarm slice 1 tests: synthetic temp dirs and a fake model only (no
//! network, no real commands).

use super::bot::{check_alias, check_endpoint, Bot, Task, TaskState, Toolset, ENDPOINT};
use super::coordinator::{assign, fallback_plan, parse_plan, PlanSource, PlannedTask};
use super::queue::{LlmError, LlmQueue, SwarmLlm};
use super::sandbox::{Sandbox, SandboxError};
use super::store::{BotStore, StoreError, SCHEMA};
use super::tools::{
    self, ApprovalOutcome, ApprovalRequest, Approvals, BatchAnswer, BatchLedger, BatchRequest,
    CommandBatch, NoCardSurface, ToolCall, ToolCtx,
};
use super::*;
use lillith_core::access::plan::PlanRequest;
use lillith_core::access::risk::RiskTier;
use lillith_mind::llm::Message;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A fresh temp folder (never removed: Ko's no-delete rule).
fn tmp(name: &str) -> PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let d = std::env::temp_dir().join(format!(
        "lillith-swarm-{name}-{}-{ns:x}",
        std::process::id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

#[cfg(unix)]
fn mode(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

type Script = dyn Fn(Option<&str>, &[Message]) -> Result<String, LlmError> + Send + Sync;

/// A fake model: a script, a call count and the most requests it ever saw
/// at once.
struct Fake {
    script: Box<Script>,
    calls: AtomicUsize,
    inflight: AtomicUsize,
    max_inflight: AtomicUsize,
    delay: Duration,
}

impl Fake {
    fn new(
        delay: Duration,
        f: impl Fn(Option<&str>, &[Message]) -> Result<String, LlmError> + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            script: Box::new(f),
            calls: AtomicUsize::new(0),
            inflight: AtomicUsize::new(0),
            max_inflight: AtomicUsize::new(0),
            delay,
        })
    }
}

impl SwarmLlm for Fake {
    fn complete(
        &self,
        alias: Option<&str>,
        m: &[Message],
        cancel: &dyn Fn() -> bool,
    ) -> Result<String, LlmError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let n = self.inflight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_inflight.fetch_max(n, Ordering::SeqCst);
        let end = Instant::now() + self.delay;
        while Instant::now() < end {
            if cancel() {
                self.inflight.fetch_sub(1, Ordering::SeqCst);
                return Err(LlmError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let out = (self.script)(alias, m);
        self.inflight.fetch_sub(1, Ordering::SeqCst);
        out
    }
}

/// Records gated requests; answers with a fixed outcome, declines every
/// batch (unit tests never mint a click). Runs nothing.
#[derive(Default)]
struct Recorder {
    seen: Mutex<Vec<ApprovalRequest>>,
    batches: Mutex<Vec<BatchRequest>>,
    answer: Mutex<Option<ApprovalOutcome>>,
}

impl Approvals for Recorder {
    fn submit(&self, req: ApprovalRequest, _c: &Cancel) -> ApprovalOutcome {
        self.seen.lock().unwrap().push(req);
        self.answer
            .lock()
            .unwrap()
            .clone()
            .unwrap_or(ApprovalOutcome::Declined)
    }
    fn submit_batch(&self, req: BatchRequest, _c: &Cancel) -> BatchAnswer {
        self.batches.lock().unwrap().push(req);
        BatchAnswer::Declined
    }
}

fn no_kill() -> Cancel {
    Cancel::with_kill_switch_probe(Arc::new(|| false))
}

fn coder(id: &str) -> Bot {
    Bot::new(id, &format!("Bot {id}"), Toolset::coder())
        .unwrap()
        .with_scope(&["."])
        .unwrap()
}

// ---- bot ----

#[test]
fn only_the_fixed_loopback_endpoint_is_accepted() {
    assert_eq!(check_endpoint("http://127.0.0.1:8080"), Ok(ENDPOINT));
    assert_eq!(check_endpoint("http://127.0.0.1:8080/"), Ok(ENDPOINT));
    for bad in [
        "http://127.0.0.1:8081",
        "http://localhost:8080",
        "https://127.0.0.1:8080",
        "http://10.0.0.5:8080",
        "http://api.example.com",
        "http://127.0.0.1:8080/v1@evil.example",
        "",
    ] {
        assert!(check_endpoint(bad).is_err(), "{bad}");
    }
    let mut b = coder("a");
    b.model.endpoint = "http://192.168.1.2:8080".into();
    assert!(b.check().is_err());
}

#[test]
fn web_fetch_is_off_by_default_and_aliases_are_names() {
    assert!(!Toolset::default().web_fetch);
    assert!(!Toolset::coder().web_fetch);
    assert!(check_alias("qwen2.5-coder-7b-instruct-q4_k_m.gguf").is_ok());
    for bad in [
        "",
        "../x.gguf",
        "/models/x.gguf",
        "a b",
        ".hidden",
        &"x".repeat(200),
    ] {
        assert!(check_alias(bad).is_err(), "{bad}");
    }
    assert!(Bot::new("Bad Id", "x", Toolset::default()).is_err());
    let b = coder("c").with_alias("coder-7b").unwrap();
    assert_eq!(b.model.alias.as_deref(), Some("coder-7b"));
}

#[test]
fn memory_is_capped_one_line_each() {
    let mut b = coder("m");
    for i in 0..(bot::MAX_MEMORY + 5) {
        b.remember(&format!("note\t{i}\nline"));
    }
    assert_eq!(b.memory.len(), bot::MAX_MEMORY);
    assert_eq!(b.memory[0], "note 5 line");
    b.remember("   ");
    assert_eq!(b.memory.len(), bot::MAX_MEMORY);
}

// ---- store ----

#[test]
fn store_round_trips_private_and_reloads() {
    let d = tmp("store").join("swarm");
    let mut s = BotStore::open(&d).unwrap();
    let ids: Vec<&str> = s.bots().iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, vec!["scout", "scribe", "phantom"]);
    assert!(!d.exists(), "opening a new store writes nothing");
    let mut b = coder("builder").with_alias("coder-7b").unwrap();
    b.persona = "Careful.".into();
    b.remember("uses cargo");
    b.tasks.push(Task {
        id: "g1-1".into(),
        goal_id: "g1".into(),
        title: "write it".into(),
        state: TaskState::Running,
        attempts: 1,
        result: String::new(),
    });
    s.upsert(b.clone()).unwrap();
    s.save().unwrap();
    #[cfg(unix)]
    {
        assert_eq!(mode(&d), 0o700);
        assert_eq!(mode(&s.path()), 0o600);
    }
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(s.path()).unwrap()).unwrap();
    assert_eq!(v["schema"], SCHEMA);
    assert_eq!(
        v["roster_offered"],
        serde_json::json!(["scout", "scribe", "phantom"])
    );
    let again = BotStore::open(&d).unwrap();
    let ids: Vec<&str> = again.bots().iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, vec!["scout", "scribe", "phantom", "builder"]);
    for role in super::roles::default_roster() {
        assert_eq!(again.get(&role.id).unwrap(), &role);
    }
    let r = again.get("builder").unwrap();
    assert_eq!(r.memory, vec!["uses cargo".to_string()]);
    assert_eq!(r.model.alias.as_deref(), Some("coder-7b"));
    assert_eq!(r.persona, "Careful.");
    // A task that was running when the app died comes back pending.
    assert_eq!(r.tasks[0].state, TaskState::Pending);
    assert_eq!(r.scope, vec![".".to_string()]);
}

#[test]
fn schema_1_files_load_with_an_empty_scope_and_scopes_are_checked() {
    let d = tmp("schema1");
    std::fs::write(
        d.join(store::STORE_FILE),
        r#"{"schema":1,"bots":[{"id":"old","name":"Old","toolset":{"files":true}}]}"#,
    )
    .unwrap();
    let s = BotStore::open(&d).unwrap();
    assert!(s.get("old").unwrap().scope.is_empty(), "every edit asks");
    s.save().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(s.path()).unwrap()).unwrap();
    assert_eq!(v["schema"], 2);
    for bad in ["../x", "/etc", "a/../../b", "", "  "] {
        let r = Bot::new("b", "B", Toolset::coder())
            .unwrap()
            .with_scope(&[bad]);
        assert!(r.is_err(), "{bad}");
    }
    assert!(Bot::new("b", "B", Toolset::coder())
        .unwrap()
        .with_scope(&["src", "./tests", "Cargo.toml"])
        .is_ok());
}

#[test]
fn store_refuses_newer_corrupt_or_non_loopback_files_and_keeps_them() {
    let d = tmp("store-bad");
    let f = d.join(store::STORE_FILE);
    for (body, want) in [
        (r#"{"schema": 99, "bots": []}"#, "newer"),
        ("not json", "corrupt"),
        (
            r#"{"schema":1,"bots":[{"id":"x","name":"X","model":{"endpoint":"http://8.8.8.8:8080"}}]}"#,
            "bot",
        ),
        (
            r#"{"schema":1,"bots":[{"id":"x","name":"X"},{"id":"x","name":"Y"}]}"#,
            "corrupt",
        ),
    ] {
        std::fs::write(&f, body).unwrap();
        let e = BotStore::open(&d).unwrap_err();
        let ok = matches!(
            (&e, want),
            (StoreError::NewerSchema(99), "newer")
                | (StoreError::Corrupt(_), "corrupt")
                | (StoreError::Bot(_), "bot")
        );
        assert!(ok, "{body}: {e}");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), body, "file kept");
    }
}

// ---- sandbox ----

#[test]
fn sandbox_refuses_dotdot_symlink_escapes_and_outside_paths() {
    let base = tmp("sb");
    let outside = base.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "s").unwrap();
    let sb = Sandbox::open(&base.join("projects"), "demo").unwrap();
    assert!(Sandbox::open(&base, "../x").is_err());
    assert!(matches!(
        sb.resolve("../outside/secret.txt"),
        Err(SandboxError::Escape(_))
    ));
    assert!(matches!(
        sb.resolve("a/../../x"),
        Err(SandboxError::Escape(_))
    ));
    let abs = outside.join("secret.txt");
    assert!(matches!(
        sb.resolve(abs.to_str().unwrap()),
        Err(SandboxError::Outside(_))
    ));
    assert!(sb.read(abs.to_str().unwrap()).is_err());
    sb.write("src/main.rs", "fn main() {}").unwrap();
    assert_eq!(sb.read("src/main.rs").unwrap(), "fn main() {}");
    let inside_abs = sb.root().join("src/main.rs");
    assert_eq!(
        sb.resolve(inside_abs.to_str().unwrap()).unwrap(),
        inside_abs
    );
    assert_eq!(sb.list(".").unwrap(), vec!["src/".to_string()]);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, sb.root().join("link")).unwrap();
        assert!(matches!(
            sb.resolve("link/secret.txt"),
            Err(SandboxError::Escape(_))
        ));
        assert!(sb.write("link/new.txt", "x").is_err());
        assert!(!outside.join("new.txt").exists());
        std::os::unix::fs::symlink(outside.join("secret.txt"), sb.root().join("f")).unwrap();
        assert!(sb.write("f", "overwrite").is_err());
        assert_eq!(
            std::fs::read_to_string(outside.join("secret.txt")).unwrap(),
            "s"
        );
        std::os::unix::fs::symlink(outside.join("gone"), sb.root().join("dangling")).unwrap();
        assert!(sb.write("dangling", "x").is_err());
        assert!(!outside.join("gone").exists());
        assert_eq!(mode(sb.root()), 0o700);
        assert_eq!(mode(&sb.root().join("src/main.rs")), 0o600);
    }
}

// ---- tools ----

#[test]
fn tool_calls_parse_from_prose_and_fences() {
    let r =
        "Sure!\n```json\n{\"tool\": \"write_file\", \"path\": \"a.txt\", \"body\": \"{x}\"}\n```";
    assert_eq!(
        tools::parse_call(r).unwrap(),
        ToolCall::Write {
            path: "a.txt".into(),
            body: "{x}".into()
        }
    );
    assert_eq!(
        tools::parse_call("{\"x\":1} then {\"tool\":\"test\",\"command\":\"cargo test\"}").unwrap(),
        ToolCall::Build {
            commands: vec!["cargo test".into()]
        }
    );
    assert_eq!(
        tools::parse_call("{\"tool\":\"shell\",\"commands\":[\"a\",\"b\"]}").unwrap(),
        ToolCall::Shell {
            commands: vec!["a".into(), "b".into()]
        }
    );
    assert!(tools::parse_call("{\"tool\":\"shell\",\"commands\":[]}").is_err());
    assert!(tools::parse_call("{\"tool\":\"shell\",\"commands\":[\"ok\", 3]}").is_err());
    assert_eq!(
        tools::parse_call("All finished.").unwrap(),
        ToolCall::Done {
            summary: "All finished.".into()
        }
    );
    assert!(tools::parse_call("{\"tool\":\"write_file\",\"path\":\"a\"}").is_err());
    assert!(tools::parse_call("{\"tool\":\"format_disk\"}").is_err());
    assert!(tools::parse_call("  ").is_err());
}

static WHOLE: [String; 0] = [];

fn ctx<'a>(
    sb: &'a Sandbox,
    t: Toolset,
    scope: &'a [String],
    a: &'a dyn Approvals,
    c: &'a Cancel,
    l: &'a BatchLedger,
) -> ToolCtx<'a> {
    ToolCtx {
        bot_id: "b",
        task_id: "t",
        toolset: t,
        scope,
        sandbox: sb,
        approvals: a,
        ledger: l,
        audit_log: None,
        cancel: c,
        recent_writes: &[],
    }
}

#[test]
fn commands_batch_on_one_card_and_deletes_and_outside_edits_go_to_the_plan_tiers() {
    let base = tmp("gate");
    let sb = Sandbox::open(&base.join("p"), "demo").unwrap();
    let rec = Recorder::default();
    let c = no_kill();
    let l = BatchLedger::default();
    let all = vec![".".to_string()];
    let x = ctx(&sb, Toolset::coder(), &all, &rec, &c, &l);
    let r = tools::run(
        &x,
        &ToolCall::Shell {
            commands: vec!["touch made-by-shell".into(), "echo hi".into()],
        },
    );
    assert!(!r.ok, "declined");
    assert_eq!(r.tier, RiskTier::Confirm);
    assert!(
        !sb.root().join("made-by-shell").exists(),
        "nothing ran without a click"
    );
    tools::run(
        &x,
        &ToolCall::Build {
            commands: vec!["cargo test".into()],
        },
    );
    // Removal commands never batch: deleting goes through `delete`.
    let r = tools::run(
        &x,
        &ToolCall::Shell {
            commands: vec!["echo ok".into(), "rm -rf src".into()],
        },
    );
    assert!(!r.ok && r.text.starts_with("refused"), "{}", r.text);
    {
        let b = rec.batches.lock().unwrap();
        assert_eq!(b.len(), 2, "the removal batch never reached a card");
        assert_eq!(b[0].batch.commands(), ["touch made-by-shell", "echo hi"]);
        assert_eq!(b[0].batch.cwd(), sb.root());
        assert_eq!(b[0].batch.timeout_s(), tools::SHELL_TIMEOUT_S);
        assert_eq!(b[1].batch.timeout_s(), tools::BUILD_TIMEOUT_S);
        let card = b[0].batch.card_text();
        assert!(
            card.contains("1. touch made-by-shell") && card.contains("2. echo hi"),
            "{card}"
        );
        assert_ne!(b[0].batch.nonce(), b[1].batch.nonce());
        assert_eq!((b[0].bot_id.as_str(), b[0].task_id.as_str()), ("b", "t"));
    }
    sb.write("old.txt", "x").unwrap();
    let r = tools::run(
        &x,
        &ToolCall::Delete {
            path: "old.txt".into(),
        },
    );
    assert_eq!(r.tier, RiskTier::Signed);
    assert!(sb.root().join("old.txt").exists());
    let out = base.join("elsewhere.txt");
    let r = tools::run(
        &x,
        &ToolCall::Write {
            path: out.to_str().unwrap().into(),
            body: "hi".into(),
        },
    );
    assert_eq!(r.tier, RiskTier::Confirm);
    assert!(!out.exists());
    let seen = rec.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(
        matches!(&seen[0].plan.items[0].req, PlanRequest::Delete { path } if path == &sb.root().join("old.txt"))
    );
    assert!(matches!(&seen[1].plan.items[0].req, PlanRequest::Write { path, .. } if path == &out));
    assert_eq!(seen[0].plan.items.len(), 1, "deletes are never batched");
}

#[test]
fn edits_outside_the_bots_scope_need_a_click_and_an_empty_scope_asks_every_time() {
    let base = tmp("scope");
    let sb = Sandbox::open(&base.join("p"), "demo").unwrap();
    let rec = Recorder::default();
    let c = no_kill();
    let l = BatchLedger::default();
    let src = vec!["src".to_string()];
    let x = ctx(&sb, Toolset::coder(), &src, &rec, &c, &l);
    assert!(
        tools::run(
            &x,
            &ToolCall::Write {
                path: "src/main.rs".into(),
                body: "fn main(){}".into()
            }
        )
        .ok
    );
    assert!(
        tools::run(
            &x,
            &ToolCall::Mkdir {
                path: "src/bin".into()
            }
        )
        .ok
    );
    let r = tools::run(
        &x,
        &ToolCall::Write {
            path: "Cargo.toml".into(),
            body: "[package]".into(),
        },
    );
    assert!(!r.ok && r.tier == RiskTier::Confirm);
    assert!(!sb.root().join("Cargo.toml").exists());
    // `srcx` is not inside `src`.
    assert!(
        !tools::run(
            &x,
            &ToolCall::Write {
                path: "srcx/a".into(),
                body: "x".into()
            }
        )
        .ok
    );
    let none = ctx(&sb, Toolset::coder(), &WHOLE, &rec, &c, &l);
    let r = tools::run(
        &none,
        &ToolCall::Write {
            path: "src/main.rs".into(),
            body: "changed".into(),
        },
    );
    assert!(!r.ok && r.tier == RiskTier::Confirm);
    assert!(
        !tools::run(
            &none,
            &ToolCall::Mkdir {
                path: "docs".into()
            }
        )
        .ok
    );
    assert_eq!(sb.read("src/main.rs").unwrap(), "fn main(){}");
    let seen = rec.seen.lock().unwrap();
    assert_eq!(seen.len(), 4);
    assert!(
        matches!(&seen[0].plan.items[0].req, PlanRequest::Write { path, .. } if path == &sb.root().join("Cargo.toml"))
    );
    assert!(
        matches!(&seen[3].plan.items[0].req, PlanRequest::Mkdir { path } if path == &sb.root().join("docs"))
    );
}

#[test]
fn the_batch_binding_covers_every_command_in_order_and_a_fresh_nonce() {
    let cwd = Path::new("/p");
    let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let f = |n: u64, v: &[&str]| tools::batch_fingerprint(n, cwd, 120, &list(v));
    let base = f(7, &["cargo build", "cargo test"]);
    assert_eq!(base, f(7, &["cargo build", "cargo test"]));
    assert_ne!(base, f(7, &["cargo build", "cargo test --release"]), "edit");
    assert_ne!(base, f(7, &["cargo test", "cargo build"]), "reorder");
    assert_ne!(base, f(7, &["cargo build", "cargo test", "echo"]), "add");
    assert_ne!(base, f(7, &["cargo build"]), "remove");
    assert_ne!(base, f(8, &["cargo build", "cargo test"]), "nonce");
    assert_ne!(
        f(7, &["a b", "c"]),
        f(7, &["a", "b c"]),
        "no join collisions"
    );
    // JSON framing: quotes, commas, brackets or newlines inside a command
    // cannot fake a field or element boundary.
    assert_ne!(f(7, &["a\",\"b"]), f(7, &["a", "b"]), "quote injection");
    assert_ne!(f(7, &["a\nb"]), f(7, &["a", "b"]), "newline injection");
    assert_ne!(f(7, &["a]", "[b"]), f(7, &["a", "b"]), "bracket injection");
    assert_ne!(f(7, &[""]), f(7, &[]), "empty command is not no command");
    assert_ne!(
        base,
        tools::batch_fingerprint(
            7,
            Path::new("/q"),
            120,
            &list(&["cargo build", "cargo test"])
        )
    );
    assert_ne!(
        base,
        tools::batch_fingerprint(7, cwd, 121, &list(&["cargo build", "cargo test"]))
    );
    let sb = Sandbox::open(&tmp("nonce"), "demo").unwrap();
    let a = CommandBatch::new(&sb, list(&["echo a"]), 5).unwrap();
    let b = CommandBatch::new(&sb, list(&["echo a"]), 5).unwrap();
    assert_ne!(a.nonce(), b.nonce(), "same commands, fresh nonce");
    assert_ne!(a.click_fingerprint(), b.click_fingerprint());
    assert!(CommandBatch::new(&sb, vec![], 5).is_err());
    assert!(CommandBatch::new(&sb, vec!["echo".into(); tools::MAX_BATCH + 1], 5).is_err());
}

#[test]
fn escapes_are_refused_outright_and_tools_follow_the_toolset() {
    let base = tmp("refuse");
    let sb = Sandbox::open(&base.join("p"), "demo").unwrap();
    let rec = Recorder::default();
    let c = no_kill();
    let l = BatchLedger::default();
    let all = vec![".".to_string()];
    let none = ctx(&sb, Toolset::default(), &all, &rec, &c, &l);
    for call in [
        ToolCall::Write {
            path: "a".into(),
            body: "b".into(),
        },
        ToolCall::Shell {
            commands: vec!["ls".into()],
        },
        ToolCall::Build {
            commands: vec!["make".into()],
        },
        ToolCall::WebFetch {
            url: "https://example.com".into(),
        },
    ] {
        let r = tools::run(&none, &call);
        assert!(!r.ok && r.text.contains("no "), "{call:?}: {}", r.text);
    }
    let mut t = Toolset::coder();
    t.web_fetch = true;
    let web = ctx(&sb, t, &all, &rec, &c, &l);
    let r = tools::run(
        &web,
        &ToolCall::WebFetch {
            url: "https://example.com".into(),
        },
    );
    assert!(!r.ok && r.text.contains("not available"));
    for call in [
        ToolCall::Write {
            path: "../x".into(),
            body: "b".into(),
        },
        ToolCall::Delete {
            path: "../x".into(),
        },
        ToolCall::Read {
            path: base.join("p").to_str().unwrap().into(),
        },
    ] {
        assert!(!tools::run(&web, &call).ok, "{call:?}");
    }
    assert!(!tools::run(&web, &ToolCall::Delete { path: ".".into() }).ok);
    assert!(
        rec.seen.lock().unwrap().is_empty(),
        "refusals never reach the card"
    );
    assert!(rec.batches.lock().unwrap().is_empty());
    let nc = ctx(&sb, Toolset::coder(), &all, &NoCardSurface, &c, &l);
    let r = tools::run(
        &nc,
        &ToolCall::Shell {
            commands: vec!["touch z".into()],
        },
    );
    assert!(!r.ok && !sb.root().join("z").exists());
}

// ---- queue ----

#[test]
fn queue_serializes_requests_and_cancels_waiters() {
    let fake = Fake::new(Duration::from_millis(30), |_, _| Ok("ok".into()));
    let q = Arc::new(LlmQueue::new(fake.clone()));
    let c = no_kill();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| assert_eq!(q.ask(None, &[], &c).unwrap(), "ok"));
        }
    });
    assert_eq!(
        fake.max_inflight.load(Ordering::SeqCst),
        1,
        "one request at a time"
    );
    assert_eq!(q.served(), 4);
    // A waiter behind a slow request leaves as soon as it is cancelled.
    let slow = Fake::new(Duration::from_millis(400), |_, _| Ok("slow".into()));
    let q = Arc::new(LlmQueue::new(slow));
    let first = no_kill();
    let waiter = no_kill();
    std::thread::scope(|s| {
        s.spawn(|| q.ask(None, &[], &first));
        std::thread::sleep(Duration::from_millis(50));
        let h = s.spawn(|| {
            let t = Instant::now();
            (q.ask(None, &[], &waiter), t.elapsed())
        });
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(q.waiting(), 1);
        waiter.cancel();
        let (r, took) = h.join().unwrap();
        assert_eq!(r, Err(LlmError::Cancelled));
        assert!(took < Duration::from_millis(300), "{took:?}");
        assert_eq!(q.waiting(), 0);
    });
}

// ---- planning / budget ----

#[test]
fn plans_parse_and_fall_back_deterministically() {
    let p = parse_plan(
        "Here:\n[{\"task\":\"Write main.rs\",\"bot\":\"coder\"},\"Add tests\", 3]",
        10,
    );
    assert_eq!(p.len(), 2);
    assert_eq!(
        p[0],
        PlannedTask {
            title: "Write main.rs".into(),
            bot: Some("coder".into())
        }
    );
    let p = parse_plan(
        "Plan:\n1. Scaffold\n2) Write code\n- Run tests\nnot a task",
        10,
    );
    let titles: Vec<&str> = p.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["Scaffold", "Write code", "Run tests"]);
    assert_eq!(parse_plan("1. a\n2. b\n3. c", 2).len(), 2);
    assert!(parse_plan("I can't help with that.", 10).is_empty());
    let f = fallback_plan("make a CLI; add tests then package it", 10);
    let titles: Vec<&str> = f.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["make a CLI", "add tests", "package it"]);
    assert_eq!(fallback_plan("2fa helper", 10)[0].title, "2fa helper");
    assert_eq!(fallback_plan("one thing", 10).len(), 1);
}

#[test]
fn assignment_prefers_named_then_builders_then_round_robin() {
    let writer = Bot::new(
        "writer",
        "W",
        Toolset {
            files: true,
            ..Toolset::default()
        },
    )
    .unwrap();
    let builder = coder("builder");
    let mut off = coder("off");
    off.enabled = false;
    let bots = vec![writer, builder, off];
    let t = |s: &str, b: Option<&str>| PlannedTask {
        title: s.into(),
        bot: b.map(String::from),
    };
    let who = assign(
        &[
            t("docs", Some("writer")),
            t("run the tests", None),
            t("x", Some("off")),
            t("y", None),
        ],
        &bots,
    )
    .unwrap();
    assert_eq!(who, ["writer", "builder", "writer", "builder"]);
    assert_eq!(assign(&[t("a", None)], &[]), Err(SwarmError::NoBots));
}

#[test]
fn worker_budget_comes_from_cores_and_free_ram() {
    assert_eq!(derive_max_workers(8, Some(16 * 1024), 512, 16), 7);
    assert_eq!(derive_max_workers(8, Some(3 * 1024), 512, 16), 2);
    assert_eq!(derive_max_workers(1, Some(64), 512, 16), 1);
    assert_eq!(derive_max_workers(64, None, 512, 16), 16);
    assert_eq!(
        parse_meminfo("MemTotal: 1 kB\nMemAvailable:    4194304 kB\n"),
        Some(4096)
    );
    let mut c = SwarmConfig::under(Path::new("/x"));
    c.max_workers = Some(99);
    assert_eq!(c.max_workers(), HARD_MAX_WORKERS);
    c.max_workers = Some(0);
    assert_eq!(c.max_workers(), 1);
    c.max_workers = None;
    assert!((1..=HARD_MAX_WORKERS).contains(&c.max_workers()));
}

// ---- coordinator ----

fn is_planner(m: &[Message]) -> bool {
    m[0].content.starts_with("You are Lillith, coordinating")
}

fn task_title(m: &[Message]) -> String {
    m[1].content
        .rsplit("Your task: ")
        .next()
        .unwrap_or("")
        .to_string()
}

struct Env {
    data: PathBuf,
    cfg: SwarmConfig,
}

fn env(name: &str, bots: &[Bot]) -> Env {
    let data = tmp(name);
    let mut s = BotStore::open(&data.join("swarm")).unwrap();
    for b in bots {
        s.upsert(b.clone()).unwrap();
    }
    s.save().unwrap();
    let mut cfg = SwarmConfig::under(&data);
    cfg.backoff_base = Duration::from_millis(5);
    cfg.max_workers = Some(3);
    Env { data, cfg }
}

fn coordinator(
    e: &Env,
    fake: Arc<Fake>,
    a: Arc<dyn Approvals>,
) -> (Coordinator, std::sync::mpsc::Receiver<SwarmEvent>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let store = BotStore::open(&e.data.join("swarm")).unwrap();
    let c = Coordinator::new(store, Arc::new(LlmQueue::new(fake)), a, e.cfg.clone())
        .with_events(tx)
        .with_cancel(no_kill());
    (c, rx)
}

#[test]
fn a_goal_is_planned_run_in_parallel_saved_and_audited() {
    let e = env("goal", &[coder("alpha"), coder("beta")]);
    let fake = Fake::new(Duration::from_millis(5), |_, m| {
        if is_planner(m) {
            return Ok(r#"[{"task":"write a.txt","bot":"alpha"},{"task":"write b.txt","bot":"beta"},{"task":"write c.txt"}]"#.into());
        }
        let title = task_title(m);
        let file = title.trim_start_matches("write ");
        Ok(if m.len() == 2 {
            format!(r#"{{"tool":"write_file","path":"{file}","body":"made by swarm"}}"#)
        } else if m.len() == 4 {
            format!(r#"{{"tool":"remember","note":"wrote {file}"}}"#)
        } else {
            format!(r#"{{"tool":"done","summary":"{file} written"}}"#)
        })
    });
    let (c, rx) = coordinator(&e, fake.clone(), Arc::new(NoCardSurface));
    let rep = c.run_goal("demo", "make three files").unwrap();
    assert_eq!(rep.source, PlanSource::Model);
    assert_eq!(rep.count(TaskState::Done), 3, "{rep:?}");
    assert_eq!(rep.workers, 3);
    assert_eq!(fake.max_inflight.load(Ordering::SeqCst), 1);
    let root = e.cfg.projects_dir.join("demo");
    for f in ["a.txt", "b.txt", "c.txt"] {
        assert_eq!(
            std::fs::read_to_string(root.join(f)).unwrap(),
            "made by swarm"
        );
    }
    // Reload from disk: tasks and memory survived.
    let s = BotStore::open(&e.data.join("swarm")).unwrap();
    let alpha = s.get("alpha").unwrap();
    assert!(alpha.tasks.iter().all(|t| t.state == TaskState::Done));
    assert!(alpha.memory.iter().any(|m| m == "wrote a.txt"));
    assert_eq!(s.bots().iter().map(|b| b.tasks.len()).sum::<usize>(), 3);
    let log = std::fs::read_to_string(&e.cfg.audit_log).unwrap();
    for op in [
        "\tSWARM\tgoal\t",
        "\tSWARM\tplan\t",
        "\tSWARM\ttask\t",
        "\tSWARM\tend\t",
    ] {
        assert!(log.contains(op), "{op} in {log}");
    }
    assert!(
        !log.contains("made by swarm"),
        "no file contents in the audit log"
    );
    let ev: Vec<SwarmEvent> = rx.try_iter().collect();
    assert!(matches!(ev.first(), Some(SwarmEvent::Planned { tasks, .. }) if tasks.len() == 3));
    assert!(matches!(
        ev.last(),
        Some(SwarmEvent::GoalDone { done: 3, .. })
    ));
    assert!(ev.iter().any(|e| matches!(
        e,
        SwarmEvent::Tool {
            tool: "write_file",
            ok: true,
            ..
        }
    )));
}

#[test]
fn a_model_that_cannot_plan_gets_the_deterministic_split() {
    let e = env("fallback", &[coder("solo")]);
    let fake = Fake::new(Duration::ZERO, |_, m| {
        if is_planner(m) {
            Err(LlmError::Unavailable("down".into()))
        } else {
            Ok("done.".into())
        }
    });
    let (c, _rx) = coordinator(&e, fake, Arc::new(NoCardSurface));
    let rep = c.run_goal("p1", "draft readme; write license").unwrap();
    assert_eq!(rep.source, PlanSource::Fallback);
    let titles: Vec<&str> = rep.tasks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["draft readme", "write license"]);
    assert_eq!(rep.count(TaskState::Done), 2);
    assert!(c.run_goal("p1", "  ").is_err());
    assert!(c.run_goal("../escape", "x").is_err());
}

#[test]
fn failures_retry_with_backoff_then_give_up() {
    let e = env("retry", &[coder("r")]);
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = n.clone();
    let fake = Fake::new(Duration::ZERO, move |_, m| {
        if is_planner(m) {
            return Ok("[\"flaky\", \"broken\"]".into());
        }
        if task_title(m) == "broken" {
            return Err(LlmError::Failed("500".into()));
        }
        if n2.fetch_add(1, Ordering::SeqCst) < 2 {
            Err(LlmError::Unavailable("starting".into()))
        } else {
            Ok("fine".into())
        }
    });
    let (c, rx) = coordinator(&e, fake, Arc::new(NoCardSurface));
    let rep = c.run_goal("p", "g").unwrap();
    let flaky = rep.tasks.iter().find(|t| t.title == "flaky").unwrap();
    let broken = rep.tasks.iter().find(|t| t.title == "broken").unwrap();
    assert_eq!((flaky.state, flaky.attempts), (TaskState::Done, 3));
    assert_eq!((broken.state, broken.attempts), (TaskState::Failed, 3));
    assert!(broken.result.contains("500"));
    let retries: Vec<Duration> = rx
        .try_iter()
        .filter_map(|e| match e {
            SwarmEvent::Retry { delay, .. } => Some(delay),
            _ => None,
        })
        .collect();
    assert_eq!(retries.len(), 4);
    assert!(
        retries.contains(&Duration::from_millis(10)),
        "backoff doubles: {retries:?}"
    );
}

#[test]
fn an_approved_out_of_scope_edit_reports_back_to_the_bot() {
    let e = env("approve", &[Bot::new("b", "B", Toolset::coder()).unwrap()]);
    let fake = Fake::new(Duration::ZERO, |_, m| {
        if is_planner(m) {
            return Ok("[\"run tests\"]".into());
        }
        Ok(if m.len() == 2 {
            r#"{"tool":"write_file","path":"README.md","body":"x"}"#.into()
        } else {
            let last = &m[m.len() - 1].content;
            format!(
                r#"{{"tool":"done","summary":"saw: {}"}}"#,
                last.replace('"', "'")
            )
        })
    });
    let rec = Arc::new(Recorder::default());
    *rec.answer.lock().unwrap() = Some(ApprovalOutcome::Ran("wrote README.md (3 passed)".into()));
    let (c, _rx) = coordinator(&e, fake, rec.clone());
    let rep = c.run_goal("p", "g").unwrap();
    assert_eq!(rep.tasks[0].state, TaskState::Done);
    assert!(
        rep.tasks[0].result.contains("3 passed"),
        "{}",
        rep.tasks[0].result
    );
    assert_eq!(rec.seen.lock().unwrap().len(), 1);
    assert!(
        !e.cfg.projects_dir.join("p/README.md").exists(),
        "only the card ran it"
    );
}

#[test]
fn a_stop_cancels_every_bot_and_the_queue_but_the_safeword_does_not() {
    let e = env("stop", &[coder("s1"), coder("s2"), coder("s3")]);
    let fake = Fake::new(Duration::from_millis(40), |_, m| {
        if is_planner(m) {
            return Ok("[\"a\",\"b\",\"c\",\"d\",\"e\",\"f\"]".into());
        }
        // Never finishes on its own: keeps listing.
        Ok(r#"{"tool":"list_dir","path":"."}"#.into())
    });
    let kill = Arc::new(AtomicBool::new(false));
    let k = kill.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut cfg = e.cfg.clone();
    cfg.max_steps = 1000;
    let c = Coordinator::new(
        BotStore::open(&e.data.join("swarm")).unwrap(),
        Arc::new(LlmQueue::new(fake.clone())),
        Arc::new(NoCardSurface),
        cfg,
    )
    .with_events(tx)
    .with_cancel(Cancel::with_kill_switch_probe(Arc::new(move || {
        k.load(Ordering::SeqCst)
    })));
    let started = Instant::now();
    let rep = std::thread::scope(|s| {
        let h = s.spawn(|| c.run_goal("p", "g").unwrap());
        std::thread::sleep(Duration::from_millis(300));
        // "red": hushes her voice only.
        lillith_core::access::kill_switch::hush();
        std::thread::sleep(Duration::from_millis(200));
        assert!(!h.is_finished(), "the safeword stopped the bots");
        let before = fake.calls.load(Ordering::SeqCst);
        kill.store(true, Ordering::SeqCst);
        let t = Instant::now();
        let rep = h.join().unwrap();
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        assert!(fake.calls.load(Ordering::SeqCst) <= before + 3);
        rep
    });
    assert!(started.elapsed() > Duration::from_millis(450));
    assert_eq!(rep.count(TaskState::Cancelled), 6, "{rep:?}");
    let s = BotStore::open(&e.data.join("swarm")).unwrap();
    assert!(s
        .bots()
        .iter()
        .flat_map(|b| &b.tasks)
        .all(|t| t.state == TaskState::Cancelled));
    assert!(rx
        .try_iter()
        .any(|e| matches!(e, SwarmEvent::GoalDone { cancelled: 6, .. })));
    // A stopped swarm takes no new goal.
    assert_eq!(c.run_goal("p", "again"), Err(SwarmError::Stopped));
}

#[test]
fn a_bot_stop_ends_its_queue_entry_without_touching_others() {
    let parent = no_kill();
    let a = parent.child();
    let b = parent.child();
    a.cancel();
    assert!(a.is_cancelled() && !b.is_cancelled() && !parent.is_cancelled());
    parent.cancel();
    assert!(b.is_cancelled());
    // The real token ignores the safeword.
    let real = Cancel::new();
    lillith_core::access::kill_switch::hush();
    assert!(!real.is_cancelled());
}

#[test]
fn an_unwritable_audit_log_stops_the_swarm() {
    let mut e = env("audit", &[coder("a")]);
    std::fs::create_dir_all(e.data.join("is-a-dir")).unwrap();
    e.cfg.audit_log = e.data.join("is-a-dir");
    let fake = Fake::new(Duration::ZERO, |_, _| Ok("done".into()));
    let (c, _rx) = coordinator(&e, fake.clone(), Arc::new(NoCardSurface));
    assert!(matches!(c.run_goal("p", "g"), Err(SwarmError::Audit(_))));
    assert_eq!(
        fake.calls.load(Ordering::SeqCst),
        0,
        "no work without an audit line"
    );
    assert!(c.stop_handle().is_cancelled());
}

// ---- lifespans ----

#[test]
fn lifespan_defaults_and_is_capped_at_the_hard_upper_bound() {
    let mut cfg = SwarmConfig::under(Path::new("/x"));
    assert_eq!(cfg.time_limit(), DEFAULT_TIME_LIMIT);
    cfg.time_limit = Duration::from_secs(10 * 60 * 60);
    assert_eq!(cfg.time_limit(), MAX_TIME_LIMIT);
    cfg.time_limit = Duration::ZERO;
    assert_eq!(cfg.time_limit(), DEFAULT_TIME_LIMIT);
    cfg.time_limit = Duration::from_millis(300);
    assert_eq!(cfg.time_limit(), Duration::from_millis(300));
}

#[test]
fn a_child_sees_its_parents_timeout_but_not_the_reverse() {
    let p = no_kill();
    let c = p.child();
    c.time_out();
    assert!(c.is_cancelled() && c.timed_out());
    assert!(!p.is_cancelled() && !p.timed_out());
    let p2 = no_kill();
    let c2 = p2.child();
    p2.time_out();
    assert!(c2.is_cancelled() && c2.timed_out());
    let p3 = no_kill();
    let c3 = p3.child();
    p3.cancel();
    assert!(c3.is_cancelled() && !c3.timed_out());
}

/// An approval surface that never answers (a forgotten card) until stopped.
struct NeverAnswers;
impl Approvals for NeverAnswers {
    fn submit(&self, _r: ApprovalRequest, c: &Cancel) -> ApprovalOutcome {
        while !c.is_cancelled() {
            std::thread::sleep(Duration::from_millis(5));
        }
        ApprovalOutcome::Cancelled
    }
    fn submit_batch(&self, _r: BatchRequest, c: &Cancel) -> BatchAnswer {
        while !c.is_cancelled() {
            std::thread::sleep(Duration::from_millis(5));
        }
        BatchAnswer::Cancelled
    }
}

#[test]
fn a_bot_past_its_lifespan_stops_through_the_stop_path_and_says_timed_out() {
    let mut e = env("lifespan", &[coder("t1")]);
    e.cfg.time_limit = Duration::from_millis(400);
    e.cfg.max_steps = 100_000;
    let fake = Fake::new(Duration::from_millis(10), |_, m| {
        if is_planner(m) {
            return Ok("[\"loop\"]".into());
        }
        Ok(r#"{"tool":"list_dir","path":"."}"#.into())
    });
    let (c, _rx) = coordinator(&e, fake, Arc::new(NoCardSurface));
    let t = Instant::now();
    let rep = c.run_goal("p", "loop forever").unwrap();
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    assert_eq!(rep.count(TaskState::Cancelled), 1, "{rep:?}");
    assert_eq!(rep.tasks[0].result, "timed out", "{rep:?}");
}

#[test]
fn time_waiting_on_an_approval_counts_toward_the_lifespan_and_the_card_is_dropped() {
    let w1 = Bot::new("w1", "Bot w1", Toolset::coder()).unwrap();
    let mut e = env("lifespan-approval", &[w1]);
    e.cfg.time_limit = Duration::from_millis(500);
    let fake = Fake::new(Duration::ZERO, |_, m| {
        if is_planner(m) {
            return Ok("[\"edit\"]".into());
        }
        if m.len() == 2 {
            return Ok(r#"{"tool":"write_file","path":"a.txt","body":"x"}"#.into());
        }
        Ok(r#"{"tool":"done","summary":"ok"}"#.into())
    });
    let (c, _rx) = coordinator(&e, fake, Arc::new(NeverAnswers));
    let t = Instant::now();
    let rep = c.run_goal("p", "edit").unwrap();
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    assert_eq!(rep.tasks[0].state, TaskState::Cancelled, "{rep:?}");
    assert_eq!(rep.tasks[0].result, "timed out", "{rep:?}");
}
