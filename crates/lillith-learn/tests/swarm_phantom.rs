//! Phantom (S36): the safe what-if simulator. Every test checks that a
//! preview changes nothing: the model and the approval cards panic if they
//! are called, and the folders are compared before and after.

use lillith_learn::swarm::roles::phantom::{self, ActionKind};
use lillith_learn::swarm::{
    ApprovalOutcome, ApprovalRequest, Approvals, BatchAnswer, BatchRequest, Bot, BotStore, Cancel,
    Coordinator, LlmError, LlmQueue, PlannedTask, SwarmConfig, SwarmLlm, Toolset,
};
use lillith_mind::llm::Message;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn tmp(name: &str) -> PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let d = std::env::temp_dir().join(format!(
        "lillith-phantom-{name}-{}-{ns:x}",
        std::process::id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

/// A model that must never be asked.
struct PanicLlm;
impl SwarmLlm for PanicLlm {
    fn complete(
        &self,
        _alias: Option<&str>,
        _m: &[Message],
        _cancel: &dyn Fn() -> bool,
    ) -> Result<String, LlmError> {
        panic!("Phantom asked the model");
    }
}

/// Approval cards that must never be shown.
struct PanicApprovals;
impl Approvals for PanicApprovals {
    fn submit(&self, _req: ApprovalRequest, _cancel: &Cancel) -> ApprovalOutcome {
        panic!("Phantom asked for an approval");
    }
    fn submit_batch(&self, _req: BatchRequest, _cancel: &Cancel) -> BatchAnswer {
        panic!("Phantom asked for a command approval");
    }
}

/// Every path under dir with its size and modified time.
fn snapshot(dir: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let m = std::fs::symlink_metadata(&p).unwrap();
            out.push((p.clone(), m.len(), m.modified().ok()));
            if m.is_dir() {
                stack.push(p);
            }
        }
    }
    out.sort();
    out
}

fn coder(id: &str, scope: &[&str]) -> Bot {
    Bot::new(id, &format!("Bot {id}"), Toolset::coder())
        .unwrap()
        .with_scope(scope)
        .unwrap()
}

struct Env {
    data: PathBuf,
    coord: Coordinator,
}

fn env(name: &str, bots: &[Bot], project_files: &[(&str, &str)]) -> Env {
    let data = tmp(name);
    let mut s = BotStore::open(&data.join("swarm")).unwrap();
    for b in bots {
        s.upsert(b.clone()).unwrap();
    }
    s.save().unwrap();
    let cfg = SwarmConfig::under(&data);
    if !project_files.is_empty() {
        let proj = cfg.projects_dir.join("demo");
        std::fs::create_dir_all(&proj).unwrap();
        for (p, body) in project_files {
            let f = proj.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, body).unwrap();
        }
    }
    let coord = Coordinator::new(
        BotStore::open(&data.join("swarm")).unwrap(),
        Arc::new(LlmQueue::new(Arc::new(PanicLlm))),
        Arc::new(PanicApprovals),
        cfg,
    );
    Env { data, coord }
}

#[test]
fn phantom_is_in_the_default_roster_and_read_only() {
    let b = phantom::bot();
    assert_eq!(b.id, "phantom");
    assert!(b.toolset.files && !b.toolset.shell && !b.toolset.build && !b.toolset.web_fetch);
    assert!(lillith_learn::swarm::roles::default_roster()
        .iter()
        .any(|r| r.id == "phantom"));
    let role = lillith_learn::swarm::roles::Role::of("phantom").unwrap();
    assert!(role.read_only() && role.no_commands());
}

#[test]
fn preview_reports_reads_writes_commands_and_approvals_without_doing_them() {
    let e = env(
        "preview",
        &[coder("alpha", &["src"])],
        &[("src/main.rs", "fn main() {}"), ("notes.txt", "hi")],
    );
    let before = snapshot(&e.data);
    let goal = "read notes.txt; write src/lib.rs; write out/result.md; delete notes.txt; run 'cargo build'; fetch https://example.com/x";
    let r = e.coord.simulate_goal("demo", goal, &[]).unwrap();
    assert!(r.project_exists);
    assert_eq!(r.steps.len(), 6, "{}", r.render());
    assert!(r.steps.iter().all(|s| s.bot_id.as_deref() == Some("alpha")));

    assert!(
        r.would_read().contains(&"notes.txt".to_string()),
        "{}",
        r.render()
    );
    let changed = r.would_change();
    assert!(changed.contains(&"src/lib.rs".to_string()), "{changed:?}");
    assert!(
        changed.contains(&"out/result.md".to_string()),
        "{changed:?}"
    );
    assert!(!r.would_run().is_empty(), "{}", r.render());

    let approvals = r.approvals();
    // out/result.md is outside alpha's scope "src": asks. src/lib.rs is inside: no ask.
    assert!(
        approvals.iter().any(|a| a.contains("out/result.md")),
        "{approvals:?}"
    );
    assert!(
        !approvals.iter().any(|a| a.contains("src/lib.rs")),
        "{approvals:?}"
    );
    assert!(
        approvals.iter().any(|a| a.contains("delete notes.txt")),
        "{approvals:?}"
    );
    assert!(
        approvals.iter().any(|a| a.contains("command card")),
        "{approvals:?}"
    );

    let fails = r.likely_failures();
    assert!(fails.iter().any(|f| f.contains("web_fetch")), "{fails:?}");

    let text = r.render();
    assert!(text.starts_with("Phantom what-if preview: nothing was run"));
    assert_eq!(before, snapshot(&e.data), "the preview changed something");
}

#[test]
fn missing_files_and_escapes_are_likely_failures() {
    let e = env("missing", &[coder("alpha", &["."])], &[("a.txt", "x")]);
    let before = snapshot(&e.data);
    let r = e
        .coord
        .simulate_goal("demo", "read missing.txt; read ../secret.txt", &[])
        .unwrap();
    let fails = r.likely_failures();
    assert!(
        fails
            .iter()
            .any(|f| f.contains("missing.txt does not exist")),
        "{fails:?}"
    );
    assert!(fails.iter().any(|f| f.contains("refused")), "{fails:?}");
    assert_eq!(before, snapshot(&e.data));
}

#[test]
fn a_missing_project_folder_is_not_created() {
    let e = env("noproj", &[coder("alpha", &["."])], &[]);
    let projects = e.data.join("swarm").join("projects");
    let r = e.coord.simulate_goal("demo", "write a.txt", &[]).unwrap();
    assert!(!r.project_exists);
    assert!(r.problems.iter().any(|p| p.contains("does not exist yet")));
    assert!(
        !projects.join("demo").exists(),
        "preview created the project folder"
    );
}

#[test]
fn a_bot_without_the_shell_tool_would_fail_a_command() {
    let reader = Bot::new(
        "reader",
        "Reader",
        Toolset {
            files: true,
            shell: false,
            build: false,
            web_fetch: false,
        },
    )
    .unwrap();
    let e = env("noshell", &[reader], &[("a.txt", "x")]);
    let plan = vec![PlannedTask {
        title: "run 'ls -la'".into(),
        bot: Some("reader".into()),
    }];
    let r = e.coord.simulate_plan("demo", "list", &plan).unwrap();
    assert!(r.approvals().is_empty(), "{:?}", r.approvals());
    assert!(
        r.likely_failures()
            .iter()
            .any(|f| f.contains("no shell tool")),
        "{:?}",
        r.likely_failures()
    );
}

#[test]
fn json_tool_calls_are_read_exactly() {
    let e = env("json", &[coder("alpha", &["."])], &[("a.txt", "x")]);
    let plan = vec![PlannedTask {
        title: r#"{"tool":"write_file","path":"b.txt","body":"hello"}"#.into(),
        bot: None,
    }];
    let r = e.coord.simulate_plan("demo", "goal", &plan).unwrap();
    let a = &r.steps[0].actions[0];
    assert!(a.exact);
    assert_eq!(a.kind, ActionKind::Write);
    assert_eq!(a.path.as_deref(), Some("b.txt"));
    assert!(!e.data.join("swarm/projects/demo/b.txt").exists());
}

#[test]
fn scout_findings_are_quoted_in_the_report() {
    let e = env("findings", &[coder("alpha", &["."])], &[("a.txt", "x")]);
    let r = e
        .coord
        .simulate_goal("demo", "read a.txt", &["src/ has 3 files".into()])
        .unwrap();
    assert!(r.render().contains("> src/ has 3 files"));
}

#[test]
fn empty_goal_is_refused() {
    let e = env("empty", &[coder("alpha", &["."])], &[]);
    assert!(e.coord.simulate_goal("demo", "   ", &[]).is_err());
}
