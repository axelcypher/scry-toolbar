//! Window styling.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};

/// Asks Windows 11 to round the corners of an undecorated window. Older systems ignore it.
pub fn round_corners(raw: isize) {
    let pref = DWMWCP_ROUND;
    let size = u32::try_from(std::mem::size_of_val(&pref)).unwrap_or(4);
    // SAFETY: passes a pointer to a DWM_WINDOW_CORNER_PREFERENCE value of the stated size.
    let result = unsafe {
        DwmSetWindowAttribute(
            HWND(raw as *mut c_void),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const pref).cast(),
            size,
        )
    };
    if let Err(e) = result {
        tracing::debug!(error = %e, "rounded corners not available");
    }
}
