//! System steps end to end against *mocked* helpers: `pacman`, `pkexec`,
//! `notify-send`, `wl-copy`, `wl-paste`, `xclip`, `dbus-send`, `wmctrl` and
//! `xdotool` are fake `sh` scripts on a private `PATH` that only record
//! their argv (and stdin). Nothing is installed or removed, nothing runs as
//! root, no real clipboard, notification or window is touched.
//!
//! Checks: each step is one plan item; nothing runs without a mouse click
//! bound to that plan; with it, exactly the command shown runs; the package
//! card lists the dry run's result and the step refuses to run if that list
//! changed; refusals and clicks are audited.
#![cfg(target_os = "linux")]

use lillith_core::access::plan::{ChangePlan, PlanApproval, PlanRequest};
use lillith_core::access::system::{self, PkgManager, SystemStep, WindowAction};
use lillith_core::soul_contract::{ClickConfirm, ContractError, PendingAction, SoulContract};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn mock(bin: &Path, name: &str, log: &Path, extra: &str) {
    let p = bin.join(name);
    std::fs::write(
        &p,
        format!(
            "#!/bin/sh\nprintf '%s' '{name}' >> '{log}'\nfor a in \"$@\"; do printf ' [%s]' \"$a\" >> '{log}'; done\necho >> '{log}'\n{extra}\n",
            log = log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn approve(sc: &mut SoulContract, plan: &ChangePlan) -> Result<String, ContractError> {
    let id = sc.request(PendingAction::Plan { plan: plan.clone() });
    let click = ClickConfirm::pointer_clicked("test", plan.fingerprint);
    sc.approve_plan(id, PlanApproval::all(plan).clicked(click), None)
        .map(|c| c.output.unwrap_or_default())
}

fn plan(steps: Vec<SystemStep>) -> ChangePlan {
    ChangePlan::build(
        steps.into_iter().map(PlanRequest::System).collect(),
        None,
        None,
    )
    .unwrap()
}

#[test]
fn system_steps_run_only_after_a_matching_click_and_run_exactly_what_was_shown() {
    let root = std::env::temp_dir().join(format!("lillith-system-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let bin = root.join("bin");
    let home = root.join("home");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let log = root.join("calls.log");
    let dry = root.join("dry-run.txt");
    std::fs::write(&dry, "libnl 3.10.0-1\nhtop 3.3.0-1\n").unwrap();
    mock(&bin, "pacman", &log, &format!("cat '{}'", dry.display()));
    mock(&bin, "pkexec", &log, "echo installed-ok");
    mock(&bin, "notify-send", &log, "");
    mock(
        &bin,
        "wl-copy",
        &log,
        &format!("cat > '{}'", root.join("clip.txt").display()),
    );
    mock(&bin, "wl-paste", &log, "printf 'from the clipboard'");
    mock(&bin, "wmctrl", &log, "");
    mock(&bin, "xdotool", &log, "");
    mock(
        &bin,
        "dbus-send",
        &log,
        "case \"$*\" in *loadScript*) echo '   int32 7';; esac",
    );
    // Only this test runs in this binary, so changing the env is safe.
    std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    std::env::set_var("HOME", &home);
    std::env::set_var("WAYLAND_DISPLAY", "wayland-test");
    std::env::set_var("XDG_SESSION_TYPE", "wayland");
    std::env::set_var("XDG_CURRENT_DESKTOP", "KDE");
    let audit = root.join("audit.log");
    let mut sc = SoulContract::new(Some(audit.clone()));
    let calls = || std::fs::read_to_string(&log).unwrap_or_default();

    // Packages: the card lists the dry run (that is the only thing that ran).
    let step = system::plan_packages(PkgManager::Pacman, false, &["htop".into()]).unwrap();
    assert_eq!(
        calls().lines().collect::<Vec<_>>(),
        ["pacman [-Sp] [--needed] [--print-format] [%n %v] [--] [htop]"]
    );
    std::fs::remove_file(&log).unwrap();
    let p = plan(vec![step]);
    let it = &p.items[0];
    assert_eq!(it.detail, ["libnl 3.10.0-1", "htop 3.3.0-1"]);
    assert!(it
        .fields
        .iter()
        .any(|(k, v)| k == "command" && v == "pkexec pacman -S --needed --noconfirm -- htop"));
    assert!(it
        .fields
        .iter()
        .any(|(k, v)| k == "approval" && v == "click Yes on this card"));

    // No click: refused, nothing ran.
    let id = sc.request(PendingAction::Plan { plan: p.clone() });
    let e = sc
        .approve_plan(id, PlanApproval::all(&p), None)
        .unwrap_err();
    assert!(matches!(e, ContractError::NeedsClick(..)), "{e:?}");
    // A click on another card: refused, nothing ran.
    let id = sc.request(PendingAction::Plan { plan: p.clone() });
    let wrong = ClickConfirm::pointer_clicked("test", p.fingerprint ^ 1);
    let e = sc
        .approve_plan(id, PlanApproval::all(&p).clicked(wrong), None)
        .unwrap_err();
    assert!(matches!(e, ContractError::ClickMismatch(..)), "{e:?}");
    assert_eq!(calls(), "", "nothing may run without the matching click");

    // The click: dry run again (unchanged), then exactly the shown command.
    let out = approve(&mut sc, &p).unwrap();
    assert!(out.contains("installed-ok"), "{out}");
    assert_eq!(
        calls().lines().collect::<Vec<_>>(),
        [
            "pacman [-Sp] [--needed] [--print-format] [%n %v] [--] [htop]",
            "pkexec [pacman] [-S] [--needed] [--noconfirm] [--] [htop]",
        ]
    );
    std::fs::remove_file(&log).unwrap();

    // The list changed after the card: the install refuses, pkexec never runs.
    std::fs::write(&dry, "libnl 3.10.0-1\nhtop 3.4.0-1\nnew-dep 1-1\n").unwrap();
    let out = approve(&mut sc, &p).unwrap();
    assert!(out.contains("package list changed"), "{out}");
    assert!(!calls().contains("pkexec"), "{}", calls());
    std::fs::remove_file(&log).unwrap();

    // Removal: `pacman -Rsp` is what the card shows.
    std::fs::write(&dry, "htop 3.3.0-1\n").unwrap();
    let step = system::plan_packages(PkgManager::Pacman, true, &["htop".into()]).unwrap();
    let p = plan(vec![step]);
    assert_eq!(p.items[0].detail, ["htop 3.3.0-1"]);
    assert!(p.items[0].line.contains("REMOVE packages htop"));
    approve(&mut sc, &p).unwrap();
    assert!(calls().contains("pacman [-Rsp] [--print-format] [%n %v] [--] [htop]"));
    assert!(calls().contains("pkexec [pacman] [-Rs] [--noconfirm] [--] [htop]"));
    std::fs::remove_file(&log).unwrap();

    // Notification, clipboard write (text on stdin, not argv), KWin window.
    let p = plan(vec![
        SystemStep::Notify {
            title: "Build done".into(),
            body: "all green".into(),
        },
        SystemStep::ClipboardWrite {
            text: "secret-ish text".into(),
        },
        SystemStep::Window {
            action: WindowAction::Minimize,
            target: "Firefox".into(),
        },
    ]);
    approve(&mut sc, &p).unwrap();
    let c = calls();
    assert!(
        c.contains("notify-send [--app-name=Lillith] [--] [Build done] [all green]"),
        "{c}"
    );
    assert!(c.contains("wl-copy [--type] [text/plain]\n"), "{c}");
    assert!(
        !c.contains("secret-ish"),
        "clipboard text never in argv: {c}"
    );
    for _ in 0..100 {
        if root.join("clip.txt").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        std::fs::read_to_string(root.join("clip.txt")).unwrap(),
        "secret-ish text"
    );
    assert!(c.contains("[org.kde.kwin.Scripting.loadScript]"), "{c}");
    assert!(
        c.contains("[/Scripting/Script7] [org.kde.kwin.Script.run]"),
        "{c}"
    );
    assert!(c.contains("[org.kde.kwin.Scripting.unloadScript]"), "{c}");
    std::fs::remove_file(&log).unwrap();

    // Clipboard read is free (no plan) and uses wl-paste.
    assert_eq!(system::clipboard_read().unwrap(), "from the clipboard");

    // X11 fallback: wmctrl / xdotool argv.
    std::env::remove_var("WAYLAND_DISPLAY");
    std::env::set_var("XDG_SESSION_TYPE", "x11");
    std::env::set_var("DISPLAY", ":99");
    let p = plan(vec![
        SystemStep::Window {
            action: WindowAction::Focus,
            target: "Kate".into(),
        },
        SystemStep::Window {
            action: WindowAction::Minimize,
            target: "Kate".into(),
        },
    ]);
    approve(&mut sc, &p).unwrap();
    let c = calls();
    assert!(c.contains("wmctrl [-a] [Kate]"), "{c}");
    assert!(
        c.contains("xdotool [search] [--limit] [1] [--name] [--] [Kate] [windowminimize]"),
        "{c}"
    );

    let a = std::fs::read_to_string(&audit).unwrap();
    assert!(a.contains("REFUSED-NEEDS-CLICK"), "{a}");
    assert!(a.contains("REFUSED-CLICK-MISMATCH"), "{a}");
    assert!(a.contains("CLICKED"), "{a}");
    let _ = std::fs::remove_dir_all(&root);
}
