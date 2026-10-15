//! Session and power commands: lock, sleep, hibernate, sign out, restart, shut down, and
//! emptying the recycle bin.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use windows::Win32::System::Power::{IsPwrHibernateAllowed, SetSuspendState};
use windows::Win32::System::Shutdown::{
    EWX_LOGOFF, ExitWindowsEx, LockWorkStation, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER,
};
use windows::Win32::UI::Shell::{
    SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHQUERYRBINFO,
    SHQueryRecycleBinW,
};
use windows::core::PCWSTR;

/// `CREATE_NO_WINDOW`: no console flashes up for shutdown.exe.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn lock() -> Result<(), String> {
    // SAFETY: no arguments; fails only without an interactive desktop.
    unsafe { LockWorkStation() }.map_err(|e| e.message())
}

pub fn hibernate_available() -> bool {
    // SAFETY: plain query.
    unsafe { IsPwrHibernateAllowed() }
}

/// Sleep (or hibernate). Returns after the computer woke up again.
pub fn suspend(hibernate: bool) -> Result<(), String> {
    // SAFETY: plain call; wake events stay enabled.
    if unsafe { SetSuspendState(hibernate, false, false) } {
        Ok(())
    } else {
        Err(windows::core::Error::from_thread().message())
    }
}

pub fn sign_out() -> Result<(), String> {
    // SAFETY: logging off the own session needs no privilege.
    unsafe {
        ExitWindowsEx(
            EWX_LOGOFF,
            SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
        )
    }
    .map_err(|e| e.message())
}

fn shutdown_exe() -> PathBuf {
    let root =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    root.join("System32").join("shutdown.exe")
}

/// Restarts or shuts down through shutdown.exe, which asks running programs to close the way
/// the Start menu does.
pub fn shut_down(restart: bool) -> Result<(), String> {
    let status = Command::new(shutdown_exe())
        .args([if restart { "/r" } else { "/s" }, "/t", "0"])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("cannot run shutdown.exe: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("shutdown.exe failed ({status})"))
    }
}

/// Empties the recycle bins of all drives without asking (Scry asks before).
pub fn empty_recycle_bin() -> Result<(), String> {
    // SAFETY: no window, all drives (null root path).
    unsafe {
        SHEmptyRecycleBinW(
            None,
            PCWSTR::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        )
    }
    .map_err(|e| e.message())
}

/// Number of items in the recycle bins of all drives, `None` if Windows cannot tell.
/// [`empty_recycle_bin`] fails for an empty bin, so callers check this first.
pub fn recycle_bin_items() -> Option<u64> {
    let mut info = SHQUERYRBINFO {
        cbSize: u32::try_from(std::mem::size_of::<SHQUERYRBINFO>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: `info` is a writable struct with its size set; the null root path means all drives.
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &raw mut info) }.ok()?;
    u64::try_from(info.i64NumItems).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_exe_is_absolute() {
        assert!(shutdown_exe().is_absolute());
        assert!(shutdown_exe().ends_with("System32/shutdown.exe"));
        let _ = hibernate_available();
    }

    #[test]
    fn recycle_bin_can_be_queried() {
        // Read-only; the result depends on the machine.
        let _ = recycle_bin_items();
    }
}
