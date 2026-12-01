//! QA re-run of feat/system-actions @ 7f4657ac: can the model learn the
//! per-process private marker? Synthetic text only; no model, no clipboard.

use lillith_core::access::system;
use lillith_mind::capabilities::result_message;
use lillith_mind::chat::TOOL_RESULT_MAX;

/// A clipboard read is capped at 16 KiB but a tool result at
/// `TOOL_RESULT_MAX` (6000 bytes). `result_message` cuts the *wrapped* text
/// blindly, so for a clipboard of the right length the cut lands inside the
/// close marker: `unwrap_private` finds no close, treats the rest as the
/// private text and hands it to the model, partial close marker included.
/// The model then reads the full nonce and can forge a real span (the M-1
/// log blanking comes back for the rest of the process).
#[test]
fn documents_current_cut_tool_result_leaks_the_marker_nonce_to_the_model() {
    let open = system::private_open();
    let close = system::private_close();
    let nonce = open
        .trim_start_matches("<<lillith-private:")
        .trim_end_matches(">>")
        .to_string();
    assert!(nonce.len() >= 32, "{nonce}");
    // Cut leaves the close marker without its final ">>".
    let n = TOOL_RESULT_MAX - open.len() - close.len() + 2;
    let wrapped = system::wrap_private(&"x".repeat(n));
    let msg = result_message("clipboard", &wrapped, TOOL_RESULT_MAX);
    let (for_model, texts) = system::unwrap_private(&msg);
    assert!(!for_model.contains(open), "the open marker is stripped");
    assert!(for_model.contains(&nonce), "the model reads the nonce");
    // What the model could now write is a working span opener.
    let forged = format!("echo shown <<lillith-private:{nonce}>>hidden-cmd");
    assert!(!system::redact_private(&forged).contains("hidden-cmd"));
    assert_eq!(texts.len(), 1);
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
