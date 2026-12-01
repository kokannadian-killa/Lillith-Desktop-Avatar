//! QA re-run of feat/system-actions-followup @ 6d3a1a73: `path_shaped`
//! slices `&p[1..3]` by bytes. A recent clipboard text whose first
//! character is an ASCII letter and whose second is a 3- or 4-byte UTF-8
//! character (`I❤ NY`, `A—note`, `H😀 there`) makes that slice panic
//! on every later log write in the process (redact_recent runs over all 16
//! recent clips for every line). Own binary: the clip stays in the
//! process-wide recent list.
#![cfg(target_os = "linux")]

use lillith_core::access::system;
use lillith_core::soul_contract::{PendingAction, SoulContract};

#[test]
fn documents_current_multibyte_clipboard_makes_every_log_write_panic() {
    // A plain read of Ko's clipboard (not secret).
    let _ = system::wrap_private("I\u{2764} NY");
    let r = std::panic::catch_unwind(|| system::redact_recent("an unrelated log line"));
    assert!(r.is_err(), "redact_recent panics");
    // The same through the Soul Contract's audit writer: a plain request
    // for an unrelated action panics while logging.
    let d = std::env::temp_dir().join(format!("qa-sysact4-panic-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let audit = d.join("audit.log");
    let r = std::panic::catch_unwind(move || {
        let mut sc = SoulContract::new(Some(audit));
        let id = sc.request(PendingAction::RunShell {
            command: "echo qa".into(),
        });
        let _ = sc.confirm(id); // typed yes: refused (NeedsClick), audited
    });
    assert!(r.is_err(), "the audit write panics");
    let _ = std::fs::remove_dir_all(&d);
}
