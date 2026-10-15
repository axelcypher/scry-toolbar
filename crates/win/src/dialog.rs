//! Windows' own dialog to choose a folder or a program (`IFileOpenDialog`).
//!
//! The dialog needs a single-threaded apartment, so it runs on a thread of its own; the caller
//! blocks until the user has chosen or cancelled. With an owner window the dialog is modal to it.

use std::ffi::c_void;
use std::path::PathBuf;

use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
    IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::core::{HSTRING, PCWSTR};

/// Longest title passed to the dialog.
const MAX_TITLE: usize = 200;

/// What to choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Folder,
    /// An `.exe` file.
    Program,
}

/// Shows the dialog; `None` when the user cancelled. `owner` is the window handle the dialog
/// belongs to.
pub fn pick(kind: Pick, owner: Option<isize>, title: &str) -> Result<Option<PathBuf>, String> {
    let title: String = title.chars().take(MAX_TITLE).collect();
    std::thread::Builder::new()
        .name("scry-dialog".to_owned())
        .spawn(move || on_sta(kind, owner, &title))
        .map_err(|e| format!("cannot open the dialog: {e}"))?
        .join()
        .map_err(|_| "the dialog failed".to_owned())?
}

fn on_sta(kind: Pick, owner: Option<isize>, title: &str) -> Result<Option<PathBuf>, String> {
    // SAFETY: called once at the start of this thread, before any COM use on it.
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    if init.is_err() {
        return Err(format!("COM is not available: {}", init.message()));
    }
    let result = show(kind, owner, title);
    // SAFETY: balances the successful CoInitializeEx above, after every COM object is released.
    unsafe { CoUninitialize() };
    result
}

fn show(kind: Pick, owner: Option<isize>, title: &str) -> Result<Option<PathBuf>, String> {
    let fail = |e: windows::core::Error| e.message().to_string();
    // SAFETY: creates the system's file dialog object; released when `dialog` is dropped.
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }.map_err(fail)?;
    let title = HSTRING::from(title);
    let (name, spec) = (HSTRING::from("*.exe"), HSTRING::from("*.exe"));
    let filters = [COMDLG_FILTERSPEC {
        pszName: PCWSTR(name.as_ptr()),
        pszSpec: PCWSTR(spec.as_ptr()),
    }];
    // SAFETY: plain calls on a valid dialog; `title`, `name` and `spec` outlive them.
    unsafe {
        let mut options = dialog.GetOptions().map_err(fail)? | FOS_FORCEFILESYSTEM;
        options |= match kind {
            Pick::Folder => FOS_PICKFOLDERS | FOS_PATHMUSTEXIST,
            Pick::Program => FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST,
        };
        dialog.SetOptions(options).map_err(fail)?;
        dialog.SetTitle(&title).map_err(fail)?;
        if kind == Pick::Program {
            dialog.SetFileTypes(&filters).map_err(fail)?;
        }
    }
    let owner = owner.map(|h| HWND(h as *mut c_void));
    // SAFETY: shows the modal dialog; `owner` is a window handle of this process or none.
    match unsafe { dialog.Show(owner) } {
        Ok(()) => {}
        // The user closed the dialog.
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
        Err(e) => return Err(fail(e)),
    }
    // SAFETY: after a successful Show the dialog has a result item.
    let item = unsafe { dialog.GetResult() }.map_err(fail)?;
    // SAFETY: the returned string is allocated by COM and freed below.
    let raw = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.map_err(fail)?;
    // SAFETY: `raw` is a NUL-terminated wide string from GetDisplayName.
    let path = unsafe { raw.to_string() };
    // SAFETY: frees the string GetDisplayName allocated; it is not used afterwards.
    unsafe { CoTaskMemFree(Some(raw.0 as *const c_void)) };
    path.map(|p| Some(PathBuf::from(p)))
        .map_err(|e| format!("the chosen path cannot be read: {e}"))
}
