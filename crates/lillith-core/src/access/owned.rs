//! Long-lived helper processes Lillith starts and owns (the local
//! llama-server), as opposed to the short command runs of
//! [`super::commands::run_child`].
//!
//! [`spawn_tied`] makes sure such a helper never outlives Lillith (gap S-4):
//!
//! - **Linux**: the child gets `PR_SET_PDEATHSIG(SIGKILL)`, set between fork
//!   and exec. The kernel delivers it when the *thread* that forked the
//!   child exits, so every tied child is forked by one dedicated spawner
//!   thread that lives as long as the process: the child dies when Lillith
//!   exits, crashes or is SIGKILLed. A child whose parent already died
//!   before the prctl took effect refuses to exec.
//! - **Windows**: the child starts suspended, goes into its own
//!   `KILL_ON_JOB_CLOSE` job and is only then resumed
//!   ([`super::winjob::spawn_in_job`]). The job handle is held until the
//!   child ends; when Lillith dies (crash included) Windows closes the
//!   handle and kills the job, with every process in it.
//! - Elsewhere: a plain spawn (documented gap).
//!
//! With `stop_kills`, a watcher thread also kills the helper on the next
//! stop ([`super::kill_switch::stop_all`]: Ctrl-C / Stop all / the kill
//! switch, from any joined process) and the helper is tracked in the stop
//! session as a command tree, so a cross-process stop only reports
//! `Quiescent` once it is gone (gap S-3 for Settings ▸ "Start llama-server").
//! A disarmed session refuses to start one. Nothing here opens a network
//! connection.

use std::process::{Child, Command};
#[cfg(any(target_os = "linux", windows))]
use std::time::Duration;

/// How often a `stop_kills` watcher looks at the stop epoch.
#[cfg(any(target_os = "linux", windows))]
const WATCH_EVERY: Duration = Duration::from_millis(100);

/// Spawns `c` as a helper that dies with this process (see the module docs).
/// `stop_kills`: also kill it on the next stop and track it in the stop
/// session. Refused while the session is disarmed (after a global stop).
pub fn spawn_tied(c: Command, stop_kills: bool) -> std::io::Result<Child> {
    if stop_kills && super::stop_session::disarmed() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            super::stop_session::DISARMED_MSG,
        ));
    }
    let epoch = super::kill_switch::epoch();
    spawn_inner(c, stop_kills, epoch)
}

#[cfg(target_os = "linux")]
fn spawn_inner(mut c: Command, stop_kills: bool, epoch: u64) -> std::io::Result<Child> {
    use std::os::unix::process::CommandExt;
    if stop_kills {
        // Its own group, so a stop (and the stop session) can name it.
        c.process_group(0);
    }
    let parent = std::process::id() as libc::pid_t;
    // SAFETY: the closure only makes raw syscalls (prctl, getppid): no
    // allocation, no locks, as `pre_exec` requires.
    unsafe {
        c.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // The parent died before the prctl: don't run orphaned.
            if libc::getppid() != parent {
                return Err(std::io::Error::other("Lillith exited while starting it"));
            }
            Ok(())
        });
    }
    crate::proc::hide(&mut c);
    let child = spawner().spawn(c)?;
    if stop_kills {
        let pid = child.id();
        let start = super::stop_session::start_time(pid).unwrap_or(0);
        let guard = super::stop_session::track_group(pid, epoch);
        std::thread::Builder::new()
            .name("lillith-tied-watch".into())
            .spawn(move || watch_linux(pid, start, epoch, guard))?;
    }
    Ok(child)
}

#[cfg(target_os = "linux")]
fn watch_linux(pid: u32, start: u64, epoch: u64, guard: super::stop_session::GroupGuard) {
    let mut seen: Vec<(u32, u64)> = Vec::new();
    let mut guard = guard;
    loop {
        if super::stop_session::registered_alive(pid, start) != Some(true) {
            break;
        }
        if super::kill_switch::stopped_since(epoch) {
            tracing::warn!(pid, "stop: killing the tied helper");
            super::stop_session::kill_descendants(pid, &mut seen);
            guard.note_pids(&seen);
            super::stop_session::sigkill(pid, true);
            super::stop_session::sigkill(pid, false);
            // Wait (briefly) for it to be gone before untracking it.
            for _ in 0..50 {
                if super::stop_session::registered_alive(pid, start) != Some(true) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            break;
        }
        std::thread::sleep(WATCH_EVERY);
    }
    drop(guard);
}

#[cfg(windows)]
fn spawn_inner(mut c: Command, stop_kills: bool, epoch: u64) -> std::io::Result<Child> {
    let (child, job) = super::winjob::spawn_in_job(&mut c, 0)?;
    let job = job.ok_or_else(|| std::io::Error::other("no kill-job for the helper"))?;
    std::thread::Builder::new()
        .name("lillith-tied-watch".into())
        .spawn(move || {
            // Holding the job keeps the helper alive with Lillith; when this
            // process dies the handle closes and the job kills it.
            loop {
                if job.active_processes() == Some(0) {
                    break;
                }
                if stop_kills && super::kill_switch::stopped_since(epoch) {
                    tracing::warn!("stop: killing the tied helper's job");
                    job.terminate();
                    break;
                }
                std::thread::sleep(WATCH_EVERY);
            }
            drop(job);
        })?;
    Ok(child)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn spawn_inner(mut c: Command, _stop_kills: bool, _epoch: u64) -> std::io::Result<Child> {
    // Documented gap: no parent-death signal or job object here.
    crate::proc::hide(&mut c);
    c.spawn()
}

/// The one thread that forks every Linux tied child (the parent-death
/// signal follows the forking thread, so it must outlive them all).
#[cfg(target_os = "linux")]
struct Spawner {
    tx: std::sync::Mutex<std::sync::mpsc::Sender<SpawnJob>>,
}

#[cfg(target_os = "linux")]
type SpawnJob = (Command, std::sync::mpsc::Sender<std::io::Result<Child>>);

#[cfg(target_os = "linux")]
impl Spawner {
    fn spawn(&self, c: Command) -> std::io::Result<Child> {
        let (rtx, rrx) = std::sync::mpsc::channel();
        self.tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send((c, rtx))
            .map_err(|_| std::io::Error::other("the helper spawner thread is gone"))?;
        rrx.recv()
            .map_err(|_| std::io::Error::other("the helper spawner thread is gone"))?
    }
}

#[cfg(target_os = "linux")]
fn spawner() -> &'static Spawner {
    static S: std::sync::OnceLock<Spawner> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<SpawnJob>();
        std::thread::Builder::new()
            .name("lillith-tied-spawner".into())
            .spawn(move || {
                // Lives until the process exits (the sender is in a static).
                for (mut c, reply) in rx {
                    let _ = reply.send(c.spawn());
                }
            })
            .expect("spawn the helper spawner thread");
        Spawner {
            tx: std::sync::Mutex::new(tx),
        }
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn alive(pid: u32) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|s| s.rsplit_once(')').map(|(_, r)| r.trim_start().to_string()))
            .is_some_and(|r| !r.starts_with('Z') && !r.starts_with('X'))
    }

    fn wait_gone(pid: u32, secs: u64) -> bool {
        let t0 = std::time::Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            if !alive(pid) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        !alive(pid)
    }

    const ROLE: &str = "LILLITH_TIED_TEST_ROLE";

    /// Not a real test on its own: when re-run with `ROLE` set it plays a
    /// Lillith that starts a tied helper and then hangs until killed.
    #[test]
    fn tied_role_helper() {
        let Some(out) = std::env::var_os(ROLE) else {
            return;
        };
        let mut c = crate::proc::command("sleep");
        c.arg("120");
        let mut child = spawn_tied(c, false).expect("spawn tied");
        std::fs::write(&out, child.id().to_string()).unwrap();
        std::thread::sleep(Duration::from_secs(120));
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn a_tied_helper_dies_when_lillith_is_sigkilled() {
        let dir = std::env::temp_dir().join(format!("lillith-tied-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pidf = dir.join("helper.pid");
        let exe = std::env::current_exe().unwrap();
        let mut role = crate::proc::command(exe);
        role.args([
            "access::owned::tests::tied_role_helper",
            "--exact",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env(ROLE, &pidf)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
        let mut role = role.spawn().unwrap();
        let t0 = std::time::Instant::now();
        while !pidf.exists() && t0.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(100));
        let helper: u32 = std::fs::read_to_string(&pidf)
            .expect("role wrote the helper pid")
            .trim()
            .parse()
            .unwrap();
        assert!(alive(helper), "the helper runs while its Lillith lives");
        // Simulated crash: SIGKILL the "Lillith" process.
        role.kill().unwrap();
        let _ = role.wait();
        let gone = wait_gone(helper, 5);
        if !gone {
            super::super::stop_session::sigkill(helper, false);
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            gone,
            "the tied helper {helper} outlived a SIGKILLed Lillith"
        );
    }

    #[test]
    fn a_stop_kills_a_stop_tied_helper() {
        let _gate = super::super::kill_switch::TEST_GATE
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let mut c = crate::proc::command("sleep");
        c.arg("120");
        let mut child = spawn_tied(c, true).expect("spawn tied");
        let pid = child.id();
        std::thread::sleep(Duration::from_millis(150));
        assert!(alive(pid));
        super::super::kill_switch::stop_process();
        let t0 = std::time::Instant::now();
        let mut gone = false;
        while t0.elapsed() < Duration::from_secs(5) {
            if let Ok(Some(_)) = child.try_wait() {
                gone = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = child.kill();
        let _ = child.wait();
        assert!(gone, "a stop must kill a stop-tied helper");
    }

    #[test]
    fn a_tied_helper_without_stop_kills_survives_a_stop() {
        let _gate = super::super::kill_switch::TEST_GATE
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let mut c = crate::proc::command("sleep");
        c.arg("120");
        let mut child = spawn_tied(c, false).expect("spawn tied");
        super::super::kill_switch::stop_process();
        std::thread::sleep(Duration::from_millis(400));
        let still = matches!(child.try_wait(), Ok(None));
        let _ = child.kill();
        let _ = child.wait();
        assert!(still, "stop_kills = false is left to its owner");
    }
}
