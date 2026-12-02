//! QA re-run of feat/system-actions-followup @ 6d3a1a73: gaps left after
//! the M-2 / L-5 / L-6 fixes. Synthetic data only.
//!
//! - `holds_*`: a safety property that holds today (a regression guard).
//! - `documents_current_*`: a gap that exists today. The test passes while
//!   the gap is there; flip it to assert the safe behaviour once fixed.
//! - `fixed_*`: a flipped `documents_current_*` test (the gap is closed).
#![cfg(target_os = "linux")]

use lillith_core::access::system;
use lillith_core::soul_contract::{ClickConfirm, PendingAction, SoulContract};

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// FIXED (re-run N-2): only a plain filesystem path is kept verbatim; a
/// "path" carrying `? = # $ ! % &` etc. or a random-looking component (a
/// generated password, a reset link with a token) gets the hint. A plain
/// path is still kept (L-5).
#[test]
fn fixed_path_shaped_secret_gets_the_hint() {
    let pw = "/Xk9$mQ2!vL7#pR4";
    let tok = "/account/reset?token=QA0f9e8d7c6b5a4";
    let rnd = "/Xk9mQ2vL7pR4aB8";
    let plain = "/home/qa-user/Pictures/2026-trip";
    let _ = system::wrap_private(pw);
    let _ = system::wrap_private(&format!("user ko\npass {tok}"));
    let _ = system::wrap_private(rnd);
    let _ = system::wrap_private(plain);
    let d = std::env::temp_dir().join(format!("qa-sysact4-pathpw-{}", std::process::id()));
    let data = d.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let a = PendingAction::RunShell {
        command: format!("echo login {pw} {tok} {rnd} {plain}/old"),
    };
    let fp = a.click_fingerprint();
    let mut sc = SoulContract::new(Some(data.join("audit.log")));
    let id = sc.request(a);
    sc.confirm_clicked(id, ClickConfirm::pointer_clicked("qa", fp))
        .expect("ran");
    let cmds = std::fs::read_to_string(data.join("commands.log")).unwrap_or_default();
    let audit = std::fs::read_to_string(data.join("audit.log")).unwrap_or_default();
    for log in [&cmds, &audit] {
        for x in [pw, tok, rnd, "QA0f9e8d7c6b5a4"] {
            assert!(!log.contains(x), "{x} in\n{log}");
        }
        assert!(log.contains(&format!("{plain}/old")), "{log}");
        assert!(log.contains("[clip#"), "{log}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// FIXED (re-run N-3): a secret inside `sh -c '…'` / `bash -c "…"` (also
/// behind `sudo`, nested, or `-lc`) is masked the same way. The documented
/// side effect stays: after `sshpass`, ssh's `-p PORT` is masked.
#[test]
fn fixed_masking_covers_shell_strings() {
    for (argv, secret) in [
        (&["sh", "-c", "mysql -uroot -pQA_PW_SH1"][..], "QA_PW_SH1"),
        (
            &["bash", "-c", "sshpass -p QA_PW_SH2 ssh h"][..],
            "QA_PW_SH2",
        ),
        (
            &["sudo", "sh", "-c", "redis-cli -a QA_PW_SH3 ping"][..],
            "QA_PW_SH3",
        ),
        (
            &[
                "/bin/bash",
                "-lc",
                "curl -H 'Authorization: Bearer QA_TOK_SH4' x",
            ][..],
            "QA_TOK_SH4",
        ),
        (
            &["fish", "-c", "sh -c \"mysql -p'QA_PW_SH5'\""][..],
            "QA_PW_SH5",
        ),
        (
            &["sh", "-c", "env TOKEN=QA_TOK_SH6 ./run"][..],
            "QA_TOK_SH6",
        ),
    ] {
        let m = system::mask_cmdline(&s(argv));
        assert!(!m.contains(secret), "{m}");
    }
    // An ordinary shell string is left readable.
    assert_eq!(
        system::mask_cmdline(&s(&["sh", "-c", "sleep 30; echo done"])),
        "sh -c sleep 30; echo done"
    );
    let m = system::mask_cmdline(&s(&["sshpass", "-p", "QA_PW_X", "ssh", "-p", "2222", "h"]));
    assert!(!m.contains("QA_PW_X") && !m.contains("2222"), "{m}");
}

/// Guard (L-6): wrappers and their own options in front.
#[test]
fn holds_masking_sees_through_wrappers() {
    for (argv, secret) in [
        (
            &["env", "-i", "A=1", "sshpass", "-p", "QA_W1", "ssh", "h"][..],
            "QA_W1",
        ),
        (
            &["/usr/bin/env", "sshpass", "-pQA_W2", "ssh", "h"][..],
            "QA_W2",
        ),
        (&["sudo", "-u", "ko", "mysql", "-pQA_W3"][..], "QA_W3"),
        (&["sudo", "--", "mysql", "-pQA_W4"][..], "QA_W4"),
        (&["doas", "-u", "ko", "redis-cli", "-aQA_W5"][..], "QA_W5"),
        (
            &["sudo", "-E", "env", "-i", "/usr/bin/mariadb", "-p", "QA_W6"][..],
            "QA_W6",
        ),
        (
            &["nice", "-n", "5", "smbclient", "-U", "ko%QA_W7", "//h/s"][..],
            "QA_W7",
        ),
        (&["curl", "--header=Cookie: sid=QA_W8"][..], "QA_W8"),
        (&["mysql", "--password=QA_W9"][..], "QA_W9"),
    ] {
        let m = system::mask_cmdline(&s(argv));
        assert!(!m.contains(secret), "{m}");
    }
}
