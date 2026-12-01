//! The Android crash log: a panic at a JNI boundary is caught, logged with a
//! timestamp to the file the app shares, and the call returns its fallback.

use lillith_android::crash;

#[test]
fn panic_is_caught_and_logged() {
    let dir = std::env::temp_dir().join(format!("lillith-crash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("crash.log");
    let _ = std::fs::remove_file(&log);
    crash::install(&log);

    let v = crash::guard(-1, || -> i32 { panic!("picker exploded") });
    assert_eq!(v, -1);
    assert_eq!(crash::guard(0, || 7), 7);

    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text.contains("RUST PANIC"), "{text}");
    assert!(text.contains("picker exploded"), "{text}");
    assert!(text.contains("UTC"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
