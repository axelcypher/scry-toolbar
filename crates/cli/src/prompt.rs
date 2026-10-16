//! Reading a secret from the console without showing it.

use std::io::{self, BufRead, Write};

use scry_secrets::SecretString;

/// Asks on stderr and reads one line from the console with echo switched off.
pub fn hidden(question: &str) -> io::Result<SecretString> {
    let mut err = io::stderr().lock();
    write!(err, "{question}")?;
    err.flush()?;
    let line = {
        let _echo = EchoOff::new();
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line)?;
        line
    };
    writeln!(err)?;
    Ok(SecretString::new(line.trim_end_matches(['\r', '\n'])))
}

/// Switches the console's echo off while it lives.
struct EchoOff {
    #[cfg(windows)]
    restore: Option<(
        windows::Win32::Foundation::HANDLE,
        windows::Win32::System::Console::CONSOLE_MODE,
    )>,
}

#[cfg(windows)]
impl EchoOff {
    fn new() -> Self {
        use windows::Win32::System::Console::{
            CONSOLE_MODE, ENABLE_ECHO_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE,
            SetConsoleMode,
        };
        // SAFETY: plain call; the standard handle is owned by the process and not closed here.
        let Ok(handle) = (unsafe { GetStdHandle(STD_INPUT_HANDLE) }) else {
            return Self { restore: None };
        };
        let mut mode = CONSOLE_MODE::default();
        // SAFETY: `handle` is the console input handle; `mode` is a valid out pointer.
        if unsafe { GetConsoleMode(handle, &raw mut mode) }.is_err() {
            return Self { restore: None };
        }
        // SAFETY: as above; the previous mode is restored in Drop.
        let switched = unsafe { SetConsoleMode(handle, mode & !ENABLE_ECHO_INPUT) }.is_ok();
        Self {
            restore: switched.then_some((handle, mode)),
        }
    }
}

#[cfg(not(windows))]
impl EchoOff {
    fn new() -> Self {
        Self {}
    }
}

impl Drop for EchoOff {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some((handle, mode)) = self.restore {
            // SAFETY: restores the mode read in `new` on the same console handle.
            let _ = unsafe { windows::Win32::System::Console::SetConsoleMode(handle, mode) };
        }
    }
}
