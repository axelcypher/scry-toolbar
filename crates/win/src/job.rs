//! Job objects: a process and everything it starts, ended together.
//!
//! The AI tools (`scry-ai`) start command line programs that may start helpers of their own. A
//! [`ProcessTree`] holds them in a Windows job object with "kill on close": [`ProcessTree::kill`]
//! ends every process in it, and so does dropping the tree (or Scry ending), so nothing is left
//! running in the background after a cancelled or finished question.

use std::os::windows::io::RawHandle;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows::core::PCWSTR;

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
}
