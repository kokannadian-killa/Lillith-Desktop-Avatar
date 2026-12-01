//! QA re-run of feat/system-actions-followup @ 6d3a1a73: gaps left after
//! the M-2 / L-5 / L-6 fixes. Synthetic data only.
//!
//! - `holds_*`: a safety property that holds today (a regression guard).
//! - `documents_current_*`: a gap that exists today. The test passes while
//!   the gap is there; flip it to assert the safe behaviour once fixed.
#![cfg(target_os = "linux")]

use lillith_core::access::system;
use lillith_core::soul_contract::{ClickConfirm, PendingAction, SoulContract};

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// L-5 keeps any path-shaped clipboard piece verbatim unless a password
/// manager marked the clipboard. A secret that merely starts with `/`
/// (a generated password, or a copied reset path carrying a token) is
/// then written in clear to commands.log / audit.log when the model
/// echoes it. Needs: not PM-marked, leading `/` / `~/` / `X:\`, no space
/// or `@`.
#[test]
fn documents_current_path_shaped_secret_is_logged_in_clear() {
    let pw = "/Xk9$mQ2!vL7#pR4";
    let tok = "/account/reset?token=QA0f9e8d7c6b5a4";
    let _ = system::wrap_private(pw);
    let _ = system::wrap_private(&format!("user ko\npass {tok}"));
    let d = std::env::temp_dir().join(format!("qa-sysact4-pathpw-{}", std::process::id()));
    let data = d.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let a = PendingAction::RunShell {
        command: format!("echo login {pw} {tok}"),
    };
    let fp = a.click_fingerprint();
    let mut sc = SoulContract::new(Some(data.join("audit.log")));
    let id = sc.request(a);
    sc.confirm_clicked(id, ClickConfirm::pointer_clicked("qa", fp))
        .expect("ran");
    let cmds = std::fs::read_to_string(data.join("commands.log")).unwrap_or_default();
    let audit = std::fs::read_to_string(data.join("audit.log")).unwrap_or_default();
    assert!(cmds.contains(pw) && audit.contains(pw), "{cmds}\n{audit}");
    assert!(cmds.contains(tok), "{cmds}");
    let _ = std::fs::remove_dir_all(&d);
}

/// L-6 looks at argv words, not into shell strings: a secret inside
/// `sh -c '…'` / `bash -c "…"` is shown in the free process listing.
/// Also the documented side effect: after `sshpass`, ssh's `-p PORT` is
/// masked.
#[test]
fn documents_current_masking_misses_shell_strings() {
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
    ] {
        let m = system::mask_cmdline(&s(argv));
        assert!(m.contains(secret), "now masked (flip me): {m}");
    }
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
