//! The open application windows (what Alt+Tab shows) for the window switcher.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetWindow,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, PostMessageW, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};

/// A top-level window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopWindow {
    /// The window handle as integer.
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    /// Program file of the process (for Store apps the app's process, not the frame host).
    pub exe: Option<PathBuf>,
    pub minimized: bool,
}

fn handle(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `buf` is a writable buffer of the given length.
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..usize::try_from(n).unwrap_or(0).min(buf.len())])
}

fn title(h: HWND) -> String {
    // SAFETY: the length query and the copy into a buffer of that size (+1 for the NUL).
    unsafe {
        let len = usize::try_from(GetWindowTextLengthW(h)).unwrap_or(0);
        if len == 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len + 1];
        let n = usize::try_from(GetWindowTextW(h, &mut buf))
            .unwrap_or(0)
            .min(len);
        String::from_utf16_lossy(&buf[..n])
    }
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: plain query writing the process id.
    unsafe { GetWindowThreadProcessId(h, Some(&raw mut pid)) };
    pid
}

/// The program file of a process.
pub fn process_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: the handle is opened with query rights only and closed before returning; the
    // name is written into a buffer of the passed length.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = u32::try_from(buf.len()).unwrap_or(0);
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &raw mut len,
        );
        let _ = CloseHandle(process);
        ok.ok()?;
        let len = usize::try_from(len).unwrap_or(0).min(buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

fn is_cloaked(h: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: DWMWA_CLOAKED writes a DWORD into `cloaked`.
    let r = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast::<c_void>(),
            u32::try_from(std::mem::size_of::<u32>()).unwrap_or(4),
        )
    };
    r.is_ok() && cloaked != 0
}

/// Shell windows that are always there and never what the user switches to.
const SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

/// Whether Alt+Tab would show this window.
fn is_switchable(h: HWND) -> bool {
    // SAFETY: plain queries on a handle from EnumWindows.
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        let owner = GetWindow(h, GW_OWNER).unwrap_or_default();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let tool = ex & WS_EX_TOOLWINDOW.0 != 0;
        let app = ex & WS_EX_APPWINDOW.0 != 0;
        if (!owner.is_invalid() || tool) && !app {
            return false;
        }
    }
    !is_cloaked(h) && !SHELL_CLASSES.contains(&class_name(h).as_str())
}

/// For a Store app frame, the process of the hosted app window.
fn hosted_pid(frame: HWND, frame_pid: u32) -> Option<u32> {
    struct Search {
        frame_pid: u32,
        found: Option<u32>,
    }
    unsafe extern "system" fn child(h: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the `Search` owned by the caller for the duration of the enumeration.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let pid = pid_of(h);
        if pid != 0 && pid != search.frame_pid {
            search.found = Some(pid);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search {
        frame_pid,
        found: None,
    };
    // SAFETY: the callback only touches `search`, which outlives the call.
    unsafe {
        let _ = EnumChildWindows(Some(frame), Some(child), LPARAM((&raw mut search) as isize));
    }
    search.found
}

/// The windows the user can switch to, front to back. Windows of this process are left out.
pub fn list() -> Vec<TopWindow> {
    unsafe extern "system" fn collect(h: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the Vec owned by `list` for the duration of the enumeration.
        let out = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        out.push(h);
        BOOL(1)
    }
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `handles`, which outlives the call.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM((&raw mut handles) as isize));
    }
    // SAFETY: plain query.
    let me = unsafe { GetCurrentProcessId() };
    let mut out = Vec::new();
    for h in handles {
        if !is_switchable(h) {
            continue;
        }
        let title = title(h);
        let pid = pid_of(h);
        if title.trim().is_empty() || pid == me {
            continue;
        }
        let mut exe = process_path(pid);
        if class_name(h) == "ApplicationFrameWindow"
            && let Some(hosted) = hosted_pid(h, pid)
        {
            exe = process_path(hosted).or(exe);
        }
        // SAFETY: plain query.
        let minimized = unsafe { IsIconic(h) }.as_bool();
        out.push(TopWindow {
            hwnd: h.0 as isize,
            pid,
            title,
            exe,
            minimized,
        });
    }
    out
}

/// Whether `hwnd` still is a window of process `pid` (handles are reused after a window closes).
pub fn is_same(hwnd: isize, pid: u32) -> bool {
    let h = handle(hwnd);
    // SAFETY: plain query; stale handles are tolerated.
    unsafe { IsWindow(Some(h)) }.as_bool() && pid_of(h) == pid
}

/// Asks a window to close (like clicking its close button; the program may ask to save).
pub fn close(hwnd: isize, pid: u32) -> Result<(), String> {
    if !is_same(hwnd, pid) {
        return Err("the window no longer exists".to_owned());
    }
    // SAFETY: posting WM_CLOSE to a verified window handle.
    unsafe { PostMessageW(Some(handle(hwnd)), WM_CLOSE, WPARAM(0), LPARAM(0)) }
        .map_err(|e| e.message())
}

/// Brings a window to the front.
pub fn switch_to(hwnd: isize, pid: u32) -> Result<(), String> {
    if !is_same(hwnd, pid) {
        return Err("the window no longer exists".to_owned());
    }
    if crate::focus::activate(hwnd) {
        Ok(())
    } else {
        Err("Windows did not bring the window to the front".to_owned())
    }
}

/// Whether two program paths name the same file (Windows paths ignore case).
fn same_program(a: &Path, b: &Path) -> bool {
    a.as_os_str()
        .to_string_lossy()
        .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
}

/// Whether a process of the program `exe` runs, with or without a window (an app that sits in
/// the notification area has none the switcher lists). Compares the full path, so another
/// program of the same file name does not count.
pub fn is_running(exe: &Path) -> bool {
    struct Snapshot(HANDLE);
    impl Drop for Snapshot {
        fn drop(&mut self) {
            // SAFETY: the handle came from CreateToolhelp32Snapshot and is closed once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
    let Some(name) = exe.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return false;
    };
    // SAFETY: a snapshot of all processes; the handle is owned by `Snapshot`.
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }).map(Snapshot)
    else {
        return false;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(u32::MAX),
        ..PROCESSENTRY32W::default()
    };
    // SAFETY: `entry` is a PROCESSENTRY32W with `dwSize` set, the snapshot handle is valid.
    let mut more = unsafe { Process32FirstW(snapshot.0, &raw mut entry) }.is_ok();
    while more {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let file = String::from_utf16_lossy(&entry.szExeFile[..len]);
        if file.eq_ignore_ascii_case(&name)
            && process_path(entry.th32ProcessID).is_some_and(|p| same_program(&p, exe))
        {
            return true;
        }
        // SAFETY: as for `Process32FirstW`.
        more = unsafe { Process32NextW(snapshot.0, &raw mut entry) }.is_ok();
    }
    false
}

/// Brings the first window of the program `exe` to the front. `Ok(false)`: it shows none.
pub fn bring_to_front(exe: &Path) -> Result<bool, String> {
    let Some(w) = list()
        .into_iter()
        .find(|w| w.exe.as_deref().is_some_and(|p| same_program(p, exe)))
    else {
        return Ok(false);
    };
    switch_to(w.hwnd, w.pid).map(|()| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_running_programs_by_their_path() {
        let me = std::env::current_exe().unwrap();
        assert!(is_running(&me));
        // Same file name elsewhere, or no such program: not running.
        let elsewhere = std::env::temp_dir().join(me.file_name().unwrap());
        assert!(!is_running(&elsewhere));
        assert!(!is_running(Path::new(
            r"C:\nowhere\scry-no-such-program.exe"
        )));
        assert!(!is_running(Path::new("")));
    }

    #[test]
    fn lists_windows_without_crashing() {
        // A session without a desktop has no windows; with one, every entry must be complete.
        for w in list() {
            assert!(!w.title.trim().is_empty());
            assert!(is_same(w.hwnd, w.pid));
        }
        assert!(!is_same(0, 0));
        assert!(close(0, 0).is_err());
    }

    #[test]
    fn own_process_path() {
        // SAFETY: plain query.
        let me = unsafe { GetCurrentProcessId() };
        let path = process_path(me).unwrap();
        assert!(path.is_absolute());
        assert_eq!(process_path(0), None);
    }
}
