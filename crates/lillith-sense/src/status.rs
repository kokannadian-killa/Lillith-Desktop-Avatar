//! A small background sampler that keeps the latest one-line system status
//! for the chat prompt ("how's my system"). Read-only: it only reads the
//! same procfs/sysfs files as the monitor, and the line never leaves the
//! machine except as part of the local model's prompt.
//!
//! The chat bubble is its own process, so it samples for itself instead of
//! sharing the overlay's monitor.

use crate::monitor::{Monitor, Sample};
use crate::sysfs::Sys;
use lillith_core::config::MonitorConfig;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Prefix of the line the model sees.
pub const PREFIX: &str = "Current system status (read on this machine only, never sent anywhere):";

/// Appended after the readings so the model quotes them instead of guessing.
pub const SUFFIX: &str =
    "Only quote these readings when asked about the system; anything not listed is unknown, so say that instead of guessing";

/// Keeps [`StatusSampler::latest`] fresh every `poll_s` until dropped.
pub struct StatusSampler {
    latest: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

/// Readers the chat session calls for the addendum.
pub type StatusReader = Arc<dyn Fn() -> Option<String> + Send + Sync>;

impl StatusSampler {
    /// Starts sampling the live machine.
    pub fn start(cfg: MonitorConfig) -> Self {
        Self::start_with(cfg, Sys::default())
    }

    /// [`StatusSampler::start`] against an explicit root (tests).
    pub fn start_with(cfg: MonitorConfig, sys: Sys) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (l, s) = (latest.clone(), stop.clone());
        let period = Duration::from_secs_f32(cfg.poll_s.clamp(0.25, 60.0));
        let handle = std::thread::Builder::new()
            .name("lillith-status".into())
            .spawn(move || {
                let mut monitor = Monitor::new(cfg);
                let start = Instant::now();
                while !s.load(Ordering::Relaxed) {
                    let sample = Sample::read(&sys, monitor.config());
                    // Events are not wanted here (the overlay's monitor owns
                    // them); stepping keeps CPU and network rates current.
                    let _ = monitor.step(start.elapsed().as_secs_f64(), &sample);
                    let line = format!("{PREFIX} {}. {SUFFIX}.", monitor.chat_summary(&sample));
                    if let Ok(mut g) = l.lock() {
                        *g = Some(line);
                    }
                    let until = Instant::now() + period;
                    while Instant::now() < until && !s.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            })
            .ok();
        Self {
            latest,
            stop,
            handle,
        }
    }

    /// The newest status line (`None` until the first sample).
    pub fn latest(&self) -> Option<String> {
        self.latest.lock().ok().and_then(|g| g.clone())
    }

    /// A cloneable reader for [`StatusSampler::latest`] that stays valid
    /// after the sampler is dropped (it then returns the last line).
    pub fn reader(&self) -> StatusReader {
        let latest = self.latest.clone();
        Arc::new(move || latest.lock().ok().and_then(|g| g.clone()))
    }
}

impl Drop for StatusSampler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sysfs::tests::laptop;

    #[test]
    fn sampler_publishes_a_line_from_the_fixture_tree() {
        let f = laptop("status");
        f.write("sys/class/hwmon/hwmon0/name", "coretemp\n")
            .write("sys/class/hwmon/hwmon0/temp1_input", "58000\n");
        let cfg = MonitorConfig {
            poll_s: 0.25,
            ..MonitorConfig::default()
        };
        let s = StatusSampler::start_with(cfg, f.sys());
        let read = s.reader();
        let t0 = Instant::now();
        let line = loop {
            if let Some(l) = read() {
                break l;
            }
            assert!(t0.elapsed() < Duration::from_secs(5), "no sample in 5 s");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(line.starts_with(PREFIX), "{line}");
        assert!(line.contains("battery 14% discharging"), "{line}");
        assert!(line.contains("cpu temp 58°C"), "{line}");
        assert!(line.ends_with(&format!("{SUFFIX}.")), "{line}");
        assert!(!line.contains("temp unknown"), "sensor present: {line}");
        drop(s); // joins the thread promptly
    }
}
