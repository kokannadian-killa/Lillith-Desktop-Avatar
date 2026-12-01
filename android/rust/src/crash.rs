//! Crash log for the Android build: a panic hook that appends a timestamped
//! entry (message, location, backtrace) to the same `crash.log` the Java side
//! writes (`CrashLog.java`, `getExternalFilesDir(null)/crash.log`), and
//! [`guard`], which stops a panic at the JNI boundary (unwinding into Java is
//! undefined behaviour and kills the app) and returns a fallback instead.
//!
//! Platform-neutral so the Linux gate tests it.

use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};
use std::time::{SystemTime, UNIX_EPOCH};

static PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
static HOOK: Once = Once::new();

/// Points the panic hook at `path` (installed once; later calls only move it).
pub fn install(path: impl Into<PathBuf>) {
    if let Ok(mut p) = PATH.lock() {
        *p = Some(path.into());
    }
    HOOK.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let msg = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "(non-string panic)".into());
            let at = info
                .location()
                .map(|l| format!("{}:{}", l.file(), l.line()))
                .unwrap_or_default();
            let bt = std::backtrace::Backtrace::force_capture();
            let thread = std::thread::current();
            append(&format!(
                "RUST PANIC in thread \"{}\" at {at}: {msg}\n{bt}",
                thread.name().unwrap_or("?")
            ));
            prev(info);
        }));
    });
}

/// Appends one timestamped entry to the log, if a path is set. Never panics.
pub fn append(entry: &str) {
    let path = PATH.lock().ok().and_then(|p| p.clone());
    if let Some(path) = path {
        let _ = append_to(&path, entry);
    }
}

fn append_to(path: &Path, entry: &str) -> std::io::Result<()> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(
        f,
        "=== {} UTC (unix {secs}) | liblillith_android ===\n{entry}\n",
        utc(secs)
    )
}

/// `YYYY-MM-DD HH:MM:SS` for a unix time (civil-from-days, no deps).
fn utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
}

/// Runs `f`, turning a panic into `fallback` (the hook has already logged it).
pub fn guard<R>(fallback: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_formats_known_times() {
        assert_eq!(utc(0), "1970-01-01 00:00:00");
        assert_eq!(utc(1_795_000_000), "2026-11-18 11:06:40");
        assert_eq!(utc(951_782_400), "2000-02-29 00:00:00");
    }
}
