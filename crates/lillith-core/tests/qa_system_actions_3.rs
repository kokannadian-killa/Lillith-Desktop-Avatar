//! QA re-run of feat/system-actions @ 7f4657ac: gaps left after the fixes.
//! Synthetic data only.
//!
//! - `holds_*`: a safety property that holds today (a regression guard).
//! - `documents_current_*`: a gap that exists today. The test passes while
//!   the gap is there; flip it to assert the safe behaviour once fixed.

// Linux-only probes (unix paths, `sh`).
#![cfg(target_os = "linux")]

use lillith_core::access::system;
use lillith_core::soul_contract::{ClickConfirm, PendingAction, SoulContract};
use std::path::PathBuf;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "qa-sysact3-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `redact_recent` blanks any 4+ character substring that equals a recent
/// clipboard text (or one of its lines / long words) in audit.log and
/// commands.log, whatever it is. A copied folder path (Ko's own copy, or a
/// clicked `copy_to_clipboard` the model proposed followed by a free read)
/// then hides the target of a later destructive command in the audit
/// trail for the rest of the process (16 entries).
#[test]
fn documents_current_recent_clipboard_blanks_command_targets_in_logs() {
    let target = "/home/qa-user/Projects";
    let _ = system::wrap_private(target);
    let d = tmp("overredact");
    let data = d.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let a = PendingAction::RunShell {
        command: format!("echo rm -rf {target}/old"),
    };
    let fp = a.click_fingerprint();
    let mut sc = SoulContract::new(Some(data.join("audit.log")));
    let id = sc.request(a);
    sc.confirm_clicked(id, ClickConfirm::pointer_clicked("qa", fp))
        .expect("ran");
    let audit = std::fs::read_to_string(data.join("audit.log")).unwrap_or_default();
    let cmds = std::fs::read_to_string(data.join("commands.log")).unwrap_or_default();
    assert!(cmds.contains("echo rm -rf"), "{cmds}");
    assert!(!cmds.contains(target), "{cmds}");
    assert!(!audit.contains(target), "{audit}");
    assert!(cmds.contains("not saved"), "{cmds}");
    let _ = std::fs::remove_dir_all(&d);
}

/// L-3 masking keys on argv[0] and exact flag shapes: a wrapper in front
/// (`env`, `sudo`), `--header=…` joined, and other programs' password flags
/// are still shown in the free process listing / kill card.
#[test]
fn documents_current_cmdline_masking_misses_wrapped_and_joined_forms() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let cases: [(&[&str], &str); 5] = [
        (&["env", "sshpass", "-p", "QA_PW_A", "ssh", "h"], "QA_PW_A"),
        (&["sudo", "mysql", "-uroot", "-pQA_PW_B"], "QA_PW_B"),
        (
            &[
                "curl",
                "--header=Authorization: Bearer QA_TOK_C",
                "https://x.invalid",
            ],
            "QA_TOK_C",
        ),
        (&["redis-cli", "-a", "QA_PW_D"], "QA_PW_D"),
        (&["smbclient", "-U", "ko%QA_PW_E", "//h/s"], "QA_PW_E"),
    ];
    for (argv, secret) in cases {
        let m = system::mask_cmdline(&s(argv));
        assert!(m.contains(secret), "now masked (flip me): {m}");
    }
    // Regression guard for what the fix covers, incl. a full path.
    for (argv, secret) in [
        (&["/usr/bin/mysql", "-pQA_PW_F"][..], "QA_PW_F"),
        (
            &["/usr/bin/sshpass", "-p", "QA_PW_G", "ssh", "h"][..],
            "QA_PW_G",
        ),
        (&["mysqldump", "--password=QA_PW_H"][..], "QA_PW_H"),
        (&["app", "--password", "QA_PW_I"][..], "QA_PW_I"),
        (&["curl", "-H", "Cookie: sid=QA_TOK_J"][..], "QA_TOK_J"),
    ] {
        let m = system::mask_cmdline(&s(argv));
        assert!(!m.contains(secret), "{m}");
    }
}

/// Guard: the real marker is per-process, non-trivial and never equal to
/// the old literal; a lookalike with a wrong nonce is inert.
#[test]
fn holds_private_marker_is_unguessable_and_lookalikes_are_inert() {
    let open = system::private_open();
    let close = system::private_close();
    assert_ne!(open, "<<lillith-private:clipboard>>");
    let nonce = open
        .trim_start_matches("<<lillith-private:")
        .trim_end_matches(">>");
    assert_eq!(nonce.len(), 32, "{open}");
    assert!(nonce.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(close.contains(nonce));
    let fake = format!("<<lillith-private:{}>>", "0".repeat(32));
    assert_eq!(
        system::redact_private(&format!("a {fake}b")),
        format!("a {fake}b")
    );
}
