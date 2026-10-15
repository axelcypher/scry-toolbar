//! Start with Windows (`HKCU\…\Run`).
//!
//! Windows lets users switch autostart entries off in the Task Manager or the Settings app
//! without removing them; that choice is stored under `StartupApproved\Run`. Scry respects it:
//! it reports such an entry as [`AutostartState::DisabledByUser`] instead of silently turning it
//! back on.

use std::path::Path;

use crate::registry;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Name of the value under `Run`.
pub const VALUE_NAME: &str = "Scry";
/// Argument that marks a start by Windows (no window, no first-run hints).
pub const AUTOSTART_ARG: &str = "--autostart";

/// Autostart state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutostartState {
    Off,
    /// On, pointing at the given command.
    On {
        command: String,
    },
    /// The entry exists but the user switched it off in the Task Manager or Settings.
    DisabledByUser,
}

/// The command written to the registry for `exe`.
pub fn command_for(exe: &Path) -> String {
    format!("\"{}\" {AUTOSTART_ARG}", exe.display())
}

/// Reads the current state.
pub fn state() -> Result<AutostartState, String> {
    let Some(command) = registry::read_string(RUN_KEY, VALUE_NAME)? else {
        return Ok(AutostartState::Off);
    };
    // The first byte is even (2) when enabled and odd (3) when disabled.
    if let Some(bytes) = registry::read_binary(APPROVED_KEY, VALUE_NAME)?
        && bytes.first().is_some_and(|b| b % 2 == 1)
    {
        return Ok(AutostartState::DisabledByUser);
    }
    Ok(AutostartState::On { command })
}

/// Turns autostart on for `exe` (or updates the path) or off.
pub fn set(enabled: bool, exe: &Path) -> Result<AutostartState, String> {
    if enabled {
        registry::write_string(RUN_KEY, VALUE_NAME, &command_for(exe))?;
    } else {
        registry::delete_value(RUN_KEY, VALUE_NAME)?;
    }
    state()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_the_path() {
        assert_eq!(
            command_for(Path::new(r"C:\Program Files\Scry\scry.exe")),
            r#""C:\Program Files\Scry\scry.exe" --autostart"#
        );
    }
}
