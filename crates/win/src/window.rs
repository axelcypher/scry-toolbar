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

/// Shows a modal error message (for failures before any window of Scry exists).
pub fn error_box(title: &str, text: &str) {
    let title = windows::core::HSTRING::from(title);
    let text = windows::core::HSTRING::from(text);
    // SAFETY: both strings live until the call returns; no owner window.
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
            None,
            &text,
            &title,
            windows::Win32::UI::WindowsAndMessaging::MB_ICONERROR
                | windows::Win32::UI::WindowsAndMessaging::MB_OK,
        );
    }
}

/// The Windows build number (22000 and later is Windows 11), from the registry.
pub fn windows_build() -> Option<u32> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let mut buf = [0u16; 32];
    let mut size = u32::try_from(std::mem::size_of_val(&buf)).unwrap_or(64);
    // SAFETY: `buf` is writable for `size` bytes.
    let code = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            windows::core::w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            windows::core::w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    if code.is_err() {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_number_is_plausible() {
        // Windows 10 starts at 10240.
        assert!(windows_build().is_some_and(|b| b >= 10240));
    }
}
