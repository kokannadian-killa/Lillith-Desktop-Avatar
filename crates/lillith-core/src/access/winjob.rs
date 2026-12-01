//! Windows Job Objects used to kill a whole process tree at once.
//!
//! A job with [`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`] means closing (or
//! terminating) the job handle kills every process still in it — including
//! grandchildren. The elevated helper owns one job for its command children;
//! non-elevated `cmd` / PowerShell runs get one per invocation.
//!
//! Off Windows this module is empty stubs so call sites compile everywhere.

#![allow(dead_code)]

use std::sync::atomic::{AtomicUsize, Ordering};

/// `CREATE_SUSPENDED`: the child's first thread does not run until resumed.
pub const CREATE_SUSPENDED: u32 = 0x0000_0004;

/// How many command children this process could not put into a kill-job
/// (job creation or assignment failed). Each such child was killed before
/// it ran (it was still suspended), but a stop result must not claim more
/// than it knows, so this count is shown on the stop line (gap S-2).
static ASSIGN_FAILURES: AtomicUsize = AtomicUsize::new(0);

/// Records one failed job creation / assignment (see [`assign_failures`]).
pub fn note_assign_failure() {
    ASSIGN_FAILURES.fetch_add(1, Ordering::SeqCst);
}

/// Command children this process could not put into a kill-job.
pub fn assign_failures() -> usize {
    ASSIGN_FAILURES.load(Ordering::SeqCst)
}

/// Spawns `c` so that no process of its tree ever runs outside a
/// `KILL_ON_JOB_CLOSE` job (gap S-1): the child is created with
/// `CREATE_SUSPENDED` (plus `CREATE_NO_WINDOW` and `extra_flags`), put into
/// a fresh job, and only then resumed. If the job can't be created or the
/// child can't be assigned or resumed, the still-suspended child is killed
/// (it never ran a single instruction of its own), the failure is counted
/// ([`assign_failures`]) and an error is returned: nothing runs untracked.
///
/// Off Windows this only spawns `c` and returns no job.
pub fn spawn_in_job(
    c: &mut std::process::Command,
    extra_flags: u32,
) -> std::io::Result<(std::process::Child, Option<Job>)> {
    #[cfg(windows)]
    {
        crate::proc::hide_with(c, CREATE_SUSPENDED | extra_flags);
        let mut child = c.spawn()?;
        let fail = |child: &mut std::process::Child, what: &str, e: std::io::Error| {
            note_assign_failure();
            let _ = child.kill();
            let _ = child.wait();
            tracing::warn!("{what}: {e}; the suspended child was killed before it ran");
            std::io::Error::new(
                e.kind(),
                format!("{what} ({e}); nothing ran, because Lillith could not make sure a stop would reach it"),
            )
        };
        let job = match Job::new_kill_on_close() {
            Ok(j) => j,
            Err(e) => return Err(fail(&mut child, "could not create a kill-job", e)),
        };
        if let Err(e) = job.assign_pid(child.id()) {
            return Err(fail(
                &mut child,
                "could not put the command into its kill-job",
                e,
            ));
        }
        if let Err(e) = resume_process(child.id()) {
            job.terminate();
            return Err(fail(&mut child, "could not resume the command", e));
        }
        Ok((child, Some(job)))
    }
    #[cfg(not(windows))]
    {
        let _ = extra_flags;
        crate::proc::hide(c);
        Ok((c.spawn()?, None))
    }
}

/// Resumes every thread of the (suspended) process `pid`. Returns how many
/// threads were resumed; an error when none was found.
pub fn resume_process(pid: u32) -> std::io::Result<usize> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
        };
        use windows_sys::Win32::System::Threading::{
            OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
        };
        // SAFETY: plain Win32 calls on a snapshot handle we own and close;
        // THREADENTRY32 is a C struct with dwSize set before first use.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap == INVALID_HANDLE_VALUE {
                return Err(std::io::Error::last_os_error());
            }
            let mut te: THREADENTRY32 = std::mem::zeroed();
            te.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
            let mut resumed = 0usize;
            let mut err = None;
            let mut ok = Thread32First(snap, &mut te) != 0;
            while ok {
                if te.th32OwnerProcessID == pid {
                    let th = OpenThread(THREAD_SUSPEND_RESUME, 0, te.th32ThreadID);
                    if th.is_null() {
                        err = Some(std::io::Error::last_os_error());
                    } else {
                        if ResumeThread(th) == u32::MAX {
                            err = Some(std::io::Error::last_os_error());
                        } else {
                            resumed += 1;
                        }
                        CloseHandle(th);
                    }
                }
                ok = Thread32Next(snap, &mut te) != 0;
            }
            CloseHandle(snap);
            match (resumed, err) {
                (0, Some(e)) => Err(e),
                (0, None) => Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("no threads found for process {pid}"),
                )),
                (n, _) => Ok(n),
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "suspended spawn is Windows-only",
        ))
    }
}

/// A job that kills its members when dropped or [`Job::terminate`]d.
pub struct Job {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
}

// SAFETY: the handle is used only through Win32 APIs that accept a HANDLE
// from any thread; we never share mutable Rust state across threads.
#[cfg(windows)]
unsafe impl Send for Job {}

impl Job {
    /// Creates a job with `KILL_ON_JOB_CLOSE` set.
    pub fn new_kill_on_close() -> std::io::Result<Self> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
            use windows_sys::Win32::System::JobObjects::{
                CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            };
            unsafe {
                let h: HANDLE = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() || h == INVALID_HANDLE_VALUE {
                    return Err(std::io::Error::last_os_error());
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if ok == 0 {
                    let e = std::io::Error::last_os_error();
                    CloseHandle(h);
                    return Err(e);
                }
                Ok(Job { handle: h })
            }
        }
        #[cfg(not(windows))]
        {
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "job objects are Windows-only",
            ))
        }
    }

    /// Puts an already-started process into this job by pid.
    pub fn assign_pid(&self, pid: u32) -> std::io::Result<()> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
            use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
            use windows_sys::Win32::System::Threading::{
                OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
            };
            unsafe {
                let proc: HANDLE = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
                if proc.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let ok = AssignProcessToJobObject(self.handle, proc);
                let err = if ok == 0 {
                    Some(std::io::Error::last_os_error())
                } else {
                    None
                };
                CloseHandle(proc);
                match err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = pid;
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "job objects are Windows-only",
            ))
        }
    }

    /// Kills every process still in the job.
    pub fn terminate(&self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::JobObjects::TerminateJobObject;
            unsafe {
                let _ = TerminateJobObject(self.handle, 1);
            }
        }
    }

    /// How many processes are still in the job (`None`: can't tell / not
    /// Windows).
    pub fn active_processes(&self) -> Option<u32> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::JobObjects::{
                JobObjectBasicAccountingInformation, QueryInformationJobObject,
                JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
            };
            // SAFETY: the out buffer is a properly sized, zeroed C struct.
            unsafe {
                let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
                let ok = QueryInformationJobObject(
                    self.handle,
                    JobObjectBasicAccountingInformation,
                    &mut info as *mut _ as *mut _,
                    std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    std::ptr::null_mut(),
                );
                (ok != 0).then_some(info.ActiveProcesses)
            }
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    #[cfg(windows)]
    pub fn raw(&self) -> windows_sys::Win32::Foundation::HANDLE {
        self.handle
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            // KILL_ON_JOB_CLOSE: closing the last handle kills members.
            use windows_sys::Win32::Foundation::CloseHandle;
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

/// Outcome of trying to kill the elevated helper (cfg-independent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelperKill {
    /// No helper was tracked as alive.
    Idle,
    /// Kill was issued and the process wait confirmed it exited.
    Gone,
    /// Kill was issued but we could not confirm exit in time.
    Unconfirmed,
    /// Kill failed to start (no handle / TerminateProcess error).
    Failed,
}

impl HelperKill {
    /// Full stop (Ctrl-C / SIGTERM) reply. Never claims the helper is gone unless
    /// [`HelperKill::Gone`].
    pub fn chat_line(self) -> &'static str {
        match self {
            HelperKill::Idle => "Stopped. Every tracked command tree is gone.",
            HelperKill::Gone => {
                "Stopped. Every tracked command tree is gone and the admin helper is gone."
            }
            HelperKill::Unconfirmed => {
                "Stopped. Every tracked command tree is gone; stopping the admin helper…"
            }
            HelperKill::Failed => {
                "Stopped. Every tracked command tree is gone; could not stop the admin helper."
            }
        }
    }
}

/// Builds the stop reply line from a helper-kill outcome.
pub fn stop_chat_line(helper: HelperKill) -> String {
    helper.chat_line().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_chat_line_is_truthful() {
        assert_eq!(
            stop_chat_line(HelperKill::Idle),
            "Stopped. Every tracked command tree is gone."
        );
        assert_eq!(
            stop_chat_line(HelperKill::Gone),
            "Stopped. Every tracked command tree is gone and the admin helper is gone."
        );
        assert_eq!(
            stop_chat_line(HelperKill::Unconfirmed),
            "Stopped. Every tracked command tree is gone; stopping the admin helper…"
        );
        assert_eq!(
            stop_chat_line(HelperKill::Failed),
            "Stopped. Every tracked command tree is gone; could not stop the admin helper."
        );
        // Never say "gone" unless confirmed.
        for k in [
            HelperKill::Idle,
            HelperKill::Unconfirmed,
            HelperKill::Failed,
        ] {
            assert!(!stop_chat_line(k).contains("helper is gone"), "{k:?}");
        }
    }
}
