//! Applying a (re)loaded configuration to the running application.

use std::sync::Arc;

use scry_config::Loaded;
use scry_core::{EngineConfig, Provider};
use scry_secrets::Secrets;
use tauri::{AppHandle, Emitter, Manager};

use crate::builtin::{CommandsProvider, HelpProvider};
use crate::state::{AppState, HOTKEY_LAUNCHER};
use crate::{appearance, launcher};

/// Makes `loaded` the active configuration: engine, secrets, providers, hotkey, windows.
pub fn apply(app: &AppHandle, state: &Arc<AppState>, loaded: Loaded) {
    for d in &loaded.diagnostics {
        tracing::warn!("{d}");
    }
    let config = Arc::new(loaded.config);
    *state.config.write() = config.clone();
    *state.diagnostics.write() = loaded.diagnostics;

    state.engine.set_config(EngineConfig::from(config.as_ref()));
    *state.secrets.write() = Secrets::new(state.store.clone(), config.vault.as_ref());
    register_providers(app, state);
    register_hotkey(state);

    let ui = appearance::ui_state(state);
    let handle = app.clone();
    let ui_for_windows = ui.clone();
    let _ = app.run_on_main_thread(move || {
        for (_, w) in handle.webview_windows() {
            launcher::style(&w, ui_for_windows.backdrop, ui_for_windows.theme == "dark");
        }
    });
    let _ = app.emit("config-changed", &ui);
}

/// Builds the provider list for the current configuration.
pub fn register_providers(app: &AppHandle, state: &Arc<AppState>) {
    let config = state.config();
    let ui = appearance::ui_state(state);
    let providers: Vec<Arc<dyn Provider>> = vec![
        Arc::new(CommandsProvider::new(
            app.clone(),
            ui.language,
            &state.paths,
        )),
        Arc::new(HelpProvider::new(state.providers.clone(), ui.language)),
    ];
    state.engine.set_providers(providers, &config.providers);
    *state.providers.write() = state.engine.providers();
}

/// (Re-)registers the launcher hotkey and records a failure for the user interface.
pub fn register_hotkey(state: &Arc<AppState>) {
    let hotkey = state.config().general.hotkey;
    let error = match state.hotkeys.lock().as_ref() {
        Some(manager) => manager
            .register(HOTKEY_LAUNCHER, hotkey)
            .err()
            .map(|e| e.to_string()),
        None => Some("the hotkey service is not running".to_owned()),
    };
    if let Some(e) = &error {
        tracing::warn!(%hotkey, error = %e, "cannot register the hotkey");
    }
    *state.hotkey_error.write() = error;
}

/// Starts watching the configuration file.
pub fn watch(app: &AppHandle, state: &Arc<AppState>) {
    let handle = app.clone();
    let file = state.paths.config_file();
    let watcher = scry_config::watch(&file, std::time::Duration::from_millis(300), move |event| {
        let state = handle.state::<Arc<AppState>>().inner().clone();
        match event {
            scry_config::ReloadEvent::Loaded(loaded) => {
                tracing::info!("configuration reloaded");
                apply(&handle, &state, *loaded);
            }
            scry_config::ReloadEvent::Rejected(loaded) => {
                tracing::warn!("configuration not applied: the file is not valid TOML");
                *state.diagnostics.write() = loaded.diagnostics;
                let _ = handle.emit("config-changed", &appearance::ui_state(&state));
            }
            scry_config::ReloadEvent::ReadFailed(e) => {
                tracing::warn!(error = %e, "cannot read the configuration")
            }
        }
    });
    match watcher {
        Ok(w) => *state.watcher.lock() = Some(w),
        Err(e) => tracing::warn!(error = %e, "live reload of the configuration is not available"),
    }
}
