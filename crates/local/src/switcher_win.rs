//! [`WindowSource`] on Windows.

use std::time::{Duration, Instant};

use scry_win::toplevel;

use crate::switcher::{WINDOW_GONE, WindowEntry, WindowSource};

/// How long `close` waits for the window to go away, so the refreshed list no longer shows it.
/// A program asking to save keeps its window; the wait then simply ends.
const CLOSE_WAIT: Duration = Duration::from_millis(800);
const CLOSE_POLL: Duration = Duration::from_millis(40);

/// The application windows of the desktop.
#[derive(Debug, Default, Clone, Copy)]
pub struct WinWindows;

impl WindowSource for WinWindows {
    fn list(&self) -> Result<Vec<WindowEntry>, String> {
        Ok(toplevel::list()
            .into_iter()
            .map(|w| WindowEntry {
                hwnd: w.hwnd,
                pid: w.pid,
                title: w.title,
                exe: w.exe,
                minimized: w.minimized,
            })
            .collect())
    }

    fn switch_to(&self, hwnd: isize, pid: u32) -> Result<(), String> {
        if !toplevel::is_same(hwnd, pid) {
            return Err(WINDOW_GONE.to_owned());
        }
        toplevel::switch_to(hwnd, pid)
    }

    fn close(&self, hwnd: isize, pid: u32) -> Result<(), String> {
        if !toplevel::is_same(hwnd, pid) {
            return Err(WINDOW_GONE.to_owned());
        }
        toplevel::close(hwnd, pid)?;
        let started = Instant::now();
        while toplevel::is_same(hwnd, pid) && started.elapsed() < CLOSE_WAIT {
            std::thread::sleep(CLOSE_POLL);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_windows_without_crashing() {
        // Read-only: a session without a desktop has no windows; with one, entries are complete.
        for w in WinWindows.list().unwrap() {
            assert!(!w.title.trim().is_empty());
            assert_ne!(w.hwnd, 0);
        }
        // A handle that is no window is refused before anything is sent.
        assert_eq!(WinWindows.close(0, 0), Err(WINDOW_GONE.to_owned()));
        assert_eq!(WinWindows.switch_to(0, 0), Err(WINDOW_GONE.to_owned()));
    }
}
