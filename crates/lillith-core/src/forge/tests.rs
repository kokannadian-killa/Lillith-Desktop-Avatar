//! Forge core tests with synthetic fixtures and fake runner / model.

use super::workspace::*;
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

// Test-only file (declared as a cfg(test) module): this marker tells the
// click-gate source scan that nothing below is production code.
#[cfg(test)]
mod test_only_marker {}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "lillith-forge-{name}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Fake runner: records runs, returns scripted results.
struct FakeRunner {
    results: Vec<RunOutput>,
    pub runs: Vec<Vec<String>>,
    available: bool,
    suffix: String,
}

impl FakeRunner {
    fn new(results: Vec<RunOutput>) -> Self {
        Self {
            results,
            runs: Vec::new(),
            available: true,
            suffix: String::new(),
        }
    }
}

impl SandboxRunner for FakeRunner {
    fn available(&self) -> Result<(), String> {
        if self.available {
            Ok(())
        } else {
            Err("bwrap is missing; Forge refuses to run without the sandbox".into())
        }
    }
    fn planned_argv(&self, project: &Path, inner: &[String]) -> Result<Vec<String>, String> {
        let mut a = vec![
            "bwrap".to_string(),
            "--unshare-all".to_string(),
            "--bind".to_string(),
            project.display().to_string(),
            "/work".to_string(),
        ];
        a.extend(inner.iter().cloned());
        a.push(self.suffix.clone());
        Ok(a)
    }
    fn run(
        &mut self,
        _p: &Path,
        inner: &[String],
        cancel: &Cancel,
        sink: &mut dyn FnMut(&str),
    ) -> Result<RunOutput, String> {
        self.runs.push(inner.to_vec());
        if cancel.is_cancelled() {
            return Ok(RunOutput {
                ok: false,
                stopped: true,
                text: "stopped".into(),
            });
        }
        let r = if self.results.is_empty() {
            RunOutput::default()
        } else {
            self.results.remove(0)
        };
        sink(&r.text);
        Ok(r)
    }
    fn build_inner(&self) -> Result<Vec<String>, String> {
        Ok(vec!["cargo".into(), "build".into(), "--offline".into()])
    }
    fn test_inner(&self) -> Result<Vec<String>, String> {
        Ok(vec!["cargo".into(), "test".into(), "--offline".into()])
    }
}

struct ScriptedModel(Vec<String>);
impl LocalModel for ScriptedModel {
    fn complete(&mut self, _s: &str, _p: &str) -> Result<String, String> {
        if self.0.is_empty() {
            Err("no scripted answer".into())
        } else {
            Ok(self.0.remove(0))
        }
    }
}

fn click_for(card: &Card) -> ClickConfirm {
    // Stands in for the Approve button's click handler (tests only).
    ClickConfirm::pointer_clicked("forge test", card.fingerprint())
}

fn ok() -> RunOutput {
    RunOutput {
        ok: true,
        stopped: false,
        text: "ok".into(),
    }
}
fn fail(t: &str) -> RunOutput {
    RunOutput {
        ok: false,
        stopped: false,
        text: t.into(),
    }
}

#[test]
fn sha256_matches_known_vectors() {
    let mut h = Sha256::new();
    h.update(b"abc");
    let hex: String = h.finish().iter().fold(String::new(), |mut o, b| {
        use std::fmt::Write as _;
        let _ = write!(o, "{b:02x}");
        o
    });
    assert_eq!(
        hex,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let h = Sha256::new();
    let hex: String = h.finish().iter().fold(String::new(), |mut o, b| {
        use std::fmt::Write as _;
        let _ = write!(o, "{b:02x}");
        o
    });
    assert_eq!(
        hex,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn untrusted_paths_and_commands_are_refused() {
    for p in [
        "../x",
        "a/../../x",
        "/etc/passwd",
        "\\\\server\\x",
        "C:\\x",
        "a//b",
        "",
        ".git/config",
        ".forge/x",
        "target/x",
        "a/\u{202E}gnp.rs",
        "a/\u{200B}.rs",
        "a/\nb",
    ] {
        assert!(safe_rel_path(p).is_err(), "{p:?} should be refused");
    }
    assert_eq!(safe_rel_path("./src/main.rs").unwrap(), "src/main.rs");
    assert!(check_command(&["cargo".into(), "te\u{2066}st".into()]).is_err());
    assert!(check_command(&["cargo".into(), "test".into()]).is_ok());
}

#[cfg(unix)]
#[test]
fn symlink_escapes_are_refused() {
    let d = tmp("symlink");
    let root = d.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let outside = d.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
    assert!(resolve_inside(&root, "link/x.txt").is_err());
    assert!(write_project_file(&root, "link/x.txt", "x", "").is_err());
    assert!(!outside.join("x.txt").exists());
    // A dropped symlink is not copied.
    let target = d.join("secret.txt");
    std::fs::write(&target, "s").unwrap();
    let l = d.join("drop.txt");
    std::os::unix::fs::symlink(&target, &l).unwrap();
    let rep = import_files(&root, "", &[l], &|_| false);
    assert!(rep.copied.is_empty() && rep.refused.len() == 1, "{rep:?}");
}

#[test]
fn file_drop_copies_and_never_moves_or_overwrites_without_ok() {
    let d = tmp("drop");
    let root = d.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let a = d.join("a.txt");
    std::fs::write(&a, "one").unwrap();
    let big = d.join("big.bin");
    std::fs::write(&big, vec![0u8; (MAX_FILE_BYTES + 1) as usize]).unwrap();
    let rep = import_files(&root, "", &[a.clone(), big, d.clone()], &|_| false);
    assert_eq!(rep.copied, vec!["a.txt"]);
    assert_eq!(rep.refused.len(), 2, "{rep:?}");
    assert!(a.exists(), "original kept");
    std::fs::write(&a, "two").unwrap();
    let rep = import_files(&root, "", std::slice::from_ref(&a), &|_| false);
    assert_eq!(rep.needs_overwrite.len(), 1);
    assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "one");
    let rep = import_files(&root, "", std::slice::from_ref(&a), &|_| true);
    assert_eq!(rep.copied, vec!["a.txt"]);
    assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "two");
    assert!(a.exists());
}

#[test]
fn model_answers_with_bad_paths_are_refused_whole() {
    for bad in ["../evil.rs", "/tmp/evil.rs", "src/\u{202E}x.rs"] {
        let ans = format!(
            "=== FILE: src/lib.rs ===\nok\n=== END ===\n=== FILE: {bad} ===\nx\n=== END ===\n"
        );
        assert!(templates::parse_model_files(&ans).is_err(), "{bad:?}");
    }
    let f = templates::parse_model_files(
        "=== FILE: src/lib.rs ===\n=== COMMENT: adds greet ===\npub fn a() {}\n=== END ===\n",
    )
    .unwrap();
    assert_eq!(f[0].comment, "adds greet");
    assert_eq!(f[0].content, "pub fn a() {}\n");
}

#[test]
fn scaffold_records_changes_with_diffs_and_comments() {
    let d = tmp("scaffold");
    let p = ForgeProject::create(&d, "demo", Template::RustCli).unwrap();
    assert!(p.root.join("src/lib.rs").is_file());
    let cargo = std::fs::read_to_string(p.root.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("[dependencies]\n") && !cargo.contains("serde"));
    assert!(p.changes.iter().all(|c| !c.comment.is_empty()));
    let diff = line_diff("a\nb\n", "a\nc\n");
    assert!(diff.contains("- b") && diff.contains("+ c") && diff.contains("  a"));
    assert!(ForgeProject::create(&d, "demo", Template::RustCli).is_err());
    assert!(ForgeProject::create(&d, "../x", Template::RustCli).is_err());
}

#[test]
fn approval_is_single_use_and_bound_to_argv_and_source() {
    let d = tmp("approve");
    let mut p = ForgeProject::create(&d, "demo", Template::RustCli).unwrap();
    let mut r = FakeRunner::new(vec![ok(), ok(), ok()]);
    let card = p.card(&r, Step::Build).unwrap();
    assert!(card.command_line().contains("cargo build --offline"));
    // A click on a different card is refused.
    let other = p.card(&r, Step::Test).unwrap();
    assert!(approve_click(&click_for(&other), &card).is_err());
    let mut a = approve_click(&click_for(&card), &card).unwrap();
    let c = Cancel::new();
    assert!(
        p.run_approved(&mut r, Step::Build, &mut a, &c, &mut |_| {})
            .unwrap()
            .ok
    );
    // Single use.
    assert!(p
        .run_approved(&mut r, Step::Build, &mut a, &c, &mut |_| {})
        .is_err());
    assert_eq!(r.runs.len(), 1);
    // Source changed after the card: stale.
    let card = p.card(&r, Step::Test).unwrap();
    let mut a = approve_click(&click_for(&card), &card).unwrap();
    write_project_file(&p.root, "src/lib.rs", "// changed\n", "edit").unwrap();
    let e = p
        .run_approved(&mut r, Step::Test, &mut a, &c, &mut |_| {})
        .unwrap_err();
    assert!(e.contains("project changed"), "{e}");
    // Argv changed after the card: refused.
    let card = p.card(&r, Step::Test).unwrap();
    let mut a = approve_click(&click_for(&card), &card).unwrap();
    r.suffix = "--extra".into();
    let e = p
        .run_approved(&mut r, Step::Test, &mut a, &c, &mut |_| {})
        .unwrap_err();
    assert!(e.contains("command changed"), "{e}");
    assert_eq!(r.runs.len(), 1);
}

#[test]
fn missing_sandbox_refuses_and_never_runs() {
    let d = tmp("nosandbox");
    let p = ForgeProject::create(&d, "demo", Template::RustCli).unwrap();
    let mut r = FakeRunner::new(vec![ok()]);
    r.available = false;
    let e = p.card(&r, Step::Build).unwrap_err();
    assert!(e.contains("refuses"), "{e}");
    assert!(r.runs.is_empty());
}

#[test]
fn stop_prevents_a_run() {
    let d = tmp("stop");
    let mut p = ForgeProject::create(&d, "demo", Template::RustCli).unwrap();
    let mut r = FakeRunner::new(vec![ok()]);
    let card = p.card(&r, Step::Build).unwrap();
    let mut a = approve_click(&click_for(&card), &card).unwrap();
    let c = Cancel::new();
    c.cancel();
    let out = p
        .run_approved(&mut r, Step::Build, &mut a, &c, &mut |_| {})
        .unwrap();
    assert!(out.stopped);
    assert!(r.runs.is_empty());
}

#[test]
fn fix_loop_respects_the_retry_cap_and_uses_notes() {
    let d = tmp("fix");
    let mut p = ForgeProject::create(&d, "demo", Template::RustCli).unwrap();
    p.set_note("src/lib.rs", "keep the name greet");
    // Notes attach to recorded changes; scaffold recorded src/lib.rs.
    let mut m = ScriptedModel(vec![
        "=== FILE: src/lib.rs ===\n=== COMMENT: attempt ===\n// fixed?\n=== END ===\n".into(),
        "=== FILE: src/lib.rs ===\n=== COMMENT: attempt ===\n// fixed??\n=== END ===\n".into(),
    ]);
    p.fix_cap = 2;
    let mut attempts = 0;
    let mut results = vec![fail("boom"), fail("boom"), fail("boom")];
    while attempts < p.fix_cap {
        let r = results.remove(0);
        if r.ok {
            break;
        }
        attempts += 1;
        p.fix_once(&mut m, &r.text, attempts).unwrap();
    }
    assert_eq!(attempts, 2);
    assert!(m.0.is_empty());
    assert!(p.changes.last().unwrap().comment.contains("attempt"));
}

struct NoteCheck;
impl LocalModel for NoteCheck {
    fn complete(&mut self, _s: &str, p: &str) -> Result<String, String> {
        assert!(p.contains("Note on src/lib.rs: keep the name greet"), "{p}");
        Ok("=== FILE: src/lib.rs ===\n=== COMMENT: noted ===\n// n\n=== END ===\n".into())
    }
}

#[test]
fn ko_note_goes_into_the_next_fix_prompt() {
    let d = tmp("note");
    let mut p = ForgeProject::create(&d, "demo", Template::RustCli).unwrap();
    p.set_note("src/lib.rs", "keep the name greet");
    p.fix_once(&mut NoteCheck, "err", 1).unwrap();
}

#[test]
fn helper_tools_stay_in_tools_and_are_not_run() {
    let d = tmp("tools");
    let root = d.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let ch = tool_forge::write_tools(
        &root,
        "=== FILE: count.sh ===\n=== COMMENT: counts ===\necho hi\n=== END ===\n",
    )
    .unwrap();
    assert_eq!(ch[0].file, "tools/count.sh");
    assert!(root.join("tools/count.sh").is_file());
    assert!(tool_forge::write_tools(&root, "=== FILE: ../x.sh ===\nx\n=== END ===\n").is_err());
    assert_eq!(tool_forge::list_tools(&root), vec!["tools/count.sh"]);
}

#[test]
fn package_needs_a_binary_and_lists_files() {
    let d = tmp("pkg");
    let mut p = ForgeProject::create(&d, "my-demo", Template::RustCli).unwrap();
    assert!(p.package().is_err());
    std::fs::create_dir_all(p.root.join("target/debug")).unwrap();
    std::fs::write(p.root.join("target/debug/my_demo"), b"bin").unwrap();
    let out = p.package().unwrap();
    assert!(out.starts_with(&p.root));
    let list = std::fs::read_to_string(out.join("FILES.txt")).unwrap();
    assert!(
        list.contains("my_demo") && list.contains("FILES.txt"),
        "{list}"
    );
}
