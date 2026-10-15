//! Application state shared by commands, the tray, the hotkey thread and the config watcher.

use std::sync::Arc;
use std::time::Instant;

use parking_lot::{Mutex, RwLock};
use scry_common::Paths;
use scry_config::{Config, ConfigWatcher, Diagnostic};
use scry_core::{Engine, History, ProviderSummary};
use scry_secrets::{CredentialStore, Secrets};
use scry_win::hotkey::HotkeyManager;

/// Id of the launcher hotkey registration.
pub const HOTKEY_LAUNCHER: i32 = 1;

/// Everything the application keeps while it runs.
pub struct AppState {
    pub paths: Paths,
    pub config: RwLock<Arc<Config>>,
    pub diagnostics: RwLock<Vec<Diagnostic>>,
    pub engine: Engine,
    pub platform: Arc<dyn scry_core::Platform>,
    pub store: Arc<dyn CredentialStore>,
    pub secrets: RwLock<Secrets>,
    pub history: Option<Arc<History>>,
    pub hotkeys: Mutex<Option<HotkeyManager>>,
    /// Why the hotkey could not be registered, shown in the launcher and the settings.
    pub hotkey_error: RwLock<Option<String>>,
    /// Effective provider settings, for the help provider and the settings window.
    pub providers: Arc<RwLock<Vec<ProviderSummary>>>,
    pub last_hidden: Mutex<Option<Instant>>,
    /// The launcher received the focus since it was last shown (only then does losing it hide
    /// the window: a launcher that never got the focus would vanish at once).
    pub launcher_focused: std::sync::atomic::AtomicBool,
    /// When the launcher was last shown; focus changes right after showing are transient.
    pub shown_at: Mutex<Option<Instant>>,
    pub watcher: Mutex<Option<ConfigWatcher>>,
    /// The user chose "Quit"; window events must not keep the process alive.
    pub quitting: std::sync::atomic::AtomicBool,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("paths", &self.paths)
            .finish_non_exhaustive()
    }
}

impl AppState {
    pub fn config(&self) -> Arc<Config> {
        self.config.read().clone()
    }

    pub fn secrets(&self) -> Secrets {
        self.secrets.read().clone()
    }
}
