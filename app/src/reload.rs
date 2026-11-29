//! Applying a (re)loaded configuration to the running application.
//!
//! There is one way in: [`reload_from_disk`]. The file watcher, saving in the settings window and
//! the "reload" command all read the file under one lock and remember the revision they applied,
//! so the same text is never applied twice and a slower reload cannot overwrite a newer one.

use std::sync::Arc;

use scry_config::{Config, Loaded};
use scry_core::{EngineConfig, Provider};
use scry_secrets::Secrets;
use tauri::{AppHandle, Emitter, Manager};

use crate::appearance::HotkeyProblem;
use crate::builtin::{CommandsProvider, HelpProvider};
use crate::commands_app::{SETTINGS_LABEL, settings_title};
use crate::state::{AppState, HOTKEY_LAUNCHER};
use crate::{appearance, autostart, launcher, tray};

/// Who asked for the reload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The file changed on disk.
    Watcher,
    /// The settings window saved.
    Save,
    /// The user asked for it (`>reload`, tray, settings); applies even an unchanged file.
    Command,
}

/// What a reload did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Applied, with this many diagnostics.
    Applied(usize),
    /// The file has the revision that is already active.
    Unchanged,
    /// The file is not valid TOML; the previous configuration stays active.
    Rejected,
    /// The file could not be read.
    ReadFailed(String),
}

/// Whether a file with `revision` is applied, given the revision that is active.
pub fn should_apply(source: Source, active: Option<&str>, revision: &str) -> bool {
    source == Source::Command || active != Some(revision)
}

/// Reads `scry.toml` and applies it if it differs from the active revision.
pub fn reload_from_disk(app: &AppHandle, state: &Arc<AppState>, source: Source) -> Outcome {
    let _serialised = state.reload_lock.lock();
    let file = state.paths.config_file();
    let text = match scry_config::edit::read(&file) {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!(error = %e, "cannot read the configuration");
            return Outcome::ReadFailed(e.to_string());
        }
    };
    let revision = scry_config::edit::revision(&text);
    if !should_apply(source, state.revision.read().as_deref(), &revision) {
        return Outcome::Unchanged;
    }
    let loaded = scry_config::load_str(&text);
    *state.revision.write() = Some(revision);
    if loaded.fatal {
        tracing::warn!(
            ?source,
            "configuration not applied: the file is not valid TOML"
        );
        *state.diagnostics.write() = loaded.diagnostics;
        let _ = app.emit("config-changed", &appearance::ui_state(state));
        return Outcome::Rejected;
    }
    tracing::info!(?source, "configuration applied");
    if source == Source::Command {
        // Asked for explicitly: look for new vaults and programs as well.
        state.local_sources.lock().forget();
    }
    let count = loaded.diagnostics.len();
    apply(app, state, loaded);
    Outcome::Applied(count)
}

/// Makes `loaded` the active configuration: engine, secrets, providers, hotkey, autostart,
/// windows.
pub fn apply(app: &AppHandle, state: &Arc<AppState>, loaded: Loaded) {
    for d in &loaded.diagnostics {
        tracing::warn!("{d}");
    }
    let config = Arc::new(loaded.config);
    *state.config.write() = config.clone();
    *state.diagnostics.write() = loaded.diagnostics;

    state.engine.set_config(EngineConfig::from(config.as_ref()));
    state.ai.set_settings(scry_ai::Settings::from_config(
        &config.ai,
        &state.paths.data_dir,
    ));
    *state.secrets.write() = Secrets::for_config(state.store.clone(), &config);
    publish_app_list(state, &config);
    if let Some(updater) = state.updater.get() {
        updater.configure(config.update.clone());
    }
    register_providers(app, state);
    register_hotkey(state);
    sync_autostart(state, &config);
    refresh_appearance(app, state);
}

/// Writes the app list of the credentials (`scry.json`) for Castellan if its content changed
/// (see `scry_secrets::app_list`). Runs at start and after every applied reload, both under
/// `reload_lock`; a failure is only logged.
pub fn publish_app_list(state: &AppState, config: &Config) {
    let german = appearance::ui_state(state).language == "de";
    scry_secrets::app_list::publish(Some(&state.paths.credentials_dir), config, german);
}

/// Brings the autostart entry in line with the configuration and remembers the result for the
/// settings window.
pub fn sync_autostart(state: &AppState, config: &Config) {
    let status = autostart::reconcile(config.general.autostart, state.autostart.as_ref());
    *state.autostart_status.write() = status;
}

/// Restyles both windows, then sends them the resolved appearance; the tray menu and the title of
/// the settings window follow the language. Called after a reload and when Windows changes theme,
/// accent or language.
pub fn refresh_appearance(app: &AppHandle, state: &Arc<AppState>) {
    let handle = app.clone();
    let queued = app.run_on_main_thread(move || {
        let state = handle.state::<Arc<AppState>>().inner().clone();
        let ui = appearance::ui_state(&state);
        // Every window is styled; the order is arbitrary, so the result is taken over all of them.
        let mut accepted = true;
        for (_, w) in handle.webview_windows() {
            accepted &= launcher::apply_style(&w, ui.backdrop, ui.theme == "dark");
        }
        launcher::remember_backdrop(&state, ui.backdrop, accepted);
        if let Some(w) = handle.get_webview_window(SETTINGS_LABEL) {
            let _ = w.set_title(&settings_title(ui.language));
        }
        tray::relabel(&handle, ui.language);
        // Resolved again: Windows may just have refused the backdrop, and the windows then need
        // their opaque background.
        let _ = handle.emit("config-changed", &appearance::ui_state(&state));
    });
    if queued.is_err() {
        let _ = app.emit("config-changed", &appearance::ui_state(state));
    }
}

/// Builds the provider list for the current configuration.
pub fn register_providers(app: &AppHandle, state: &Arc<AppState>) {
    let config = state.config();
    let ui = appearance::ui_state(state);
    let handle = app.clone();
    let mut providers: Vec<Arc<dyn Provider>> = vec![
        Arc::new(CommandsProvider::new(
            Box::new(move |cmd| crate::commands_app::run_app_command(&handle, cmd)),
            ui.language,
            &state.paths,
        )),
        Arc::new(HelpProvider::new(state.providers.clone(), ui.language)),
    ];
    let german = ui.language == "de";
    let ctx = scry_integrations::Ctx {
        secrets: state.secrets(),
        german,
    };
    let desktop: Arc<dyn scry_integrations::twitch::Desktop> =
        Arc::new(crate::desktop::AppDesktop::new(state.platform.clone()));
    let built = scry_integrations::build_with(
        &config.integrations,
        &ctx,
        Some(state.status.clone()),
        Some(desktop),
    );
    providers.extend(built.providers);
    providers.push(Arc::new(scry_status::StatusProvider::new(
        (*state.status).clone(),
        german,
    )));
    state.status.set_sources(built.sources);
    *state.integration_failures.write() = built.failed;
    providers.extend(crate::sources::local_providers(
        &state.local_sources,
        &state.copies,
        &state.platform,
        &config,
        ui.language,
    ));
    providers.extend(scry_ai::ai_providers(&config.ai, german));
    state.engine.set_providers(providers, &config.providers);
    *state.providers.write() = state.engine.providers();
}

/// Registers the launcher hotkey (a no-op when it did not change) and records a failure for the
/// user interface. A combination that cannot be registered leaves the previous one working.
pub fn register_hotkey(state: &Arc<AppState>) {
    let hotkey = state.config().general.hotkey;
    let problem = match state.hotkeys.lock().as_ref() {
        Some(manager) => manager
            .register(HOTKEY_LAUNCHER, hotkey)
            .err()
            .map(|e| HotkeyProblem {
                code: e.code(),
                hotkey: hotkey.to_string(),
                detail: e.detail().map(str::to_owned),
            }),
        None => Some(HotkeyProblem {
            code: "unavailable",
            hotkey: hotkey.to_string(),
            detail: None,
        }),
    };
    if let Some(p) = &problem {
        tracing::warn!(%hotkey, code = p.code, "cannot register the hotkey");
    }
    *state.hotkey_error.write() = problem;
}

/// Starts watching the configuration file.
pub fn watch(app: &AppHandle, state: &Arc<AppState>) {
    let handle = app.clone();
    let file = state.paths.config_file();
    // The event's own parse result is not used: the reload reads the file under the reload lock,
    // so it always sees the newest text.
    let watcher = scry_config::watch(
        &file,
        std::time::Duration::from_millis(300),
        move |_event| {
            let state = handle.state::<Arc<AppState>>().inner().clone();
            let _ = reload_from_disk(&handle, &state, Source::Watcher);
        },
    );
    match watcher {
        Ok(w) => *state.watcher.lock() = Some(w),
        Err(e) => tracing::warn!(error = %e, "live reload of the configuration is not available"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_revision_is_applied_once() {
        assert!(should_apply(Source::Watcher, None, "a"));
        assert!(should_apply(Source::Watcher, Some("a"), "b"));
        assert!(!should_apply(Source::Watcher, Some("a"), "a"));
        assert!(!should_apply(Source::Save, Some("a"), "a"));
        // Asking explicitly reloads anyway (detected vaults, Vault tokens, …).
        assert!(should_apply(Source::Command, Some("a"), "a"));
    }
}
