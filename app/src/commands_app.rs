//! Application-level commands shared by the tray, the built-in provider and the user interface.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use scry_core::ActionOutcome;
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder,
};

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

/// Title of the settings window in `language`.
pub fn settings_title(language: &str) -> String {
    tr(language, "Scry – Einstellungen", "Scry – Settings")
}

/// Payload of `settings-close-requested`: the window asks about unsaved changes before it
/// closes, or before Scry quits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CloseRequest {
    pub quit: bool,
}

/// What "Quit" does first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuitStep {
    /// Quit now.
    Exit,
    /// The settings window has unsaved changes: show it and ask (save, discard, cancel); it quits
    /// through `settings_close` once the user decided.
    AskFirst,
}

pub fn quit_step(settings_dirty: bool, settings_open: bool) -> QuitStep {
    if settings_dirty && settings_open {
        QuitStep::AskFirst
    } else {
        QuitStep::Exit
    }
}

/// Ends Scry.
pub fn quit(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    state.quitting.store(true, Ordering::SeqCst);
    app.exit(0);
}

/// "Quit", asking first if the settings have unsaved changes. Call on the main thread.
fn quit_or_ask(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>().inner().clone();
    let window = app.get_webview_window(SETTINGS_LABEL);
    let step = quit_step(
        state.settings_dirty.load(Ordering::SeqCst),
        window.is_some(),
    );
    match (step, window) {
        (QuitStep::AskFirst, Some(w)) => {
            launcher::hide(app);
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            let _ = w.emit("settings-close-requested", CloseRequest { quit: true });
        }
        _ => quit(app),
    }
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
            // Off the main thread: on Windows, building a web view inside an event handler of
            // the main thread deadlocks it (the window never appears and Scry stops answering).
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(e) = open_settings(&handle, section.as_deref()) {
                    tracing::error!(error = %e, "cannot open the settings window");
                }
            });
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
            let handle = app.clone();
            if app
                .run_on_main_thread(move || quit_or_ask(&handle))
                .is_err()
            {
                // No event loop to ask in any more.
                quit(app);
            }
            Ok(ActionOutcome::closed())
        }
    }
}

/// Opens (or focuses) the settings window, centred on the monitor the launcher would use. Call
/// it **off** the main thread: Tauri hands the window operations to the main thread and waits,
/// which deadlocks when the caller is the main thread's own event handler. One call at a time,
/// so two quick requests open one window.
pub fn open_settings(app: &AppHandle, section: Option<&str>) -> Result<(), String> {
    static OPENING: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    let _one = OPENING.lock();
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
    let w = WebviewWindowBuilder::new(app, SETTINGS_LABEL, WebviewUrl::App(url.into()))
        .title(settings_title(ui.language))
        .inner_size(SETTINGS_SIZE.0, SETTINGS_SIZE.1)
        .min_inner_size(760.0, 520.0)
        // Own title strip as in Castellan (window buttons in the page, the sidebar head and the
        // strip move the window); Windows keeps the shadow and the resize edges.
        .decorations(false)
        .shadow(true)
        .transparent(true)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    state.settings_dirty.store(false, Ordering::SeqCst);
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

    #[test]
    fn the_settings_title_follows_the_language() {
        assert_eq!(settings_title("de"), "Scry – Einstellungen");
        assert_eq!(settings_title("en"), "Scry – Settings");
    }

    #[test]
    fn quitting_asks_about_unsaved_settings_first() {
        assert_eq!(quit_step(true, true), QuitStep::AskFirst);
        assert_eq!(quit_step(false, true), QuitStep::Exit);
        // The flag of a window that no longer exists cannot be answered.
        assert_eq!(quit_step(true, false), QuitStep::Exit);
        assert_eq!(
            serde_json::to_value(CloseRequest { quit: true }).unwrap(),
            serde_json::json!({"quit": true})
        );
    }
}
