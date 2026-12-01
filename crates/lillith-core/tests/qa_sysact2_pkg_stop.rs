//! QA re-run (H2) of feat/system-actions @ 4dcc85da: a stop during a
//! package install with a stub `pkexec` that ignores SIGTERM / SIGINT /
//! SIGHUP. Only this test runs in this binary (it changes PATH and pulls a
//! process-local stop). Nothing is installed; no real pkexec / pacman run.
//!
//! Limitation: an elevated process our SIGKILL can't reach (another uid)
//! can't be simulated without root here, so the INCOMPLETE branch itself is
//! only covered by Eng's unit test (`reap_within`) and source review.
#![cfg(target_os = "linux")]

use lillith_core::access::kill_switch;
use lillith_core::access::plan::{ChangePlan, PlanRequest};
use lillith_core::access::system::{self, PkgManager};
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

#[test]
fn holds_stop_during_a_stubborn_install_returns_fast_and_refuses_the_rest() {
    let root = std::env::temp_dir().join(format!("qa-sysact2-pkgstop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let mk = |name: &str, body: &str| {
        let p = bin.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    mk("pacman", "echo 'qa-tool 1.0-1'");
    let marker = root.join("install-finished");
    let pidf = root.join("pkexec.pid");
    mk(
        "pkexec",
        &format!(
            "trap '' TERM INT HUP\necho $$ > '{}'\nsleep 30\necho done > '{}'",
            pidf.display(),
            marker.display()
        ),
    );
    std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));

    let step = system::plan_packages(PkgManager::Pacman, false, &["qa-tool".into()]).unwrap();
    let (_, fields, _) = step.card();
    assert!(
        fields
            .iter()
            .any(|(k, v)| *k == "stopping" && v.contains("can't be stopped")),
        "{fields:?}"
    );
    let later = root.join("made-after-the-stop");
    let plan = ChangePlan::build(
        vec![
            PlanRequest::System(step),
            PlanRequest::Mkdir {
                path: later.clone(),
            },
        ],
        None,
        None,
    )
    .unwrap();
    let all: std::collections::BTreeSet<usize> = plan.items.iter().map(|i| i.n).collect();
    let trash = root.join("Trash");
    let t = std::thread::spawn(move || plan.execute(&all, None, &trash, 4096));
    let t0 = Instant::now();
    while !pidf.exists() && t0.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(pidf.exists(), "stub pkexec started");
    let started = Instant::now();
    kill_switch::stop_process();
    let out = t.join().unwrap();
    let took = started.elapsed();
    let _ = kill_switch::rearm();
    assert!(took < Duration::from_secs(10), "stop took {took:?}");
    assert_eq!(out.len(), 2, "{out:?}");
    match &out[0].1 {
        Err(e) => assert!(e.contains("stopped") || e.contains("INCOMPLETE"), "{e}"),
        ok => panic!("install reported success after a stop: {ok:?}"),
    }
    match &out[1].1 {
        Err(e) => assert!(e.contains("not run: a stop"), "{e}"),
        ok => panic!("item 2 ran after the stop: {ok:?}"),
    }
    assert!(!later.exists());
    let pid: i32 = std::fs::read_to_string(&pidf)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    // SAFETY: kill(pid, 0) only probes.
    let alive = unsafe { libc::kill(pid, 0) } == 0
        && !std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .unwrap_or_default()
            .contains(") Z ");
    assert!(!alive, "the same-uid stub survived the stop");
    assert!(!marker.exists(), "install finished after the stop");
    let _ = std::fs::remove_dir_all(&root);
}
