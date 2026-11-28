//! Automatic updates: starts the update task (`scry-update`), shows what it found in the tray
//! (tooltip, menu entry *Install update x.y.z…*, a notification once per version) and answers the
//! settings page *Updates*. The task decides; this module only connects it to the windows.

use std::sync::Arc;

use scry_update::release::is_release_page;
use scry_update::{Problem, Services, UpdateNotice, UpdateStatus};
use tauri::{AppHandle, Manager, State};

use crate::commands_app::{AppCommand, run_app_command};
use crate::errors::CommandError;
use crate::state::AppState;
use crate::{appearance, tray};

/// The settings page with the confirmation of the update offered.
pub const CONFIRM_SECTION: &str = "updates:confirm";
/// The `AppUserModelID` of the installed Scry (`identifier` in `tauri.conf.json`; the MSI's
/// Start menu shortcut carries it, which Windows needs to show a notification).
const APP_ID: &str = "dev.scry.launcher";

/// Scry was started by the installer after an update (`args`, without the program name,
/// carry the marker) and runs elevated: starts it again through the desktop's Explorer with the
/// user's normal rights. `true`: the new start is on its way and this process must end now. On
/// failure Scry keeps running (elevated) and logs a warning; the new start carries no marker, so
/// it never restarts again.
pub fn restarted_as_user(args: impl IntoIterator<Item = String>) -> bool {
    if !scry_update::restart::restart_unelevated(args, scry_update::running_elevated()) {
        return false;
    }
    tracing::info!(
        "Scry runs with administrator rights after the update; starting it again with the user's rights"
    );
    let restarted = std::env::current_exe()
        .map_err(|e| format!("the program is not known: {e}"))
        .and_then(|exe| {
            scry_win::unelevated::start_as_user(&exe, scry_update::restart::RESTARTED_ARGS)
        });
    match restarted {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(error = %e, "Scry could not start itself again with the user's rights and keeps running with administrator rights; scryctl and the Tessera widget do not reach it, and it installs no updates, until it is started normally");
            false
        }
    }
}

/// Whether the updater can install an update itself (installed with the MSI, not elevated);
/// otherwise the release page is offered.
pub fn can_install(status: &UpdateStatus) -> bool {
    status.installable && !status.elevated
}

/// Starts the update task. Call after the tray was created.
pub fn start(app: &AppHandle, state: &Arc<AppState>) {
    let version = env!("CARGO_PKG_VERSION");
    let http = match scry_update::GithubHttp::new(version) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!(error = %e, "updates are not available");
            return;
        }
    };
    let services = Services {
        http: Arc::new(http),
        clock: Arc::new(scry_update::SystemClock),
        system: scry_update::platform_system(),
        token: Arc::new(scry_update::CredentialToken::new(state.store.clone())),
    };
    let handle = app.clone();
    let updater = scry_update::spawn(
        tauri::async_runtime::handle().inner(),
        services,
        scry_update::Paths::in_data_dir(&state.paths.data_dir),
        state.config().update.clone(),
        version,
        Box::new(move |notice| on_notice(&handle, &notice)),
    );
    if state.updater.set(updater).is_err() {
        tracing::warn!("the updater was started twice");
    }
}

/// What the task found: the tray follows, and a version found for the first time is announced.
fn on_notice(app: &AppHandle, notice: &UpdateNotice) {
    let state = app.state::<Arc<AppState>>().inner().clone();
    *state.update_available.lock() = notice.available.clone();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || tray::refresh(&handle));
    if notice.announce
        && let Some(version) = &notice.available
    {
        announce(app, &state, version);
    }
}

/// The notification's texts: title and line.
pub fn notification_text(language: &str, version: &str, installable: bool) -> (String, String) {
    if language == "de" {
        (
            format!("Scry {version} ist verfügbar"),
            if installable {
                "Klicken, um die Änderungen zu lesen und das Update zu installieren.".to_owned()
            } else {
                "Klicken, um die Änderungen und die Release-Seite zu sehen.".to_owned()
            },
        )
    } else {
        (
            format!("Scry {version} is available"),
            if installable {
                "Click to read what changed and install the update.".to_owned()
            } else {
                "Click to see what changed and the release page.".to_owned()
            },
        )
    }
}

/// Shows the notification; a click opens the confirmation in the settings window.
fn announce(app: &AppHandle, state: &Arc<AppState>, version: &str) {
    let language = appearance::ui_state(state).language;
    let installable = state
        .updater
        .get()
        .is_some_and(|u| can_install(&u.status()));
    let (title, text) = notification_text(language, version, installable);
    let handle = app.clone();
    let shown = scry_win::toast::show(APP_ID, &title, &text, move || {
        if let Err(e) = run_app_command(
            &handle,
            AppCommand::Settings(Some(CONFIRM_SECTION.to_owned())),
        ) {
            tracing::warn!(error = %e, "cannot open the update confirmation");
        }
    });
    match shown {
        Ok(toast) => *state.update_toast.lock() = Some(toast),
        // A copy without the installer has no Start menu entry Windows could name; the tray
        // shows the update anyway.
        Err(e) => tracing::debug!(error = %e, "the update notification was not shown"),
    }
}

fn updater(state: &AppState) -> Result<&scry_update::Handle, Problem> {
    state
        .updater
        .get()
        .ok_or_else(|| Problem::new("not-running", "the updater is not running"))
}

/// The updater's status for the settings page.
#[tauri::command]
pub fn update_status(state: State<'_, Arc<AppState>>) -> Result<UpdateStatus, Problem> {
    Ok(updater(&state)?.status())
}

/// Looks for a new version now.
#[tauri::command]
pub fn update_check(state: State<'_, Arc<AppState>>) -> Result<(), Problem> {
    updater(&state)?.check()
}

/// Installs `version`, which the user confirmed in the settings window.
#[tauri::command]
pub fn update_install(state: State<'_, Arc<AppState>>, version: String) -> Result<(), Problem> {
    updater(&state)?.install(&version)
}

/// Opens a release page of Scry in the browser.
#[tauri::command(async)]
pub fn update_open_page(state: State<'_, Arc<AppState>>, url: String) -> Result<(), CommandError> {
    if !is_release_page(&url) {
        return Err(CommandError::new(
            "invalid-url",
            "only pages of Scry's releases on GitHub are opened here",
        ));
    }
    Ok(scry_core::Platform::open(state.platform.as_ref(), &url)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_release_pages_are_opened() {
        assert!(is_release_page(scry_update::release::RELEASES_PAGE));
        assert!(is_release_page(
            "https://github.com/axelcypher/scry-toolbar/releases/tag/v0.2.0"
        ));
        assert!(!is_release_page("https://evil.example/"));
        assert!(!is_release_page("file:///C:/Windows/System32/cmd.exe"));
        assert!(!is_release_page(
            "https://github.com/axelcypher/scry-toolbar/releases/tag/v1 \"x"
        ));
    }

    #[test]
    fn the_notification_says_what_a_click_does() {
        let (title, text) = notification_text("de", "0.2.0", true);
        assert_eq!(title, "Scry 0.2.0 ist verfügbar");
        assert!(text.contains("installieren"));
        assert!(
            notification_text("en", "0.2.0", false)
                .1
                .contains("release page")
        );
    }

    #[test]
    fn the_restart_after_an_update_is_quiet() {
        // Scry started again with the user's rights runs in the tray, as at sign-in.
        assert_eq!(
            scry_update::restart::RESTARTED_ARGS,
            scry_win::autostart::AUTOSTART_ARG
        );
        assert_ne!(
            scry_update::restart::AFTER_UPDATE_ARG,
            scry_win::autostart::AUTOSTART_ARG
        );
    }

    #[test]
    fn only_an_installed_unelevated_copy_installs() {
        let status = |installable, elevated| UpdateStatus {
            installable,
            elevated,
            ..UpdateStatus::default()
        };
        assert!(can_install(&status(true, false)));
        assert!(!can_install(&status(false, false)));
        assert!(!can_install(&status(true, true)));
    }
}
