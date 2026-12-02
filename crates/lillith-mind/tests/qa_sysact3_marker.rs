//! QA re-run of feat/system-actions @ 7f4657ac: can the model learn the
//! per-process private marker? Synthetic text only; no model, no clipboard.

use lillith_core::access::system;
use lillith_mind::capabilities::result_message;
use lillith_mind::chat::TOOL_RESULT_MAX;

/// FIXED (re-run M-2): a clipboard read is capped well under
/// `TOOL_RESULT_MAX`; `result_message` never cuts inside a private span (a
/// cut span is closed, a cut marker dropped); and `unwrap_private` drops
/// any partial, stray or unmatched marker. No cut length hands the model
/// any piece of the nonce.
#[test]
fn fixed_cut_tool_result_never_leaks_the_marker_nonce() {
    let open = system::private_open();
    let close = system::private_close();
    let nonce = open
        .trim_start_matches("<<lillith-private:")
        .trim_end_matches(">>")
        .to_string();
    assert!(nonce.len() >= 32, "{nonce}");
    // The cap leaves room for markers and the result framing.
    assert!(system::CLIPBOARD_READ_MAX + open.len() + close.len() + 200 < TOOL_RESULT_MAX);
    let leaks = |msg: &str| {
        let (for_model, _) = system::unwrap_private(msg);
        for_model.contains(&nonce[..8]) || for_model.contains("lillith-private:")
    };
    // QA's exact case: the cut lands inside the close marker.
    let n = TOOL_RESULT_MAX - open.len() - close.len() + 2;
    let wrapped = system::wrap_private(&"x".repeat(n));
    let msg = result_message("clipboard", &wrapped, TOOL_RESULT_MAX);
    assert!(!leaks(&msg), "cut inside the close marker");
    let (_, texts) = system::unwrap_private(&msg);
    assert_eq!(texts.len(), 1);
    assert!(
        texts[0].chars().all(|c| c == 'x'),
        "{:?}",
        &texts[0][texts[0].len() - 40..]
    );
    // Every cut position around the markers (with other output before it).
    for pad in 0..(open.len() + close.len() + 8) {
        for body in [10usize, 300] {
            let text = format!(
                "{}\n{}{}",
                "o".repeat(TOOL_RESULT_MAX - body - open.len() - pad),
                system::wrap_private(&"y".repeat(body)),
                "tail"
            );
            let msg = result_message("plan", &text, TOOL_RESULT_MAX);
            assert!(!leaks(&msg), "pad {pad} body {body}");
        }
    }
    // A raw partial / stray marker reaching unwrap directly is dropped too.
    for raw in [
        format!("a {}", &close[..close.len() - 2]),
        format!("a {}b", close),
        format!("a {}", &open[..open.len() - 3]),
        format!("a {open}x{}", &close[..20]),
        format!("a {nonce} b"),
    ] {
        assert!(!leaks(&raw), "{raw}");
        assert!(!system::redact_private(&raw).contains(&nonce[..8]), "{raw}");
    }
    // What the model could write without the nonce is inert.
    let forged = "echo shown <<lillith-private:0123456789abcdef0123456789abcdef>>hidden-cmd";
    assert!(system::redact_private(forged).contains("hidden-cmd"));
}

/// Guard: a normal-sized clipboard result never shows any marker text.
#[test]
fn holds_short_tool_result_shows_no_marker() {
    let wrapped = system::wrap_private("QA-short-clip-text");
    let msg = result_message("clipboard", &wrapped, TOOL_RESULT_MAX);
    let (for_model, _) = system::unwrap_private(&msg);
    assert!(!for_model.contains("lillith-private"), "{for_model}");
    assert!(for_model.contains("QA-short-clip-text"));
}
