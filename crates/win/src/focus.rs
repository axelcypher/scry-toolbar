//! Foreground activation and fullscreen detection.
//!
//! Windows only lets a process take the foreground when it received the last input event. The
//! hotkey message counts as such, so [`activate`] usually succeeds with `SetForegroundWindow`
//! alone; when another program grabbed the input in between, it attaches to the foreground
//! thread's input queue, and as a last resort sends an Alt key stroke (the approach of PowerToys
//! Run), which lifts the restriction. An unassigned key inside the stroke keeps the previous
//! application from opening its menu bar on the Alt release (the "menu mask key" of AutoHotkey).

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_MENU,
};
use windows::Win32::UI::Shell::{
    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsZoomed, SW_RESTORE,
    SetForegroundWindow, ShowWindow, WS_CAPTION, WS_EX_TOOLWINDOW,
};

/// An unassigned virtual key (0xE8): pressed between Alt down and up, so the Alt release is not
/// a lone Alt that activates a menu bar.
const MENU_MASK_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

fn is_foreground(h: HWND) -> bool {
    // SAFETY: plain query.
    let fg = unsafe { GetForegroundWindow() };
    fg == h
}

/// Brings the window to the front and gives it the keyboard focus. Returns whether it worked.
/// Call it on the thread that owns the window.
pub fn activate(raw: isize) -> bool {
    let h = hwnd(raw);
    // SAFETY: all calls take a window handle and tolerate stale ones; the attach is undone
    // before returning.
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        if SetForegroundWindow(h).as_bool() && is_foreground(h) {
            return true;
        }
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        if fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool() {
            let _ = BringWindowToTop(h);
            let _ = SetForegroundWindow(h);
            let _ = AttachThreadInput(me, fg_thread, false);
            if is_foreground(h) {
                return true;
            }
        }
        // An Alt key stroke counts as input of this process and unlocks SetForegroundWindow.
        let key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let none = KEYBD_EVENT_FLAGS(0);
        let inputs = [
            key(VK_MENU, none),
            key(MENU_MASK_KEY, none),
            key(MENU_MASK_KEY, KEYEVENTF_KEYUP),
            key(VK_MENU, KEYEVENTF_KEYUP),
        ];
        let _ = SendInput(
            &inputs,
            i32::try_from(std::mem::size_of::<INPUT>()).unwrap_or(0),
        );
        let _ = SetForegroundWindow(h);
        is_foreground(h)
    }
}

/// Window classes of the shell that may cover a monitor without being "fullscreen".
const SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `buf` is a writable buffer of the given length.
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..usize::try_from(n).unwrap_or(0).min(buf.len())])
}

/// The monitor (`HMONITOR` as integer) on which a fullscreen application (game, video,
/// presentation) is in front, if any. `own` is excluded (the launcher itself).
pub fn fullscreen_monitor(own: Option<isize>) -> Option<isize> {
    // SAFETY: plain queries on the foreground window and its monitor.
    unsafe {
        let state = SHQueryUserNotificationState().ok();
        let fg = GetForegroundWindow();
        if fg.is_invalid() || own.is_some_and(|o| hwnd(o) == fg) {
            return None;
        }
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if state == Some(QUNS_RUNNING_D3D_FULL_SCREEN) || state == Some(QUNS_PRESENTATION_MODE) {
            return Some(monitor.0 as isize);
        }
        if SHELL_CLASSES.contains(&class_name(fg).as_str()) {
            return None;
        }
        // Tool windows (overlays, notifications) are not applications in fullscreen.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ex_style = GetWindowLongPtrW(fg, GWL_EXSTYLE) as u32;
        let busy = state == Some(QUNS_BUSY);
        if ex_style & WS_EX_TOOLWINDOW.0 != 0 || (IsZoomed(fg).as_bool() && !busy) {
            // A maximised window (own title bar, auto-hidden taskbar) only looks fullscreen.
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: u32::try_from(std::mem::size_of::<MONITORINFO>()).unwrap_or(0),
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &raw mut info).as_bool() {
            return None;
        }
        let mut rect = RECT::default();
        let size = u32::try_from(std::mem::size_of::<RECT>()).unwrap_or(0);
        if DwmGetWindowAttribute(
            fg,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size,
        )
        .is_err()
        {
            let _ = GetWindowRect(fg, &raw mut rect);
        }
        let m = info.rcMonitor;
        let covers = rect.left <= m.left
            && rect.top <= m.top
            && rect.right >= m.right
            && rect.bottom >= m.bottom;
        // A maximised window with an auto-hidden taskbar covers the monitor too; it still has a
        // caption, a fullscreen window does not.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let style = GetWindowLongPtrW(fg, GWL_STYLE) as u32;
        let captioned = style & WS_CAPTION.0 == WS_CAPTION.0;
        (covers && (!captioned || busy)).then_some(monitor.0 as isize)
    }
}
