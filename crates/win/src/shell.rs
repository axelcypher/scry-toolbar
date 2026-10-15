//! Shell operations: open, launch, reveal.
//!
//! Shell extensions behind `ShellExecuteEx` expect a single-threaded COM apartment, so every call
//! runs on one dedicated thread that initialises COM once ([`ShellThread`]). Callers wait for the
//! result, bounded by a timeout so a hanging shell extension cannot block the engine.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHOpenFolderAndSelectItems,
    SHParseDisplayName, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR};

use scry_core::{PlatformError, PlatformErrorKind};

use crate::cmdline;

/// Time a shell call may take before the caller gives up waiting.
const CALL_TIMEOUT: Duration = Duration::from_secs(15);

enum Job {
    Execute {
        verb: Option<String>,
        file: String,
        params: Option<String>,
        dir: Option<PathBuf>,
    },
    Reveal(PathBuf),
}

type Reply = mpsc::Sender<Result<(), PlatformError>>;

/// The thread that performs shell calls.
#[derive(Debug)]
pub struct ShellThread {
    jobs: mpsc::Sender<(Job, Reply)>,
}

impl ShellThread {
    pub fn start() -> Result<Self, String> {
        let (tx, rx) = mpsc::channel::<(Job, Reply)>();
        thread::Builder::new()
            .name("scry-shell".to_owned())
            .spawn(move || {
                // SAFETY: called once at the start of this thread, before any COM use on it.
                let init = unsafe {
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
                };
                if init.is_err() {
                    tracing::warn!(code = ?init, "CoInitializeEx failed on the shell thread");
                }
                while let Ok((job, reply)) = rx.recv() {
                    let result = match job {
                        Job::Execute {
                            verb,
                            file,
                            params,
                            dir,
                        } => execute(verb.as_deref(), &file, params.as_deref(), dir.as_deref()),
                        Job::Reveal(path) => reveal_now(&path),
                    };
                    let _ = reply.send(result);
                }
            })
            .map_err(|e| format!("cannot start the shell thread: {e}"))?;
        Ok(Self { jobs: tx })
    }

    fn run(&self, job: Job) -> Result<(), PlatformError> {
        let (tx, rx) = mpsc::channel();
        self.jobs
            .send((job, tx))
            .map_err(|_| PlatformError::new(PlatformErrorKind::Unavailable))?;
        rx.recv_timeout(CALL_TIMEOUT)
            .unwrap_or_else(|_| Err(PlatformError::new(PlatformErrorKind::Timeout)))
    }

    /// Opens a URL, file or folder with its default program.
    pub fn open(&self, target: &str) -> Result<(), PlatformError> {
        if target.trim().is_empty() {
            return Err(PlatformError::new(PlatformErrorKind::NotFound));
        }
        self.run(Job::Execute {
            verb: None,
            file: target.to_owned(),
            params: None,
            dir: None,
        })
    }

    /// Starts a program; `elevated` asks for administrator rights (UAC).
    pub fn launch(
        &self,
        program: &Path,
        args: &[String],
        cwd: Option<&Path>,
        elevated: bool,
    ) -> Result<(), PlatformError> {
        let params = (!args.is_empty()).then(|| cmdline::join(args));
        self.run(Job::Execute {
            verb: elevated.then(|| "runas".to_owned()),
            file: program.display().to_string(),
            params,
            dir: cwd.map(Path::to_path_buf),
        })
    }

    /// Selects a file or folder in Explorer.
    pub fn reveal(&self, path: &Path) -> Result<(), PlatformError> {
        if !path.exists() {
            return Err(PlatformError::new(PlatformErrorKind::NotFound)
                .with_target(path.display().to_string()));
        }
        self.run(Job::Reveal(path.to_path_buf()))
    }
}

fn execute(
    verb: Option<&str>,
    file: &str,
    params: Option<&str>,
    dir: Option<&Path>,
) -> Result<(), PlatformError> {
    let verb = verb.map(HSTRING::from);
    let file_w = HSTRING::from(file);
    let params = params.map(HSTRING::from);
    let dir = dir.map(|d| HSTRING::from(d.as_os_str()));
    let pcwstr = |s: &Option<HSTRING>| s.as_ref().map_or(PCWSTR::null(), |h| PCWSTR(h.as_ptr()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: u32::try_from(std::mem::size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0),
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: pcwstr(&verb),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: pcwstr(&params),
        lpDirectory: pcwstr(&dir),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: every string pointer in `info` refers to an HSTRING that lives until the call
    // returns; `info` is fully initialised with its size.
    unsafe { ShellExecuteExW(&raw mut info) }.map_err(|e| {
        let not_found = [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND]
            .iter()
            .any(|c| e.code() == c.to_hresult());
        let kind = if not_found {
            PlatformErrorKind::NotFound
        } else {
            PlatformErrorKind::Failed
        };
        PlatformError::new(kind)
            .with_target(file)
            .with_detail(e.message())
    })
}

fn reveal_now(path: &Path) -> Result<(), PlatformError> {
    let name = HSTRING::from(path.as_os_str());
    let mut pidl = std::ptr::null_mut();
    // SAFETY: `name` is a valid path string; `pidl` receives an ITEMIDLIST allocated by the
    // shell, freed with CoTaskMemFree below.
    unsafe { SHParseDisplayName(&name, None, &raw mut pidl, 0, None) }.map_err(|e| {
        PlatformError::new(PlatformErrorKind::NotFound)
            .with_target(path.display().to_string())
            .with_detail(e.message())
    })?;
    // SAFETY: `pidl` is the valid absolute item id list returned above.
    let result = unsafe { SHOpenFolderAndSelectItems(pidl, None, 0) };
    // SAFETY: `pidl` was allocated by SHParseDisplayName with the COM allocator.
    unsafe { CoTaskMemFree(Some(pidl.cast_const().cast())) };
    result.map_err(|e| PlatformError::failed(e.message()).with_target(path.display().to_string()))
}
