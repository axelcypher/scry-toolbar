//! Monitors and the placement of the launcher window.

use scry_config::WindowPosition;
use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow};
use windows::core::BOOL;

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

/// One monitor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    /// `HMONITOR` as integer.
    pub handle: isize,
    pub bounds: Rect,
    /// Bounds without the taskbar and docked bars.
    pub work: Rect,
    /// DPI scale (1.0 = 96 DPI).
    pub scale: f64,
    pub primary: bool,
}

fn describe(handle: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFO {
        cbSize: u32::try_from(std::mem::size_of::<MONITORINFO>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: `info` is a valid MONITORINFO with its size set.
    if !unsafe { GetMonitorInfoW(handle, &raw mut info) }.as_bool() {
        return None;
    }
    let (mut dx, mut dy) = (96u32, 96u32);
    // SAFETY: writes two u32 values.
    let scale = if unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &raw mut dx, &raw mut dy) }
        .is_ok()
    {
        f64::from(dx) / 96.0
    } else {
        1.0
    };
    Some(Monitor {
        handle: handle.0 as isize,
        bounds: info.rcMonitor.into(),
        work: info.rcWork.into(),
        scale,
        // MONITORINFOF_PRIMARY
        primary: info.dwFlags & 1 != 0,
    })
}

/// All monitors.
pub fn all() -> Vec<Monitor> {
    unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the pointer to the Vec passed below, alive for the enumeration.
        let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
        list.push(m);
        BOOL(1)
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only pushes into `handles`, which outlives the call.
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM((&raw mut handles) as isize),
        )
    };
    handles.into_iter().filter_map(describe).collect()
}

fn at_cursor() -> Option<Monitor> {
    let mut p = POINT::default();
    // SAFETY: writes one POINT.
    unsafe { GetCursorPos(&raw mut p) }.ok()?;
    // SAFETY: plain query.
    describe(unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) })
}

fn of_foreground() -> Option<Monitor> {
    // SAFETY: plain queries.
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() {
        return None;
    }
    // SAFETY: plain query with a window handle that may be stale (handled by the API).
    describe(unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) })
}

/// The monitor a window is on (the nearest one).
pub fn of_window(hwnd: isize) -> Option<Monitor> {
    // SAFETY: plain query with a window handle that may be stale (handled by the API).
    describe(unsafe { MonitorFromWindow(HWND(hwnd as *mut c_void), MONITOR_DEFAULTTONEAREST) })
}

fn primary() -> Option<Monitor> {
    // SAFETY: plain query.
    describe(unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) })
}

/// The monitor to open on. `avoid` is a monitor with a fullscreen application (for the
/// "other monitor" policy); another monitor is preferred when there is one.
pub fn choose(policy: WindowPosition, avoid: Option<isize>) -> Option<Monitor> {
    let preferred = match policy {
        WindowPosition::CursorMonitor => at_cursor(),
        WindowPosition::FocusedMonitor => of_foreground().or_else(at_cursor),
        WindowPosition::Primary => primary(),
    }
    .or_else(primary);
    match (preferred, avoid) {
        (Some(m), Some(a)) if m.handle == a => {
            all().into_iter().find(|o| o.handle != a).or(Some(m))
        }
        (m, _) => m,
    }
}

/// Top edge and height (physical pixels) of a window on `monitor` that wants its top at
/// `wanted` (where it was placed) and is `height` tall: no taller than the work area, the top
/// where it was while the window fits below it, else as far up as needed (never above the work
/// area). The launcher grows downward as results arrive; this keeps it on the screen.
pub fn fit(monitor: &Monitor, wanted: i32, height: i32) -> (i32, i32) {
    let w = monitor.work;
    let height = height.clamp(0, w.height().max(0));
    let top = wanted.min(w.bottom - height).max(w.top);
    (top, height)
}

/// Top-left corner (physical pixels) for a window of `width` × `height` physical pixels:
/// centred horizontally, at a fifth of the work area's height (like Spotlight and Raycast).
pub fn place(monitor: &Monitor, width: i32, height: i32) -> (i32, i32) {
    let w = monitor.work;
    let x = w.left + (w.width() - width).max(0) / 2;
    let y = w.top + (w.height() / 5).min((w.height() - height).max(0));
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_is_centred_and_inside_the_work_area() {
        let m = Monitor {
            handle: 1,
            bounds: Rect {
                left: 1920,
                top: 0,
                right: 3840,
                bottom: 1080,
            },
            work: Rect {
                left: 1920,
                top: 0,
                right: 3840,
                bottom: 1040,
            },
            scale: 1.0,
            primary: false,
        };
        assert_eq!(place(&m, 800, 400), (1920 + 560, 208));
        // A window taller than the space below the fifth line moves up.
        let (_, y) = place(&m, 800, 1000);
        assert_eq!(y, 40);
        // Wider than the monitor: starts at the left edge.
        assert_eq!(place(&m, 4000, 100).0, 1920);
    }

    #[test]
    fn a_growing_window_stays_on_the_screen() {
        let m = Monitor {
            handle: 1,
            bounds: Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            work: Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            },
            scale: 1.0,
            primary: true,
        };
        // Fits below its place: stays there.
        assert_eq!(fit(&m, 208, 500), (208, 500));
        // Would reach below the taskbar: moves up just enough.
        assert_eq!(fit(&m, 208, 900), (140, 900));
        // Taller than the work area: as tall as it, at its top.
        assert_eq!(fit(&m, 208, 1300), (0, 1040));
        // Shrinks again: back to where it was placed.
        assert_eq!(fit(&m, 208, 300), (208, 300));
        // A place above the work area (another monitor's coordinates) is pulled in.
        assert_eq!(fit(&m, -50, 300), (0, 300));
    }

    #[test]
    fn there_is_a_monitor() {
        let all = all();
        assert!(!all.is_empty());
        assert!(all.iter().any(|m| m.primary));
        assert!(choose(WindowPosition::Primary, None).is_some_and(|m| m.primary));
        assert!(choose(WindowPosition::CursorMonitor, None).is_some());
    }
}
