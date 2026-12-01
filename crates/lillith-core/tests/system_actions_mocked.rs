//! System actions end to end against *mocked* binaries: `pkexec`, `paru`,
//! `systemctl`, `kwriteconfig6` and `pkill` are fake scripts on a private
//! `PATH` that only record their argv, with a fake `HOME`. Nothing real is
//! installed, removed, restarted, changed or killed, and nothing runs as root.
//!
//! Checks: a system action is one ordinary plan command; it never runs
//! without a mouse click bound to the plan the card showed; with that click it
//! runs exactly the command shown; and every refusal and the click are in the
//! audit log. Linux only (the mocks are `sh` scripts).
#![cfg(unix)]

use lillith_core::access::plan::{ChangePlan, PlanApproval, PlanRequest};
use lillith_core::access::system_actions::{ServiceAction, SystemAction};
use lillith_core::soul_contract::{ClickConfirm, ContractError, PendingAction, SoulContract};
use std::os::unix::fs::PermissionsExt;

#[test]
fn system_actions_run_only_after_a_matching_click_and_run_exactly_what_was_shown() {
    let root = std::env::temp_dir().join(format!("lillith-sysact-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let bin = root.join("bin");
    let home = root.join("home");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let log = root.join("calls.log");
    for name in ["pkexec", "paru", "systemctl", "kwriteconfig6", "pkill"] {
        let p = bin.join(name);
        std::fs::write(
            &p,
            format!(
                "#!/bin/sh\nprintf '%s' '{name}' >> '{log}'\nfor a in \"$@\"; do printf ' [%s]' \"$a\" >> '{log}'; done\necho >> '{log}'\n",
                log = log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // Only this test runs in this binary, so changing PATH / HOME is safe.
    std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    std::env::set_var("HOME", &home);

    let actions = [
        SystemAction::InstallPackages { pkgs: vec!["htop".into()], aur: false },
        SystemAction::RemovePackages { pkgs: vec!["htop".into()] },
        SystemAction::Service {
            action: ServiceAction::Restart,
            unit: "pipewire.service".into(),
            system: false,
        },
        SystemAction::KdeSetting {
            file: "kdeglobals".into(),
            group: "General".into(),
            key: "ColorScheme".into(),
            value: "Breeze Dark".into(),
        },
        SystemAction::QuitApp { name: "dolphin".into() },
    ];
    let reqs: Vec<PlanRequest> = actions
        .iter()
        .map(|a| PlanRequest::Command {
            command: a.command().unwrap(),
            cwd: None,
            timeout_s: 30,
            shell: false,
        })
        .collect();
    let plan = ChangePlan::build(reqs, None, None).unwrap();
    for it in &plan.items {
        assert!(it.destructive.is_some(), "every system change is destructive: {it:?}");
    }
    let audit = root.join("audit.log");
    let mut sc = SoulContract::new(Some(audit.clone()));

    // 1. No click (a typed yes, the model, a script): refused, nothing ran.
    let id = sc.request(PendingAction::Plan { plan: plan.clone() });
    let e = sc.approve_plan(id, PlanApproval::all(&plan), None).unwrap_err();
    assert!(matches!(e, ContractError::NeedsClick(..)), "{e:?}");
    assert!(!log.exists(), "nothing may run without a click");

    // 2. A click on a different card: refused, nothing ran.
    let id = sc.request(PendingAction::Plan { plan: plan.clone() });
    let wrong = ClickConfirm::pointer_clicked("test", plan.fingerprint ^ 1);
    let e = sc
        .approve_plan(id, PlanApproval::all(&plan).clicked(wrong), None)
        .unwrap_err();
    assert!(matches!(e, ContractError::ClickMismatch(..)), "{e:?}");
    assert!(!log.exists(), "nothing may run on a mismatched click");

    // 3. The click on this plan's card: exactly the shown commands run.
    let id = sc.request(PendingAction::Plan { plan: plan.clone() });
    let click = ClickConfirm::pointer_clicked("test", plan.fingerprint);
    sc.approve_plan(id, PlanApproval::all(&plan).clicked(click), None)
        .unwrap();
    let calls = std::fs::read_to_string(&log).unwrap();
    assert_eq!(
        calls.lines().collect::<Vec<_>>(),
        [
            "pkexec [pacman] [-S] [--needed] [--noconfirm] [--] [htop]",
            "pkexec [pacman] [-Rs] [--noconfirm] [--] [htop]",
            "systemctl [--user] [restart] [--] [pipewire.service]",
            "kwriteconfig6 [--file] [kdeglobals] [--group] [General] [--key] [ColorScheme] [--] [Breeze Dark]",
            "pkill [-x] [--] [dolphin]",
        ]
    );

    let a = std::fs::read_to_string(&audit).unwrap();
    assert!(a.contains("REFUSED-NEEDS-CLICK"), "{a}");
    assert!(a.contains("REFUSED-CLICK-MISMATCH"), "{a}");
    assert!(a.contains("CLICKED-DESTRUCTIVE"), "{a}");
    assert!(a.contains("pkexec pacman -Rs --noconfirm -- htop"), "{a}");
    let _ = std::fs::remove_dir_all(&root);
}
