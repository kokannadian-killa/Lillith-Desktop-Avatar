//! QA M3 guard 1 against a *fake* `wl-paste` on a private `PATH` (no real
//! clipboard is touched): a clipboard a password manager marked secret
//! (`x-kde-passwordManagerHint` = `secret`) is never read for free; it
//! becomes a clicked step whose card doesn't show the text, and after the
//! click the text reaches only the caller (wrapped private), never
//! plans.log / audit.log / commands.log.
#![cfg(target_os = "linux")]

use lillith_core::access::plan::{ChangePlan, PlanApproval, PlanRequest};
use lillith_core::access::system::{self, ClipboardLook, SystemStep};
use lillith_core::soul_contract::{ClickConfirm, PendingAction, SoulContract};
use std::os::unix::fs::PermissionsExt;

const SECRET: &str = "SYNTH-SECRET-42-qa";

#[test]
fn a_password_manager_clipboard_needs_a_click_and_is_never_logged() {
    let root = std::env::temp_dir().join(format!("lillith-clipsecret-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let bin = root.join("bin");
    let data = root.join("data");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    let calls = root.join("calls.log");
    let public = root.join("public");
    std::fs::write(
        bin.join("wl-paste"),
        format!(
            "#!/bin/sh\necho \"$*\" >> '{calls}'\ncase \"$*\" in\n  --list-types) if [ -e '{public}' ]; then printf 'text/plain\\n'; else printf 'text/plain\\nx-kde-passwordManagerHint\\n'; fi;;\n  *x-kde-passwordManagerHint*) printf secret;;\n  *) printf '{SECRET}';;\nesac\n",
            calls = calls.display(),
            public = public.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(bin.join("wl-paste"), std::fs::Permissions::from_mode(0o755)).unwrap();
    // Only this test runs in this binary, so changing the env is safe.
    std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    std::env::set_var("WAYLAND_DISPLAY", "wayland-test");
    std::env::remove_var("DISPLAY");

    // The free look sees the hint and does not read the text.
    assert!(system::clipboard_is_secret());
    assert_eq!(system::clipboard_look().unwrap(), ClipboardLook::Secret);
    let c = std::fs::read_to_string(&calls).unwrap();
    assert!(!c.contains("--type text"), "the text was never read: {c}");

    // The clicked step: its card never shows the text.
    let plan = ChangePlan::build(
        vec![PlanRequest::System(SystemStep::ClipboardReadSecret)],
        Some(&data),
        None,
    )
    .unwrap();
    assert!(!plan.listing().contains(SECRET));
    assert!(plan.listing().contains("marked secret"));
    let mut sc = SoulContract::new(Some(data.join("audit.log")));
    let id = sc.request(PendingAction::Plan { plan: plan.clone() });
    // No click: refused.
    assert!(sc.approve_plan(id, PlanApproval::all(&plan), None).is_err());
    let click = ClickConfirm::pointer_clicked("test", plan.fingerprint);
    let out = sc
        .approve_plan(id, PlanApproval::all(&plan).clicked(click), None)
        .unwrap()
        .output
        .unwrap_or_default();
    // The caller (the model, this turn) gets it, wrapped private.
    assert!(out.contains(SECRET), "{out}");
    assert!(out.contains(system::private_open()));
    // No log in the data folder holds it.
    let mut seen = 0;
    for f in std::fs::read_dir(&data).unwrap().flatten() {
        let t = std::fs::read_to_string(f.path()).unwrap_or_default();
        assert!(!t.contains(SECRET), "{} holds it:\n{t}", f.path().display());
        seen += 1;
    }
    assert!(seen >= 2, "plans.log and audit.log were written");

    // No hint: the free look reads it (wrapped private).
    std::fs::write(&public, "").unwrap();
    assert!(!system::clipboard_is_secret());
    match system::clipboard_look().unwrap() {
        ClipboardLook::Text(t) => {
            assert!(t.contains(SECRET) && t.starts_with(system::private_open()))
        }
        other => panic!("{other:?}"),
    }
    let _ = std::fs::remove_dir_all(&root);
}
