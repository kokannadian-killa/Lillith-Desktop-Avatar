//! QA re-run of feat/system-actions-followup @ 6d3a1a73 (M-2): fuzz every
//! cut position of a tool result holding private spans (two clipboard
//! reads, multibyte text, other output around them) and check the model
//! never reads any 6+ character piece of the nonce (at any offset, not
//! only a prefix) or any marker text.

use lillith_core::access::system;
use lillith_mind::capabilities::result_message;

fn nonce() -> String {
    system::private_open()
        .trim_start_matches("<<lillith-private:")
        .trim_end_matches(">>")
        .to_string()
}

fn leaks(for_model: &str, n: &str) -> Option<String> {
    if for_model.contains("lillith-private") {
        return Some("marker text".into());
    }
    for k in 6..=n.len() {
        for i in 0..=n.len() - k {
            if for_model.contains(&n[i..i + k]) {
                return Some(n[i..i + k].to_string());
            }
        }
    }
    None
}

#[test]
fn holds_no_cut_position_leaks_a_nonce_piece() {
    let n = nonce();
    let a = system::wrap_private("pw-é€😀-QA-one");
    let b = system::wrap_private(&"Ω".repeat(40));
    let text = format!("head line\n{a}\nmiddle 😀 out\n{b}\ntail");
    let mut checked = 0;
    for max in 1..text.len() + 8 {
        let msg = result_message("clipboard", &text, max);
        let (for_model, _) = system::unwrap_private(&msg);
        if let Some(p) = leaks(&for_model, &n) {
            panic!("max {max}: {p:?} in {for_model:?}");
        }
        let stored = system::redact_private(&msg);
        assert!(leaks(&stored, &n).is_none(), "stored, max {max}");
        assert!(!stored.contains("QA-one"), "stored, max {max}");
        checked += 1;
    }
    assert!(checked > 100);
}

/// Two results concatenated (one cut, one whole) and fed as one turn.
#[test]
fn holds_concatenated_results_leak_nothing() {
    let n = nonce();
    let a = system::wrap_private(&"x".repeat(3000));
    let b = system::wrap_private("QA-second-clip");
    for max in (2900..3200).step_by(3) {
        let msg = format!(
            "{}\n{}",
            result_message("clipboard", &a, max),
            result_message("clipboard", &b, 6000)
        );
        let (for_model, texts) = system::unwrap_private(&msg);
        assert!(leaks(&for_model, &n).is_none(), "max {max}");
        assert!(texts.iter().any(|t| t == "QA-second-clip"), "max {max}");
    }
}
