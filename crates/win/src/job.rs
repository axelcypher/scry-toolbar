//! Job objects: a process and everything it starts, ended together.
//!
//! The AI tools (`scry-ai`) start command line programs that may start helpers of their own. A
//! [`ProcessTree`] holds them in a Windows job object with "kill on close": [`ProcessTree::kill`]
//! ends every process in it, and so does dropping the tree (or Scry ending), so nothing is left
//! running in the background after a cancelled or finished question.
//!
//! A process must not start anything before it belongs to the job: it is created suspended
//! ([`CREATE_SUSPENDED`]), put into the job, and only then resumed ([`ProcessTree::adopt`]).

use std::os::windows::io::RawHandle;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};
use windows::core::PCWSTR;

/// Creation flag of a process whose first thread waits until it is resumed
/// (`CREATE_SUSPENDED`).
pub const CREATE_SUSPENDED: u32 = 0x0000_0004;

/// A job object with kill-on-close.
#[derive(Debug)]
pub struct ProcessTree {
    job: HANDLE,
}

// SAFETY: a job handle is a kernel handle of this process; it may be used and closed from any
// thread. `ProcessTree` owns it exclusively and closes it once, in `drop`.
unsafe impl Send for ProcessTree {}
// SAFETY: the methods taking `&self` only pass the handle to thread-safe kernel calls.
unsafe impl Sync for ProcessTree {}

impl ProcessTree {
    /// Creates an empty, unnamed job whose processes end when it is closed.
    pub fn new() -> Result<Self, String> {
        // SAFETY: no security attributes and no name; the returned handle is owned by `Self`.
        let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }
            .map_err(|e| format!("cannot create a job object: {}", e.message()))?;
        let tree = Self { job };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = u32::try_from(std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
            .unwrap_or(u32::MAX);
        // SAFETY: `info` is a fully initialised JOBOBJECT_EXTENDED_LIMIT_INFORMATION and `size`
        // is its size; the job handle is valid (created above).
        unsafe {
            SetInformationJobObject(
                tree.job,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                size,
            )
        }
        .map_err(|e| format!("cannot configure the job object: {}", e.message()))?;
        Ok(tree)
    }

    /// Puts a running process into the job; processes it starts from now on belong to it too.
    pub fn assign(&self, process: RawHandle) -> Result<(), String> {
        // SAFETY: `process` is the handle of a child process the caller holds open for the
        // duration of the call; the job handle is valid.
        unsafe { AssignProcessToJobObject(self.job, HANDLE(process)) }
            .map_err(|e| format!("cannot add the process to the job object: {}", e.message()))
    }

    /// Puts a process created with [`CREATE_SUSPENDED`] into the job and then lets it run, so
    /// everything it ever starts belongs to the job. `pid` is the id of the same process.
    pub fn adopt(&self, process: RawHandle, pid: u32) -> Result<(), String> {
        self.assign(process)?;
        resume(pid)
    }

    /// How many processes of the job are running now.
    pub fn active_processes(&self) -> Option<u32> {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        let size = u32::try_from(std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>())
            .unwrap_or(u32::MAX);
        // SAFETY: `info` is a writable JOBOBJECT_BASIC_ACCOUNTING_INFORMATION of `size` bytes;
        // the job handle is valid.
        unsafe {
            QueryInformationJobObject(
                Some(self.job),
                JobObjectBasicAccountingInformation,
                std::ptr::from_mut(&mut info).cast(),
                size,
                None,
            )
        }
        .ok()
        .map(|()| info.ActiveProcesses)
    }

    /// Ends every process in the job now.
    pub fn kill(&self) {
        // SAFETY: the job handle is valid until `drop`.
        if let Err(e) = unsafe { TerminateJobObject(self.job, 1) } {
            tracing::debug!(error = %e.message(), "cannot terminate the job object");
        }
    }
}

impl Drop for ProcessTree {
    fn drop(&mut self) {
        // SAFETY: the handle was created in `new` and is closed exactly once here; closing the
        // last handle ends the remaining processes (kill on close).
        let _ = unsafe { CloseHandle(self.job) };
    }
}

/// Closes a handle when dropped.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by a successful kernel call and is closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Resumes the threads of process `pid` (created with [`CREATE_SUSPENDED`], it has exactly
/// one, waiting). Uses a Toolhelp snapshot of the threads, which is documented and needs no
/// handle of the process beyond its id.
pub fn resume(pid: u32) -> Result<(), String> {
    // SAFETY: a snapshot of all threads; the returned handle is owned by `Owned`.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) }
        .map(Owned)
        .map_err(|e| format!("cannot list the threads: {}", e.message()))?;
    let mut entry = THREADENTRY32 {
        dwSize: u32::try_from(std::mem::size_of::<THREADENTRY32>()).unwrap_or(u32::MAX),
        ..THREADENTRY32::default()
    };
    let mut resumed = 0usize;
    // SAFETY: `entry` is a THREADENTRY32 with `dwSize` set, the snapshot handle is valid.
    let mut more = unsafe { Thread32First(snapshot.0, &raw mut entry) }.is_ok();
    while more {
        if entry.th32OwnerProcessID == pid {
            // SAFETY: opens a thread of the process by id; the handle is owned by `Owned`.
            let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID) }
                .map(Owned)
                .map_err(|e| format!("cannot open the thread of the process: {}", e.message()))?;
            // SAFETY: the thread handle is valid and has THREAD_SUSPEND_RESUME access.
            if unsafe { ResumeThread(thread.0) } == u32::MAX {
                return Err(format!(
                    "cannot resume the process: {}",
                    windows::core::Error::from_thread().message()
                ));
            }
            resumed += 1;
        }
        // SAFETY: as for `Thread32First`.
        more = unsafe { Thread32Next(snapshot.0, &raw mut entry) }.is_ok();
    }
    if resumed == 0 {
        return Err("the process has no thread to resume".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::time::{Duration, Instant};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[test]
    fn killing_the_tree_ends_its_processes() {
        let tree = ProcessTree::new().unwrap();
        let mut child = std::process::Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        tree.assign(child.as_raw_handle()).unwrap();
        tree.kill();
        let started = Instant::now();
        loop {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "still running");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn dropping_the_tree_ends_its_processes() {
        let tree = ProcessTree::new().unwrap();
        let mut child = std::process::Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        tree.assign(child.as_raw_handle()).unwrap();
        drop(tree);
        let started = Instant::now();
        while child.try_wait().unwrap().is_none() {
            assert!(started.elapsed() < Duration::from_secs(20), "still running");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(20), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_suspended_process_runs_only_once_it_is_in_the_job() {
        let tree = ProcessTree::new().unwrap();
        let mut child = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "exit 7"])
            .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            child.try_wait().unwrap().is_none(),
            "ran before it was resumed"
        );
        tree.adopt(child.as_raw_handle(), child.id()).unwrap();
        wait_until("did not run after resume", || {
            child.try_wait().unwrap().is_some()
        });
        assert_eq!(child.wait().unwrap().code(), Some(7));
    }

    #[test]
    fn a_grandchild_started_at_once_ends_with_the_job() {
        let tree = ProcessTree::new().unwrap();
        // `cmd` starts `ping` as the very first thing it does: a grandchild of this test.
        let mut child = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "ping -n 60 127.0.0.1 >nul"])
            .stdout(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
            .spawn()
            .unwrap();
        tree.adopt(child.as_raw_handle(), child.id()).unwrap();
        wait_until("the grandchild did not start in the job", || {
            tree.active_processes().unwrap_or(0) >= 2
        });
        tree.kill();
        wait_until("processes of the job are still running", || {
            tree.active_processes() == Some(0)
        });
        wait_until("the child is still running", || {
            child.try_wait().unwrap().is_some()
        });
    }

    #[test]
    fn resuming_a_process_that_does_not_exist_fails() {
        // Process ids are multiples of four; 3 is never one.
        assert!(resume(3).is_err());
    }
}
