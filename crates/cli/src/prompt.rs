//! Reading a secret from the console without showing it.
//!
//! Without a Windows console (mintty and other terminals that are not a console) the echo
//! cannot be switched off; the question then says so, and the value is better piped on stdin.

use std::io::{self, BufRead, Write};

use scry_secrets::SecretString;
use zeroize::Zeroizing;

/// Asks on stderr and reads one line from the console with echo switched off.
pub fn hidden(question: &str) -> io::Result<SecretString> {
    let mut err = io::stderr().lock();
    let echo = EchoOff::new();
    if !echo.active() {
        writeln!(
            err,
            "(this terminal shows what you type; pipe the value instead: … | scryctl secrets set NAME)"
        )?;
    }
    write!(err, "{question}")?;
    err.flush()?;
    let mut line = Zeroizing::new(String::new());
    let read = io::stdin().lock().read_line(&mut line);
    drop(echo);
    writeln!(err)?;
    read?;
    Ok(SecretString::new(line.trim_end_matches(['\r', '\n'])))
}

/// Switches the console's echo off while it lives, also when Ctrl+C ends the program.
struct EchoOff {
    #[cfg(windows)]
    active: bool,
}

#[cfg(windows)]
mod console {
    use std::sync::Mutex;

    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{
        CONSOLE_MODE, ENABLE_ECHO_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE,
        SetConsoleCtrlHandler, SetConsoleMode,
    };
    use windows::core::BOOL;

    /// The console input handle (as a number: a handle is no `Send`) and its mode before.
    static SAVED: Mutex<Option<(usize, CONSOLE_MODE)>> = Mutex::new(None);

    fn restore() {
        let saved = SAVED.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some((handle, mode)) = saved {
            // SAFETY: restores the mode read before on the same console input handle.
            let _ = unsafe { SetConsoleMode(HANDLE(handle as *mut _), mode) };
        }
    }

    /// Ctrl+C, Ctrl+Break, closing the window: the echo comes back before the program ends.
    unsafe extern "system" fn on_ctrl(_kind: u32) -> BOOL {
        restore();
        BOOL(0)
    }

    pub(super) fn echo_off() -> bool {
        // SAFETY: plain call; the standard handle belongs to the process and is not closed here.
        let Ok(handle) = (unsafe { GetStdHandle(STD_INPUT_HANDLE) }) else {
            return false;
        };
        let mut mode = CONSOLE_MODE::default();
        // SAFETY: `handle` is the console input handle; `mode` is a valid out pointer.
        if unsafe { GetConsoleMode(handle, &raw mut mode) }.is_err() {
            return false;
        }
        *SAVED.lock().unwrap_or_else(|e| e.into_inner()) = Some((handle.0 as usize, mode));
        // SAFETY: the handler is a plain function that stays valid for the program's life.
        let _ = unsafe { SetConsoleCtrlHandler(Some(on_ctrl), true) };
        // SAFETY: as above; the previous mode is restored in `echo_on` or by the handler.
        unsafe { SetConsoleMode(handle, mode & !ENABLE_ECHO_INPUT) }.is_ok()
    }

    pub(super) fn echo_on() {
        restore();
        // SAFETY: removes the handler added in `echo_off`.
        let _ = unsafe { SetConsoleCtrlHandler(Some(on_ctrl), false) };
    }
}

impl EchoOff {
    fn new() -> Self {
        Self {
            #[cfg(windows)]
            active: console::echo_off(),
        }
    }

    /// Whether the echo is off (there is a Windows console).
    fn active(&self) -> bool {
        #[cfg(windows)]
        return self.active;
        #[cfg(not(windows))]
        false
    }
}

impl Drop for EchoOff {
    fn drop(&mut self) {
        #[cfg(windows)]
        console::echo_on();
    }
}
