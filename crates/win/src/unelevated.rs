//! Starting a program with the signed-in user's normal rights while Scry runs elevated.
//!
//! The installer starts Scry again after an update, possibly with administrator rights (see
//! `scry_update::restart`). Such a Scry asks the desktop's Explorer to start it again: the
//! desktop window's folder view hands out the shell's automation object (`IShellDispatch2`),
//! whose `ShellExecute` runs inside `explorer.exe`. The new process therefore gets Explorer's
//! token, i.e. the user's normal rights, and Explorer as its parent: desktop folder view →
//! `IShellFolderViewDual::Application` → `IShellDispatch2::ShellExecute`, the approach of
//! Raymond Chen's "How can I launch an unelevated process from my elevated process and vice
//! versa?" (The Old New Thing). Whether Scry then really runs unelevated is still to be measured
//! on Windows (`docs/installation.md`).
//!
//! The COM calls run on a short-lived thread of their own (a single-threaded apartment that is
//! closed again), so the caller's thread stays as it was; the caller waits at most [`TIMEOUT`].
//! Without a desktop (no Explorer running), the call fails and the caller decides what to do.

use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IDispatch, IServiceProvider,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    CSIDL_DESKTOP, IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellView, IShellWindows,
    SID_STopLevelBrowser, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{BSTR, Interface as _};

/// Longest time the caller waits for Explorer.
pub const TIMEOUT: Duration = Duration::from_secs(10);

fn bstr(path: &Path) -> BSTR {
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    BSTR::from_wide(&wide)
}

/// Asks the desktop's Explorer to start `program` with `args` in the folder `dir`. COM must be
/// initialised on this thread.
fn shell_execute(program: &Path, args: &str, dir: &Path) -> windows::core::Result<()> {
    // SAFETY: COM is initialised on this thread (see `start_as_user`); every pointer passed lives
    // until the call returns, and the interfaces are released when they go out of scope, before
    // COM is closed on this thread.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let location = VARIANT::from(CSIDL_DESKTOP as i32);
        let root = VARIANT::default();
        let mut hwnd = 0i32;
        let desktop: IDispatch = windows.FindWindowSW(
            &raw const location,
            &raw const root,
            SWC_DESKTOP,
            &raw mut hwnd,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = desktop
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let view: IShellView = browser.QueryActiveShellView()?;
        let background: IDispatch = view.GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = background
            .cast::<IShellFolderViewDual>()?
            .Application()?
            .cast()?;
        shell.ShellExecute(
            &bstr(program),
            &VARIANT::from(args),
            &VARIANT::from(bstr(dir)),
            &VARIANT::from(""),
            &VARIANT::from(SW_SHOWNORMAL.0),
        )
    }
}

/// Starts `program` with `args` (working folder: the program's folder) through the desktop's
/// Explorer, with the signed-in user's normal rights. Returns once Explorer accepted the request;
/// an error when there is no desktop, Explorer refused or did not answer within [`TIMEOUT`].
pub fn start_as_user(program: &Path, args: &str) -> Result<(), String> {
    let program = program.to_owned();
    let args = args.to_owned();
    let dir = program
        .parent()
        .map_or_else(|| program.clone(), Path::to_owned);
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("scry-start-as-user".to_owned())
        .spawn(move || {
            // SAFETY: called once at the start of this thread, before any COM use on it.
            let init =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            let result = if init.is_ok() {
                let result = shell_execute(&program, &args, &dir).map_err(|e| e.message());
                // SAFETY: balances the successful CoInitializeEx above; every COM object of
                // this thread was released when `shell_execute` returned.
                unsafe { CoUninitialize() };
                result
            } else {
                Err(format!("COM is not available: {}", init.message()))
            };
            let _ = tx.send(result);
        })
        .map_err(|e| format!("cannot start a thread: {e}"))?;
    match rx.recv_timeout(TIMEOUT) {
        Ok(result) => result.map_err(|e| format!("the desktop's Explorer did not start it: {e}")),
        Err(_) => Err(format!(
            "the desktop's Explorer did not answer within {} s",
            TIMEOUT.as_secs()
        )),
    }
}
