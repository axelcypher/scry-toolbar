//! The notification area icon and its menu.

use std::sync::Arc;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::commands_app::{AppCommand, run_app_command};
use crate::launcher::{self, ShowReason};
use crate::state::AppState;

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<Arc<AppState>>();
    let de = crate::appearance::ui_state(&state).language == "de";
    let t = |de_text: &str, en_text: &str| {
        if de {
            de_text.to_owned()
        } else {
            en_text.to_owned()
        }
    };

    let open = MenuItem::with_id(
        app,
        "open",
        t("Scry öffnen", "Open Scry"),
        true,
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(
        app,
        "settings",
        t("Einstellungen …", "Settings…"),
        true,
        None::<&str>,
    )?;
    let reload = MenuItem::with_id(
        app,
        "reload",
        t("Konfiguration neu laden", "Reload configuration"),
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", t("Beenden", "Quit"), true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &settings,
            &reload,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Scry")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let cmd = match event.id().as_ref() {
                "open" => {
                    show(app);
                    return;
                }
                "settings" => AppCommand::Settings(None),
                "reload" => AppCommand::Reload,
                "quit" => AppCommand::Quit,
                _ => return,
            };
            if let Err(e) = run_app_command(app, cmd) {
                tracing::error!(error = %e, "tray command failed");
            }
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

fn show(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || launcher::show(&handle, ShowReason::Explicit, None));
}
