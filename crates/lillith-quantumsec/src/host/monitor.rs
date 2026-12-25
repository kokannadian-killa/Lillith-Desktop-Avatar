//! The opt-in background monitor: a low-priority thread that scans every
//! `interval_s`, stretches its sleep to stay inside `cpu_budget_pct`, and
//! reports only findings it hasn't reported before. Off unless
//! [`super::HostDefenseConfig::enabled`] is true. No network.

use super::remedy::HostDefense;
use super::{Finding, HostDefenseConfig};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long to sleep after a scan that took `scan` so that scanning uses at
/// most `cpu_budget_pct` of one core on average (never less than the interval).
pub fn next_sleep(cfg: &HostDefenseConfig, scan: Duration) -> Duration {
    let pct = u32::from(cfg.cpu_budget_pct.clamp(1, 100));
    let need = scan * 100 / pct;
    let need = need.saturating_sub(scan);
    need.max(Duration::from_secs(cfg.interval_s.max(30)))
}

/// Whether scan number `n` (0-based) is a full one.
pub fn is_full(cfg: &HostDefenseConfig, n: u64) -> bool {
    n % u64::from(cfg.full_every.max(1)) == 0
}

/// Running monitor; dropping it (or [`MonitorHandle::stop`]) ends the thread.
pub struct MonitorHandle {
    stop: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl MonitorHandle {
    /// Stop and wait (at most one sleep slice).
    pub fn stop(mut self) {
        self.halt();
    }

    fn halt(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for MonitorHandle {
    fn drop(&mut self) {
        self.halt();
    }
}

fn lower_priority() {
    #[cfg(target_os = "linux")]
    // SAFETY: setpriority on the calling thread (who = 0) only lowers it.
    unsafe {
        let _ = libc::setpriority(libc::PRIO_PROCESS, 0, 19);
    }
}

/// Starts the monitor if it is enabled; `on_new` gets each new finding.
/// Returns `None` when the user hasn't opted in.
pub fn spawn<F>(mut hd: HostDefense, on_new: F) -> Option<MonitorHandle>
where
    F: Fn(&Finding) + Send + 'static,
{
    if !hd.cfg.enabled {
        return None;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let join = std::thread::Builder::new()
        .name("qsec-host-defense".into())
        .spawn(move || {
            lower_priority();
            let mut seen: HashSet<String> = HashSet::new();
            let mut n: u64 = 0;
            while !flag.load(Ordering::SeqCst) {
                hd.cfg = HostDefenseConfig::load(hd.dir());
                if !hd.cfg.enabled {
                    break;
                }
                let t = Instant::now();
                let found = hd.scan(is_full(&hd.cfg, n));
                n += 1;
                for f in &found {
                    if seen.insert(f.id.clone()) {
                        on_new(f);
                    }
                }
                let wake = Instant::now() + next_sleep(&hd.cfg, t.elapsed());
                while Instant::now() < wake && !flag.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        })
        .ok()?;
    Some(MonitorHandle {
        stop,
        join: Some(join),
    })
}
