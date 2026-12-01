//! QA re-run (M6) of feat/system-actions @ 4dcc85da: the KWin script dir.
//! Only this test runs in this binary (it changes XDG_RUNTIME_DIR).
#![cfg(target_os = "linux")]

use lillith_core::access::system;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

fn check(dir: &std::path::Path) {
    let m = std::fs::symlink_metadata(dir).unwrap();
    assert!(m.is_dir() && !m.file_type().is_symlink());
    assert_eq!(m.mode() & 0o777, 0o700, "{}", dir.display());
    // SAFETY: geteuid has no preconditions.
    assert_eq!(m.uid(), unsafe { libc::geteuid() });
}

#[test]
fn holds_kwin_script_dir_is_private_and_never_a_planted_one() {
    let root = std::env::temp_dir().join(format!("qa-sysact2-kwin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    // Even under a permissive umask.
    // SAFETY: umask has no preconditions.
    let old = unsafe { libc::umask(0) };

    // A private runtime dir of ours: used.
    let rt = root.join("rt");
    std::fs::create_dir(&rt).unwrap();
    std::fs::set_permissions(&rt, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    let a = system::private_script_dir().unwrap();
    assert_eq!(a.parent().unwrap(), rt.as_path());
    check(&a);
    let b = system::private_script_dir().unwrap();
    assert_ne!(a, b, "never reused");

    // A world-writable runtime dir: not used (falls back), still private.
    let open = root.join("open");
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &open);
    let c = system::private_script_dir().unwrap();
    assert_ne!(c.parent().unwrap(), open.as_path());
    check(&c);

    // A symlink to a private dir: not followed.
    let link = root.join("link");
    std::os::unix::fs::symlink(&rt, &link).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &link);
    let e = system::private_script_dir().unwrap();
    assert_ne!(e.parent().unwrap(), link.as_path());
    check(&e);

    unsafe { libc::umask(old) };
    for x in [a, b, c, e] {
        let _ = std::fs::remove_dir(&x);
    }
    let _ = std::fs::remove_dir_all(&root);
}
