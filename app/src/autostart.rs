//! Autostart follows `general.autostart`: the configuration is the only switch, and every applied
//! configuration brings the `Run` entry in line with it. A user who switched Scry off in the Task
//! Manager keeps that choice; the settings show it.

use std::path::PathBuf;

use scry_win::autostart::{AutostartState, command_for};
use serde::Serialize;

/// Access to the autostart entry (the registry in the app, a fake in tests).
pub trait AutostartBackend: Send + Sync {
    fn state(&self) -> Result<AutostartState, String>;
    fn set(&self, enabled: bool) -> Result<(), String>;
    /// The command the entry should contain for this executable.
    fn expected_command(&self) -> String;
}

/// The registry entry for the running executable.
#[derive(Debug)]
pub struct WinAutostart {
    exe: PathBuf,
}

impl WinAutostart {
    pub fn current() -> Result<Self, String> {
        Ok(Self {
            exe: std::env::current_exe().map_err(|e| e.to_string())?,
        })
    }
}

impl AutostartBackend for WinAutostart {
    fn state(&self) -> Result<AutostartState, String> {
        scry_win::autostart::state()
    }

    fn set(&self, enabled: bool) -> Result<(), String> {
        scry_win::autostart::set(enabled, &self.exe).map(|_| ())
    }

    fn expected_command(&self) -> String {
        command_for(&self.exe)
    }
}

/// Autostart as the settings window shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutostartStatus {
    /// `off`, `on` or `disabled-by-user`.
    pub state: &'static str,
    pub error: Option<String>,
}

impl AutostartStatus {
    fn from_state(state: &Result<AutostartState, String>) -> Self {
        match state {
            Ok(AutostartState::Off) => Self {
                state: "off",
                error: None,
            },
            Ok(AutostartState::On { .. }) => Self {
                state: "on",
                error: None,
            },
            Ok(AutostartState::DisabledByUser) => Self {
                state: "disabled-by-user",
                error: None,
            },
            Err(e) => Self {
                state: "off",
                error: Some(e.clone()),
            },
        }
    }
}

/// The current state without changing anything.
pub fn status(backend: &dyn AutostartBackend) -> AutostartStatus {
    AutostartStatus::from_state(&backend.state())
}

/// Makes the entry match `wanted` (and point at the current executable). An entry the user
/// disabled in Windows is left alone.
pub fn reconcile(wanted: bool, backend: &dyn AutostartBackend) -> AutostartStatus {
    let current = backend.state();
    let change = match &current {
        Ok(AutostartState::DisabledByUser) | Err(_) => None,
        Ok(AutostartState::Off) => wanted.then_some(true),
        Ok(AutostartState::On { command }) => {
            if !wanted {
                Some(false)
            } else if *command != backend.expected_command() {
                // Scry moved (new install folder): point the entry at the new path.
                Some(true)
            } else {
                None
            }
        }
    };
    match change {
        None => AutostartStatus::from_state(&current),
        Some(enabled) => match backend.set(enabled) {
            Ok(()) => status(backend),
            Err(e) => {
                tracing::warn!(error = %e, "cannot update autostart");
                AutostartStatus {
                    error: Some(e),
                    ..AutostartStatus::from_state(&current)
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;

    #[derive(Debug)]
    struct Fake {
        state: Mutex<AutostartState>,
        fail: bool,
        writes: Mutex<Vec<bool>>,
    }

    impl Fake {
        fn new(state: AutostartState) -> Self {
            Self {
                state: Mutex::new(state),
                fail: false,
                writes: Mutex::new(Vec::new()),
            }
        }
    }

    impl AutostartBackend for Fake {
        fn state(&self) -> Result<AutostartState, String> {
            Ok(self.state.lock().clone())
        }

        fn set(&self, enabled: bool) -> Result<(), String> {
            self.writes.lock().push(enabled);
            if self.fail {
                return Err("access denied".into());
            }
            *self.state.lock() = if enabled {
                AutostartState::On {
                    command: self.expected_command(),
                }
            } else {
                AutostartState::Off
            };
            Ok(())
        }

        fn expected_command(&self) -> String {
            "\"C:\\Scry\\scry.exe\" --autostart".into()
        }
    }

    fn on(command: &str) -> AutostartState {
        AutostartState::On {
            command: command.into(),
        }
    }

    #[test]
    fn follows_the_configuration() {
        let b = Fake::new(AutostartState::Off);
        assert_eq!(reconcile(true, &b).state, "on");
        assert_eq!(reconcile(true, &b).state, "on");
        assert_eq!(*b.writes.lock(), [true], "no write when nothing changes");
        assert_eq!(reconcile(false, &b).state, "off");
        assert_eq!(*b.writes.lock(), [true, false]);
        assert_eq!(reconcile(false, &b).state, "off");
        assert_eq!(b.writes.lock().len(), 2);
    }

    #[test]
    fn updates_a_moved_executable() {
        let b = Fake::new(on("\"D:\\old\\scry.exe\" --autostart"));
        assert_eq!(reconcile(true, &b).state, "on");
        assert_eq!(*b.writes.lock(), [true]);
        assert_eq!(*b.state.lock(), on("\"C:\\Scry\\scry.exe\" --autostart"));
    }

    #[test]
    fn respects_the_choice_made_in_windows() {
        let b = Fake::new(AutostartState::DisabledByUser);
        assert_eq!(reconcile(true, &b).state, "disabled-by-user");
        assert_eq!(reconcile(false, &b).state, "disabled-by-user");
        assert!(b.writes.lock().is_empty());
    }

    #[test]
    fn reports_failures() {
        let mut b = Fake::new(AutostartState::Off);
        b.fail = true;
        let s = reconcile(true, &b);
        assert_eq!(s.state, "off");
        assert_eq!(s.error.as_deref(), Some("access denied"));
    }
}
