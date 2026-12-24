//! Source scan for the mouse-click gate on destructive actions.
//!
//! [`lillith_core::soul_contract::ClickConfirm`] is an in-process API
//! contract, not a cryptographic token: anything linked into Lillith could
//! call `ClickConfirm::pointer_clicked`. What keeps a typed "yes" (or the
//! model) from approving a destructive action is that the token is minted
//! only in the UI handlers of a primary pointer click on a non-focusable Yes
//! button. This test pins exactly where that happens in production code, so a
//! new minting site (above all one in the model/tool crate `lillith-mind`)
//! fails the build until it is reviewed and added here.

use std::path::{Path, PathBuf};

const NEEDLE: &str = "ClickConfirm::pointer_clicked(";

/// (workspace-relative file, production minting sites expected there).
const ALLOWED: &[(&str, usize)] = &[
    // Contract card (`Decision::click`, only for `Clicked(Yes)`) and the
    // single-action path of `offer` (inside `CardChoice::Clicked(Answer::Yes)`).
    ("apps/lillith/src/contract_consent.rs", 2),
    // Chat bubble popups: contract card Yes, deletion SIGN, plan APPROVE, each
    // behind `clicked_by(PointerButton::Primary)` in lillith-theme.
    ("crates/lillith-panel/src/chat_bubble.rs", 3),
    // Build worker skill card: only after `SandboxAnswer::Click(Yes)`.
    ("crates/lillith-learn/src/workers/build.rs", 1),
    // Settings Bots tab: `approve` runs only for the card's clicked Yes.
    ("crates/lillith-settings-gui/src/tabs/bots.rs", 1),
    // Settings Build tab: `confirm` runs only for the card's clicked Yes.
    ("crates/lillith-settings-gui/src/tabs/build.rs", 1),
    // Settings QuantumSec tab: lab Yes runs only on a primary pointer click.
    ("crates/lillith-settings-gui/src/tabs/quantumsec.rs", 1),
    ("crates/lillith-settings-gui/src/tabs/forge.rs", 1),
    // Privacy bot (Balam) panel: soul_contract_popup Yes and deletion_contract_popup SIGN.
    ("crates/lillith-settings-gui/src/bots/privacy/ui.rs", 2),
];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if name == "target" || name.starts_with('.') || name.starts_with("target-") {
                continue;
            }
            rust_files(&p, out);
        } else if name.ends_with(".rs") {
            out.push(p);
        }
    }
}

/// The production part of a source file: everything before its top-level
/// `#[cfg(test)] mod` (test modules sit at the bottom in this workspace). Files
/// under a `tests/` directory are all test code.
fn production(rel: &str, src: &str) -> String {
    if rel.contains("/tests/") || rel.starts_with("tests/") {
        return String::new();
    }
    // The top-level test module: `#[cfg(test)]` at column 0 directly
    // followed by a `mod` line. Indented `#[cfg(test)]` items don't end the
    // production part.
    let mut at = 0;
    while let Some(i) = src[at..].find("#[cfg(test)]") {
        let i = at + i;
        let col0 = i == 0 || src.as_bytes()[i - 1] == b'\n';
        let next = src[i + "#[cfg(test)]".len()..].trim_start();
        if col0 && next.starts_with("mod ") {
            return src[..i].to_string();
        }
        at = i + 1;
    }
    src.to_string()
}

#[test]
fn click_tokens_are_minted_only_in_pointer_click_handlers() {
    let root = workspace_root();
    let mut files = Vec::new();
    for top in ["crates", "apps", "tools", "android"] {
        rust_files(&root.join(top), &mut files);
    }
    assert!(
        files.len() > 50,
        "scan found too few files: {}",
        files.len()
    );
    let mut found: Vec<(String, usize)> = Vec::new();
    for f in &files {
        let rel = f
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let src = std::fs::read_to_string(f).unwrap_or_default();
        let n = production(&rel, &src).matches(NEEDLE).count();
        if n > 0 {
            found.push((rel, n));
        }
    }
    for (rel, n) in &found {
        assert!(
            !rel.starts_with("crates/lillith-mind/"),
            "lillith-mind (the model/tool side) must never mint a click: {rel}"
        );
        let want = ALLOWED.iter().find(|(f, _)| f == rel);
        match want {
            None => {
                panic!("ClickConfirm minted outside a reviewed click handler: {rel} ({n} site(s))")
            }
            Some((_, w)) => assert_eq!(n, w, "{rel}: click minting sites changed; review them"),
        }
    }
    for (f, w) in ALLOWED {
        assert!(
            found.iter().any(|(r, n)| r == f && n == w),
            "expected {w} minting site(s) in {f}; the scan is stale"
        );
    }
}

#[test]
fn the_click_token_has_no_public_fields_or_default() {
    let src =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/soul_contract.rs"))
            .unwrap();
    let i = src
        .find("pub struct ClickConfirm")
        .expect("ClickConfirm defined");
    let open = i + src[i..].find('{').unwrap();
    let body = &src[open..open + src[open..].find('}').unwrap()];
    assert!(
        !body.contains("pub "),
        "ClickConfirm fields must stay private"
    );
    let attrs = &src[src[..i].rfind("\n\n").unwrap_or(0)..i];
    assert!(
        !attrs.contains("Default"),
        "ClickConfirm must not be Default"
    );
    assert!(
        !attrs.contains("Deserialize"),
        "ClickConfirm must not be Deserialize"
    );
}
