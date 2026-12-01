//! QA re-run of feat/system-actions @ 4dcc85da: adversarial tests for gaps
//! left after the fixes. Synthetic data only; nothing is installed, no real
//! clipboard / desktop is touched.
//!
//! - `holds_*`: a safety property that holds today (a regression guard).
//! - `documents_current_*`: a gap that exists today. The test passes while
//!   the gap is there; flip it to assert the safe behaviour once fixed.

// Linux-only probes (unix paths, `sh`).
#![cfg(target_os = "linux")]

use lillith_core::access::deletion::{self, DeleteMode, DeletionManifest, DeletionSignature};
use lillith_core::access::system::{self, SystemStep};
use lillith_core::soul_contract::{
    card_safe, is_card_hidden, ClickConfirm, ContractError, PendingAction, SoulContract,
};
use std::path::PathBuf;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "qa-sysact2-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ------------------------------------------------------------ click binding

/// REGRESSION (M1 fix): `click_fingerprint` for plain actions now hashes the
/// prompt fingerprint *and* `Debug` of the action, but the chat bubble's
/// contract card still mints its click from `ContractPrompt::fingerprint()`
/// (`lillith-panel/src/chat_bubble.rs` `contract_popup`: `let shown =
/// p.fingerprint()`). The core compares against `click_fingerprint()`, so a
/// real mouse click on the chat card's Yes is always `ClickMismatch`:
/// fail-closed, but no chat-proposed shell / write / launch can ever run.
#[test]
fn documents_current_chat_card_click_never_matches_after_m1() {
    let d = tmp("chatcard");
    let path = d.join("o.txt");
    for a in [
        PendingAction::RunShell {
            command: "echo qa".into(),
        },
        PendingAction::WriteFile {
            path: path.clone(),
            body: "x".into(),
        },
        PendingAction::Launch {
            argv: vec!["true".into()],
            app: None,
        },
    ] {
        assert_ne!(
            a.prompt().fingerprint(),
            a.click_fingerprint(),
            "{}",
            a.kind()
        );
    }
    let a = PendingAction::WriteFile {
        path: path.clone(),
        body: "x".into(),
    };
    // Exactly what chat_bubble.rs contract_popup binds the click to.
    let shown = a.prompt().fingerprint();
    let mut sc = SoulContract::new(None);
    let id = sc.request(a);
    assert!(matches!(
        sc.confirm_clicked(id, ClickConfirm::pointer_clicked("qa", shown)),
        Err(ContractError::ClickMismatch(_))
    ));
    assert!(!path.exists(), "the clicked card did not write");
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------ private markers

/// The clipboard "private" marker is plain text that any model output can
/// contain. Every log writer redacts from `PRIVATE_OPEN` to the close marker
/// (or to the end of the line), so a model-proposed shell command carrying
/// the marker shows in full on the card but is replaced by
/// "[clipboard text: N characters, not saved]" in audit.log and
/// commands.log: the executed command is erased from the audit trail.
#[test]
fn documents_current_model_text_can_blank_the_audit_and_command_logs() {
    let d = tmp("marker");
    let data = d.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let cmd = format!("echo QA-SHOWN {}QA-HIDDEN-CMD", system::PRIVATE_OPEN);
    let a = PendingAction::RunShell {
        command: cmd.clone(),
    };
    assert!(a.prompt().detail.unwrap().contains("QA-HIDDEN-CMD"));
    let fp = a.click_fingerprint();
    let mut sc = SoulContract::new(Some(data.join("audit.log")));
    let id = sc.request(a);
    sc.confirm_clicked(id, ClickConfirm::pointer_clicked("qa", fp))
        .expect("the clicked command ran");
    let audit = std::fs::read_to_string(data.join("audit.log")).unwrap_or_default();
    let cmds = std::fs::read_to_string(data.join("commands.log")).unwrap_or_default();
    assert!(
        audit.contains("QA-SHOWN") || cmds.contains("QA-SHOWN"),
        "{audit}\n{cmds}"
    );
    assert!(!audit.contains("QA-HIDDEN-CMD"), "{audit}");
    assert!(!cmds.contains("QA-HIDDEN-CMD"), "{cmds}");
    assert!(
        audit.contains("not saved") || cmds.contains("not saved"),
        "{audit}\n{cmds}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// Same marker in a file name: the deletions.log line is redacted to the
/// end, so `last_trash_batch` (undo_delete) can no longer find the trashed
/// file.
#[test]
fn documents_current_marker_in_a_file_name_breaks_undo() {
    let d = tmp("marker-del");
    let data = d.join("data");
    let trash = d.join("Trash");
    std::fs::create_dir_all(&data).unwrap();
    let f = d.join(format!("qa{}doc.txt", system::PRIVATE_OPEN));
    std::fs::write(&f, "bait").unwrap();
    let man = DeletionManifest::build(std::slice::from_ref(&f), Some(&data)).unwrap();
    let mut sc = SoulContract::new(Some(data.join("audit.log"))).with_trash_dir(trash);
    let fp = man.fingerprint();
    let phrase = man.phrase();
    let id = sc.request(PendingAction::DeletePaths {
        manifest: man.clone(),
    });
    let sig = DeletionSignature::sign(&man, &phrase, DeleteMode::Trash).unwrap();
    sc.sign_deletion(id, sig, ClickConfirm::pointer_clicked("qa", fp))
        .unwrap();
    assert!(!f.exists(), "trashed");
    let log = std::fs::read_to_string(data.join("deletions.log")).unwrap();
    assert!(!log.contains("doc.txt"), "{log}");
    let batch = deletion::last_trash_batch(&data.join("deletions.log"));
    assert!(batch.iter().all(|p| !p.exists()), "{batch:?}");
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------ card text (M7)

/// `is_card_hidden` misses other invisible characters: Unicode tag
/// characters (U+E0000..U+E007F, "ASCII smuggling"), variation selectors,
/// the combining grapheme joiner, Mongolian free variation selectors and the
/// half-width Hangul filler. They reach the card raw, and system steps
/// accept them.
#[test]
fn documents_current_card_safe_misses_tag_and_variation_characters() {
    for c in [
        '\u{E0041}',
        '\u{E0020}',
        '\u{E007F}',
        '\u{FE0F}',
        '\u{034F}',
        '\u{180B}',
        '\u{FFA0}',
    ] {
        assert!(!is_card_hidden(c), "U+{:04X}", c as u32);
    }
    let cmd = "rm -rf ~/qa-notes\u{E0020}\u{E0041}";
    let p = PendingAction::RunShell {
        command: cmd.into(),
    }
    .prompt();
    assert!(p.detail.unwrap().contains('\u{E0041}'));
    assert!(SystemStep::Notify {
        title: "Backup done\u{E0041}".into(),
        body: String::new()
    }
    .validate()
    .is_ok());
    assert_eq!(card_safe("a\u{FE0F}"), "a\u{FE0F}");
}

/// The Settings Bots card (`tabs/bots.rs`, view built from `self.card`)
/// passes `action.summary()` as the card summary, not the escaped
/// `prompt().summary`: a bot-proposed command's bidi / CR reach that line
/// raw (the detail under it is escaped).
#[test]
fn documents_current_raw_summary_is_unescaped_for_the_bots_card() {
    let a = PendingAction::RunShell {
        command: "echo ok\r# \u{202E}txt.exe".into(),
    };
    assert!(a.summary().contains('\u{202E}'), "{:?}", a.summary());
    assert!(!a.prompt().summary.contains('\u{202E}'));
}

// ------------------------------------------------------------ process listing (L2)

/// The argv masking is a name heuristic: common secret forms whose flag
/// name doesn't contain pass/token/key/... are not masked in the free
/// process listing fed to the model or on the kill card.
#[test]
fn documents_current_cmdline_masking_misses_common_secret_forms() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let curl = system::mask_cmdline(&s(&[
        "curl",
        "-u",
        "ko:QA_PW_1",
        "-H",
        "Authorization: Bearer QA_TOK_2",
        "https://example.invalid",
    ]));
    assert!(
        curl.contains("QA_PW_1") && curl.contains("QA_TOK_2"),
        "{curl}"
    );
    let mysql = system::mask_cmdline(&s(&["mysql", "-uroot", "-pQA_PW_3"]));
    assert!(mysql.contains("QA_PW_3"), "{mysql}");
    let sshpass = system::mask_cmdline(&s(&["sshpass", "-p", "QA_PW_4", "ssh", "host"]));
    assert!(sshpass.contains("QA_PW_4"), "{sshpass}");
    // What *is* masked (regression guard for the L2 fix).
    let ok = system::mask_cmdline(&s(&[
        "app",
        "--password=QA_PW_5",
        "--token",
        "QA_TOK_6",
        "https://u:QA_PW_7@example.invalid/",
    ]));
    for x in ["QA_PW_5", "QA_TOK_6", "QA_PW_7"] {
        assert!(!ok.contains(x), "{ok}");
    }
}

// ------------------------------------------------------------ redaction (M3)

/// `redact_private` / `unwrap_private`: an unclosed span runs to the end,
/// a nested close can't leak the text, and only the length survives.
#[test]
fn holds_private_spans_keep_only_the_length() {
    let secret = "hunter2-QA-SYNTH";
    let w = system::wrap_private(&format!("{}{secret}", system::PRIVATE_CLOSE));
    let r = system::redact_private(&format!("before {w} after"));
    assert!(!r.contains("hunter2"), "{r}");
    assert!(r.starts_with("before ") && r.ends_with(" after"), "{r}");
    let open = system::redact_private(&format!("x {}{secret}", system::PRIVATE_OPEN));
    assert!(!open.contains("hunter2"), "{open}");
    let (seen, texts) = system::unwrap_private(&w);
    assert_eq!(seen, secret);
    assert_eq!(texts, vec![secret.to_string()]);
    let k = system::redact_known("I typed hunter2-QA-SYNTH earlier", &texts);
    assert!(!k.contains("hunter2"), "{k}");
}
