//! Application state shared by commands, the tray, the hotkey thread and the config watcher.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use parking_lot::{Mutex, RwLock};
use scry_common::Paths;
use scry_config::{Backdrop, Config, ConfigWatcher, Diagnostic};
use scry_core::{Engine, History, ProviderSummary};
use scry_secrets::{CredentialStore, Secrets};
use scry_win::hotkey::HotkeyManager;
use scry_win::theme::AppearanceWatcher;

use crate::appearance::HotkeyProblem;
use crate::autostart::{AutostartBackend, AutostartStatus};

/// Id of the launcher hotkey registration.
pub const HOTKEY_LAUNCHER: i32 = 1;

/// Everything the application keeps while it runs.
pub struct AppState {
    pub paths: Paths,
    pub config: RwLock<Arc<Config>>,
    pub diagnostics: RwLock<Vec<Diagnostic>>,
    /// Revision of the file text that is active (see `scry_config::edit::revision`).
    pub revision: RwLock<Option<String>>,
    /// Serialises reloads, so they apply in the order they read the file.
    pub reload_lock: Mutex<()>,
    pub engine: Engine,
    pub platform: Arc<dyn scry_core::Platform>,
    pub store: Arc<dyn CredentialStore>,
    pub secrets: RwLock<Secrets>,
    pub history: Option<Arc<History>>,
    pub hotkeys: Mutex<Option<HotkeyManager>>,
    /// Why the hotkey could not be registered, shown in the launcher and the settings.
    pub hotkey_error: RwLock<Option<HotkeyProblem>>,
    pub autostart: Arc<dyn AutostartBackend>,
    pub autostart_status: RwLock<AutostartStatus>,
    /// Effective provider settings, for the help provider and the settings window.
    pub providers: Arc<RwLock<Vec<ProviderSummary>>>,
    pub last_hidden: Mutex<Option<Instant>>,
    /// The launcher received the focus since it was last shown (only then does losing it hide
    /// the window: a launcher that never got the focus would vanish at once).
    pub launcher_focused: AtomicBool,
    /// When the launcher was last shown; focus changes right after showing are transient.
    pub shown_at: Mutex<Option<Instant>>,
    /// Top edge (physical pixels) the launcher was placed at when shown; it moves up only while
    /// its content would reach below the work area.
    pub launcher_top: Mutex<Option<i32>>,
    pub watcher: Mutex<Option<ConfigWatcher>>,
    pub appearance_watcher: Mutex<Option<AppearanceWatcher>>,
    /// The settings window has unsaved changes (it asks before closing).
    pub settings_dirty: AtomicBool,
    /// The backdrop Windows refused when it was last tried; while it is configured, the windows
    /// draw an opaque background (see `appearance::effective_backdrop`).
    pub refused_backdrop: Mutex<Option<Backdrop>>,
    /// Windows build number, for the backdrops it supports.
    pub windows_build: Option<u32>,
    /// Texts copied through Scry, for "recently copied".
    pub copies: Arc<scry_local::CopyLog>,
    /// Polls the homelab systems.
    pub status: Arc<scry_status::Hub>,
    /// Integration instances that could not be set up; shown as diagnostics.
    pub integration_failures: RwLock<Vec<scry_integrations::SetupFailure>>,
    /// Local sources with a background index, kept across reloads.
    pub local_sources: Mutex<crate::sources::LocalSources>,
    /// Renders shell icons for the `scry-icon` protocol (absent if its thread did not start).
    pub icons: Option<Arc<scry_win::icons::IconService>>,
    /// Web icons of services, fetched by the backend for the `scry-icon` protocol.
    pub remote_icons: crate::remote_icons::RemoteIcons,
    /// The language the tray menu is labelled in.
    pub tray_language: Mutex<&'static str>,
    /// The user chose "Quit"; window events must not keep the process alive.
    pub quitting: AtomicBool,
    /// Questions to Claude Code and Codex, and the conversations (in memory only).
    pub ai: scry_ai::AiHub,
    /// Ends the IPC server when Scry exits.
    pub ipc_shutdown: tokio_util::sync::CancellationToken,
    /// The update task (absent until the setup started it, or if it could not start).
    pub updater: std::sync::OnceLock<scry_update::Handle>,
    /// The version the update task offers (tray entry and tooltip).
    pub update_available: Mutex<Option<String>>,
    /// The last update notification, kept so that a click on it still opens the confirmation.
    pub update_toast: Mutex<Option<scry_win::toast::Toast>>,
    /// Twitch sign-ins waiting for the user to confirm the code, by instance name.
    pub twitch_sign_ins:
        Mutex<std::collections::HashMap<String, Arc<crate::commands::TwitchSignIn>>>,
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

    /// The diagnostics of the active configuration, with the integrations that could not be
    /// set up, the `vault:` references read from Vault itself and the entries the app list for
    /// Castellan leaves out.
    pub fn active_diagnostics(&self) -> Vec<Diagnostic> {
        let mut out = self.diagnostics.read().clone();
        out.extend(
            self.integration_failures
                .read()
                .iter()
                .map(scry_integrations::SetupFailure::diagnostic),
        );
        out.extend(scry_integrations::legacy_vault_diagnostics(&self.secrets()));
        out.extend(scry_integrations::app_list_diagnostics(&self.config()));
        out
    }
}
