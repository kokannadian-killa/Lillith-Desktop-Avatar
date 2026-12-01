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

/// FIXED (re-run N-1): a multibyte clipboard text never panics a log
/// write; `redact_recent` is also panic-safe (a redaction bug falls back to
/// plain redaction or withholds the line, never takes logging down).
#[test]
fn fixed_multibyte_clipboard_never_panics_a_log_write() {
    // A plain read of Ko's clipboard (not secret), plus other multibyte
    // shapes around the old byte slice.
    for t in [
        "I\u{2764} NY",
        "A\u{2014}note",
        "H\u{1F600} there",
        "\u{e9}:\\x",
        "C:\u{2764}",
    ] {
        let _ = system::wrap_private(t);
    }
    let r = std::panic::catch_unwind(|| system::redact_recent("an unrelated log line"));
    assert_eq!(r.ok().as_deref(), Some("an unrelated log line"));
    let r = system::redact_recent("she typed I\u{2764} NY and A\u{2014}note");
    assert!(
        !r.contains("I\u{2764} NY") && !r.contains("A\u{2014}note"),
        "{r}"
    );
    assert!(r.contains("[clip#"), "{r}");
    // The same through the Soul Contract's audit writer.
    let d = std::env::temp_dir().join(format!("qa-sysact4-panic-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let audit = d.join("audit.log");
    let a2 = audit.clone();
    let r = std::panic::catch_unwind(move || {
        let mut sc = SoulContract::new(Some(a2));
        let id = sc.request(PendingAction::RunShell {
            command: "echo qa".into(),
        });
        let _ = sc.confirm(id); // typed yes: refused (NeedsClick), audited
    });
    assert!(r.is_ok(), "the audit write did not panic");
    let log = std::fs::read_to_string(&audit).unwrap_or_default();
    assert!(log.contains("echo qa"), "{log}");
    let _ = std::fs::remove_dir_all(&d);
}
