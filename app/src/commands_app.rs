//! Application-level commands shared by the tray, the built-in provider and the user interface.

use std::sync::Arc;

use scry_core::ActionOutcome;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

use crate::reload::{self, Outcome, Source};
use crate::state::AppState;
use crate::{appearance, launcher};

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
/// Size of a new settings window (logical pixels).
const SETTINGS_SIZE: (f64, f64) = (1000.0, 720.0);

fn tr(language: &str, de: &str, en: &str) -> String {
    if language == "de" { de } else { en }.to_owned()
}

/// The message after a reload, in the user's language.
pub fn reload_message(language: &str, outcome: &Outcome) -> String {
    match outcome {
        Outcome::Applied(0) | Outcome::Unchanged => tr(
            language,
            "Konfiguration neu geladen",
            "Configuration reloaded",
        ),
        Outcome::Applied(n) => {
            if language == "de" {
                format!("Konfiguration neu geladen ({n} Hinweise)")
            } else {
                format!("Configuration reloaded ({n} notes)")
            }
        }
        Outcome::Rejected => tr(
            language,
            "Die Konfigurationsdatei ist ungültig; die bisherigen Einstellungen bleiben aktiv",
            "The configuration file is invalid; the previous settings stay active",
        ),
        Outcome::ReadFailed(e) => {
            if language == "de" {
                format!("Die Konfigurationsdatei kann nicht gelesen werden: {e}")
            } else {
                format!("The configuration file cannot be read: {e}")
            }
        }
    }
}

/// Runs an application command. Window operations are moved to the main thread.
pub fn run_app_command(app: &AppHandle, cmd: AppCommand) -> Result<ActionOutcome, String> {
    let state = app.state::<Arc<AppState>>().inner().clone();
    let language = appearance::ui_state(&state).language;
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
            let outcome = reload::reload_from_disk(app, &state, Source::Command);
            // The language may have changed with the reload.
            let language = appearance::ui_state(&state).language;
            Ok(ActionOutcome::message(reload_message(language, &outcome)))
        }
        AppCommand::ClearHistory => {
            if let Some(h) = &state.history {
                h.clear().map_err(|e| e.to_string())?;
            }
            state.copies.clear();
            Ok(ActionOutcome::message(tr(
                language,
                "Verlauf gelöscht",
                "History cleared",
            )))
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

/// Opens (or focuses) the settings window, centred on the monitor the launcher would use. Call
/// on the main thread.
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
    let ui = appearance::ui_state(&state);
    let title = tr(ui.language, "Scry – Einstellungen", "Scry – Settings");
    let w = WebviewWindowBuilder::new(app, SETTINGS_LABEL, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(SETTINGS_SIZE.0, SETTINGS_SIZE.1)
        .min_inner_size(760.0, 520.0)
        .transparent(true)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    state
        .settings_dirty
        .store(false, std::sync::atomic::Ordering::SeqCst);
    if let Some(monitor) = scry_win::monitor::choose(state.config().general.position, None) {
        // Physical pixels of the target monitor, as for the launcher.
        #[allow(clippy::cast_possible_truncation)]
        let (pw, ph) = (
            (SETTINGS_SIZE.0 * monitor.scale).round() as i32,
            (SETTINGS_SIZE.1 * monitor.scale).round() as i32,
        );
        let x = monitor.work.left + (monitor.work.width() - pw).max(0) / 2;
        let y = monitor.work.top + (monitor.work.height() - ph).max(0) / 2;
        let _ = w.set_size(LogicalSize::new(SETTINGS_SIZE.0, SETTINGS_SIZE.1));
        let _ = w.set_position(PhysicalPosition::new(x, y));
        tracing::debug!(
            x,
            y,
            work = ?monitor.work,
            scale = monitor.scale,
            size = ?w.outer_size().ok(),
            position = ?w.outer_position().ok(),
            "settings window placed"
        );
    }
    launcher::style(&state, &w, ui.backdrop, ui.theme == "dark");
    let _ = w.show();
    let _ = w.set_focus();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_messages_are_translated() {
        assert_eq!(
            reload_message("de", &Outcome::Applied(0)),
            "Konfiguration neu geladen"
        );
        assert_eq!(
            reload_message("en", &Outcome::Applied(2)),
            "Configuration reloaded (2 notes)"
        );
        assert!(reload_message("de", &Outcome::Rejected).contains("ungültig"));
        assert!(reload_message("en", &Outcome::ReadFailed("denied".into())).ends_with("denied"));
    }
}
