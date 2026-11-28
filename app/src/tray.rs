//! The notification area icon and its menu.

use std::sync::Arc;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::commands_app::{AppCommand, run_app_command};
use crate::launcher::{self, ShowReason};
use crate::state::AppState;

const TRAY_ID: &str = "main";

/// Menu texts: (id, German, English).
pub const ENTRIES: [(&str, &str, &str); 4] = [
    ("open", "Scry öffnen", "Open Scry"),
    ("settings", "Einstellungen …", "Settings…"),
    ("reload", "Konfiguration neu laden", "Reload configuration"),
    ("quit", "Beenden", "Quit"),
];

/// What a menu entry does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAction {
    Show,
    /// A command that only hands work to the main thread (opening a window, quitting).
    Run(AppCommand),
    /// A command that waits for files, the registry or the hotkey thread.
    RunInBackground(AppCommand),
}

/// Id of the entry *Install update x.y.z…*, shown while an update is offered.
pub const UPDATE_ENTRY: &str = "update";

pub fn menu_action(id: &str) -> Option<MenuAction> {
    Some(match id {
        "open" => MenuAction::Show,
        UPDATE_ENTRY => MenuAction::Run(AppCommand::Settings(Some(
            crate::updates::CONFIRM_SECTION.to_owned(),
        ))),
        "settings" => MenuAction::Run(AppCommand::Settings(None)),
        "reload" => MenuAction::RunInBackground(AppCommand::Reload),
        "quit" => MenuAction::Run(AppCommand::Quit),
        _ => return None,
    })
}

/// The label of a menu entry in `language`.
pub fn label(id: &str, language: &str) -> Option<&'static str> {
    ENTRIES
        .iter()
        .find(|(i, _, _)| *i == id)
        .map(|(_, de, en)| if language == "de" { *de } else { *en })
}

/// The label of the update entry for `version` in `language`: installing it, or, for a copy
/// that cannot install it itself (`installable` false), the way to the release page.
pub fn update_label(version: &str, language: &str, installable: bool) -> String {
    match (language == "de", installable) {
        (true, true) => format!("Update {version} installieren …"),
        (true, false) => format!("Update {version} auf der Release-Seite …"),
        (false, true) => format!("Install update {version}…"),
        (false, false) => format!("Update {version} on the release page…"),
    }
}

/// Whether this copy installs updates itself (see [`crate::updates::can_install`]).
fn installable(app: &AppHandle) -> bool {
    let state = app.state::<Arc<AppState>>();
    state
        .updater
        .get()
        .is_none_or(|u| crate::updates::can_install(&u.status()))
}

/// The tooltip: "Scry", with the version offered.
pub fn tooltip(update: Option<&str>, language: &str) -> String {
    match update {
        Some(v) if language == "de" => format!("Scry – Update {v} verfügbar"),
        Some(v) => format!("Scry – update {v} available"),
        None => "Scry".to_owned(),
    }
}

fn menu(app: &AppHandle, language: &str, update: Option<&str>) -> tauri::Result<Menu<Wry>> {
    let item = |id: &str| {
        MenuItem::with_id(
            app,
            id,
            label(id, language).unwrap_or(id),
            true,
            None::<&str>,
        )
    };
    let menu = Menu::with_items(
        app,
        &[
            &item("open")?,
            &item("settings")?,
            &item("reload")?,
            &PredefinedMenuItem::separator(app)?,
            &item("quit")?,
        ],
    )?;
    if let Some(version) = update {
        let entry = MenuItem::with_id(
            app,
            UPDATE_ENTRY,
            update_label(version, language, installable(app)),
            true,
            None::<&str>,
        )?;
        menu.insert(&entry, 2)?;
    }
    Ok(menu)
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<Arc<AppState>>();
    let language = crate::appearance::ui_state(&state).language;
    *state.tray_language.lock() = language;
    let update = state.update_available.lock().clone();

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tooltip(update.as_deref(), language))
        .menu(&menu(app, language, update.as_deref())?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match menu_action(event.id().as_ref()) {
            Some(MenuAction::Show) => show(app),
            Some(MenuAction::Run(cmd)) => {
                if let Err(e) = run_app_command(app, cmd) {
                    tracing::error!(error = %e, "tray command failed");
                }
            }
            Some(MenuAction::RunInBackground(cmd)) => {
                // Menu events arrive on the main thread; files, registry and hotkey registration
                // must not freeze the windows meanwhile.
                let handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Err(e) = run_app_command(&handle, cmd) {
                        tracing::error!(error = %e, "tray command failed");
                    }
                });
            }
            None => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Labels the menu in `language` if it is not already. Call on the main thread.
pub fn relabel(app: &AppHandle, language: &'static str) {
    let state = app.state::<Arc<AppState>>();
    let mut current = state.tray_language.lock();
    if *current == language {
        return;
    }
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let update = state.update_available.lock().clone();
    let _ = tray.set_tooltip(Some(tooltip(update.as_deref(), language)));
    match menu(app, language, update.as_deref()) {
        Ok(m) => {
            if tray.set_menu(Some(m)).is_ok() {
                *current = language;
            }
        }
        Err(e) => tracing::warn!(error = %e, "cannot relabel the tray menu"),
    }
}

/// Builds menu and tooltip again (the update offered changed). Call on the main thread.
pub fn refresh(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let language = crate::appearance::ui_state(&state).language;
    // `relabel` rebuilds only when the language changed: forget the one in use.
    *state.tray_language.lock() = "";
    relabel(app, language);
}

fn show(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || launcher::show(&handle, ShowReason::Explicit, None));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_in_both_languages() {
        assert_eq!(label("quit", "de"), Some("Beenden"));
        assert_eq!(label("quit", "en"), Some("Quit"));
        assert_eq!(label("nope", "en"), None);
        for (id, de, en) in ENTRIES {
            assert!(!de.is_empty() && !en.is_empty(), "{id}");
        }
    }

    #[test]
    fn every_entry_has_an_action_and_reloading_leaves_the_main_thread() {
        for (id, _, _) in ENTRIES {
            assert!(menu_action(id).is_some(), "{id}");
        }
        assert_eq!(
            menu_action("reload"),
            Some(MenuAction::RunInBackground(AppCommand::Reload))
        );
        assert_eq!(menu_action("nope"), None);
        assert_eq!(
            menu_action(UPDATE_ENTRY),
            Some(MenuAction::Run(AppCommand::Settings(Some(
                "updates:confirm".to_owned()
            ))))
        );
    }

    #[test]
    fn the_update_offered_shows_in_menu_and_tooltip() {
        assert_eq!(
            update_label("0.2.0", "de", true),
            "Update 0.2.0 installieren …"
        );
        assert_eq!(update_label("0.2.0", "en", true), "Install update 0.2.0…");
        // A copy that cannot install it shows the way to the release page instead.
        assert_eq!(
            update_label("0.2.0", "de", false),
            "Update 0.2.0 auf der Release-Seite …"
        );
        assert_eq!(
            update_label("0.2.0", "en", false),
            "Update 0.2.0 on the release page…"
        );
        assert_eq!(tooltip(None, "de"), "Scry");
        assert_eq!(
            tooltip(Some("0.2.0"), "de"),
            "Scry – Update 0.2.0 verfügbar"
        );
        assert_eq!(
            tooltip(Some("0.2.0"), "en"),
            "Scry – update 0.2.0 available"
        );
    }
}
