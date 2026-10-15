//! Application-level commands shared by the tray, the built-in provider and the user interface.

use std::sync::Arc;

use scry_core::ActionOutcome;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::state::AppState;
use crate::{launcher, reload};

/// Something the application does on behalf of the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppCommand {
    /// Open the settings window, optionally at a section (`audit`, `secrets`, …).
    Settings(Option<String>),
    Reload,
    ClearHistory,
    Quit,
}

pub const SETTINGS_LABEL: &str = "settings";

/// Runs an application command. Window operations are moved to the main thread.
pub fn run_app_command(app: &AppHandle, cmd: AppCommand) -> Result<ActionOutcome, String> {
    let state = app.state::<Arc<AppState>>().inner().clone();
    match cmd {
        AppCommand::Settings(section) => {
            let handle = app.clone();
            app.run_on_main_thread(move || {
                if let Err(e) = open_settings(&handle, section.as_deref()) {
                    tracing::error!(error = %e, "cannot open the settings window");
                }
            })
            .map_err(|e| e.to_string())?;
            Ok(ActionOutcome::closed())
        }
        AppCommand::Reload => {
            let loaded =
                scry_config::load_file(&state.paths.config_file()).map_err(|e| e.to_string())?;
            let message = if loaded.fatal {
                "The configuration file is invalid; the previous settings stay active".to_owned()
            } else {
                format!(
                    "Configuration reloaded ({} notes)",
                    loaded.diagnostics.len()
                )
            };
            if !loaded.fatal {
                reload::apply(app, &state, loaded);
            }
            Ok(ActionOutcome::message(message))
        }
        AppCommand::ClearHistory => {
            if let Some(h) = &state.history {
                h.clear().map_err(|e| e.to_string())?;
            }
            Ok(ActionOutcome::message("History cleared"))
        }
        AppCommand::Quit => {
            state
                .quitting
                .store(true, std::sync::atomic::Ordering::SeqCst);
            app.exit(0);
            Ok(ActionOutcome::closed())
        }
    }
}

/// Opens (or focuses) the settings window. Call on the main thread.
pub fn open_settings(app: &AppHandle, section: Option<&str>) -> Result<(), String> {
    launcher::hide(app);
    if let Some(w) = app.get_webview_window(SETTINGS_LABEL) {
        if let Some(s) = section {
            let _ = tauri::Emitter::emit(&w, "settings-section", s);
        }
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let url = match section {
        Some(s) => format!("settings.html#{s}"),
        None => "settings.html".to_owned(),
    };
    let state = app.state::<Arc<AppState>>();
    let ui = crate::appearance::ui_state(&state);
    let title = if ui.language == "de" {
        "Scry – Einstellungen"
    } else {
        "Scry – Settings"
    };
    let w = WebviewWindowBuilder::new(app, SETTINGS_LABEL, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(1000.0, 720.0)
        .min_inner_size(760.0, 520.0)
        .transparent(true)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    launcher::style(&w, ui.backdrop, ui.theme == "dark");
    let _ = w.show();
    let _ = w.set_focus();
    Ok(())
}
