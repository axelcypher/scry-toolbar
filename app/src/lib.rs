//! The Scry application: Tauri shell around the engine.

mod appearance;
mod autostart;
mod builtin;
mod commands;
mod commands_app;
mod desktop;
mod errors;
mod icons;
mod ipc;
mod launcher;
mod navigation;
mod reload;
mod remote_icons;
mod sources;
mod state;
mod status;
mod tray;
mod updates;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use parking_lot::{Mutex, RwLock};
use scry_common::Paths;
use scry_common::logging::{LogOptions, init as init_logging};
use scry_core::{Engine, EngineConfig, History, Platform};
use scry_secrets::Secrets;
use tauri::{Manager, RunEvent, WindowEvent};

use crate::launcher::ShowReason;
use crate::state::{AppState, HOTKEY_LAUNCHER};

/// Keeps the log writer's guard until the process exits, so buffered lines are flushed.
static LOG_GUARD: Mutex<Option<scry_common::logging::WorkerGuard>> = Mutex::new(None);

/// Error that prevents Scry from starting.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("{0}")]
    Paths(#[from] scry_common::paths::PathError),
    #[error("cannot create the data folders: {0}")]
    Io(#[from] std::io::Error),
    #[error("cannot start the shell integration: {0}")]
    Platform(String),
    #[error("the user interface failed: {0}")]
    Tauri(#[from] tauri::Error),
}

/// Reports a start error where the user sees it: a message box (release builds have no console).
pub fn fatal(error: &StartError) {
    tracing::error!(%error, "Scry could not start");
    eprintln!("Scry could not start: {error}");
    if !cfg!(debug_assertions) {
        let text = if scry_win::theme::system_appearance().language == "de" {
            format!("Scry konnte nicht starten:\n\n{error}")
        } else {
            format!("Scry could not start:\n\n{error}")
        };
        scry_win::window::error_box("Scry", &text);
    }
}

/// Command line options.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Args {
    /// Started quietly in the tray (at sign-in, or by the installer after an update).
    autostart: bool,
    settings: bool,
    query: Option<String>,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Args {
    let mut out = Args::default();
    let mut rest = Vec::new();
    for a in args.into_iter().skip(1) {
        match a.as_str() {
            scry_win::autostart::AUTOSTART_ARG => out.autostart = true,
            // The installer's start after an update (see `updates::restarted_as_user`).
            scry_update::restart::AFTER_UPDATE_ARG => out.autostart = true,
            "--settings" => out.settings = true,
            _ => rest.push(a),
        }
    }
    if !rest.is_empty() {
        out.query = Some(rest.join(" "));
    }
    out
}

/// Starts Scry. Returns only when the process quits.
pub fn run() -> Result<(), StartError> {
    let paths = Paths::from_env()?;
    paths.create_all()?;
    let text = scry_config::edit::read(&paths.config_file()).unwrap_or_else(|e| {
        eprintln!("{e}");
        String::new()
    });
    let revision = scry_config::edit::revision(&text);
    let loaded = scry_config::load_str(&text);

    let level = loaded.config.general.log_level.clone();
    match init_logging(&LogOptions {
        dir: Some(&paths.log_dir),
        level: &level,
        stderr: cfg!(debug_assertions),
        max_files: 14,
    }) {
        Ok(Some(guard)) => *LOG_GUARD.lock() = Some(guard),
        Ok(None) => {}
        Err(e) => eprintln!("logging is not available: {e}"),
    }
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "panic");
        default_hook(info);
    }));
    tracing::info!(version = %scry_common::version::label(), "Scry starting");

    // Started elevated by the installer after an update: start again with the user's rights
    // and end here, before single instance, tray and IPC exist.
    if updates::restarted_as_user(std::env::args().skip(1)) {
        LOG_GUARD.lock().take();
        return Ok(());
    }

    let history = match History::open(
        &paths.data_dir.join("history.sqlite3"),
        loaded.config.search.frecency_half_life.get(),
    ) {
        Ok(h) => Some(Arc::new(h)),
        Err(e) => {
            tracing::error!(error = %e, "history unavailable; using memory only");
            History::in_memory(loaded.config.search.frecency_half_life.get())
                .ok()
                .map(Arc::new)
        }
    };
    // Copies through Scry are remembered (in memory) for "recently copied" (`cb`).
    let copies = Arc::new(scry_local::CopyLog::default());
    let platform: Arc<dyn Platform> = Arc::new(scry_local::LoggingPlatform::new(
        Arc::new(scry_win::WinPlatform::new().map_err(StartError::Platform)?),
        copies.clone(),
    ));
    let engine = Engine::new(
        platform.clone(),
        history.clone(),
        EngineConfig::from(&loaded.config),
    );
    // Synchronous commands run on the main thread, outside the runtime; searches still need it.
    engine.set_runtime(tauri::async_runtime::handle().inner().clone());
    let store: Arc<dyn scry_secrets::CredentialStore> = Arc::from(scry_secrets::platform_store());
    let secrets = Secrets::for_config(store.clone(), &loaded.config);
    let args = parse_args(std::env::args());

    // AI answers go to the launcher only; the handle is known once the app is built.
    let ai_app: Arc<std::sync::OnceLock<tauri::AppHandle>> = Arc::new(std::sync::OnceLock::new());
    let ai_sink = ai_app.clone();
    let ai = scry_ai::AiHub::new(
        scry_ai::Settings::from_config(&loaded.config.ai, &paths.data_dir),
        tauri::async_runtime::handle().inner().clone(),
        Arc::new(move |event| {
            if let Some(app) = ai_sink.get()
                && let Err(e) = tauri::Emitter::emit_to(app, launcher::LABEL, "ai-event", &event)
            {
                tracing::debug!(error = %e, "cannot deliver an AI event");
            }
        }),
    );
    let autostart: Arc<dyn autostart::AutostartBackend> =
        Arc::new(autostart::WinAutostart::current().map_err(StartError::Platform)?);
    let state = Arc::new(AppState {
        paths,
        config: RwLock::new(Arc::new(loaded.config.clone())),
        diagnostics: RwLock::new(loaded.diagnostics.clone()),
        revision: RwLock::new(Some(revision)),
        reload_lock: Mutex::new(()),
        engine,
        platform,
        store,
        secrets: RwLock::new(secrets),
        history,
        hotkeys: Mutex::new(None),
        hotkey_error: RwLock::new(None),
        autostart_status: RwLock::new(autostart::status(autostart.as_ref())),
        autostart,
        providers: Arc::new(RwLock::new(Vec::new())),
        last_hidden: Mutex::new(None),
        launcher_focused: AtomicBool::new(false),
        shown_at: Mutex::new(None),
        launcher_top: Mutex::new(None),
        watcher: Mutex::new(None),
        appearance_watcher: Mutex::new(None),
        settings_dirty: AtomicBool::new(false),
        refused_backdrop: Mutex::new(None),
        windows_build: scry_win::window::windows_build(),
        local_sources: Mutex::new(sources::LocalSources::default()),
        status: Arc::new(scry_status::Hub::new(
            tauri::async_runtime::handle().inner().clone(),
        )),
        integration_failures: RwLock::new(Vec::new()),
        copies,
        icons: match scry_win::icons::IconService::start() {
            Ok(s) => Some(Arc::new(s)),
            Err(e) => {
                tracing::warn!(error = %e, "icons are not available");
                None
            }
        },
        remote_icons: remote_icons::RemoteIcons::default(),
        tray_language: Mutex::new(""),
        twitch_sign_ins: Mutex::new(std::collections::HashMap::new()),
        quitting: AtomicBool::new(false),
        updater: std::sync::OnceLock::new(),
        update_available: Mutex::new(None),
        update_toast: Mutex::new(None),
        ipc_shutdown: tokio_util::sync::CancellationToken::new(),
        ai,
    });

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // A second start shows this instance instead (with its query or settings).
            let args = parse_args(argv);
            if args.settings {
                let _ =
                    commands_app::run_app_command(app, commands_app::AppCommand::Settings(None));
            } else {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    launcher::show(&handle, ShowReason::Explicit, args.query)
                });
            }
        }))
        // No web view leaves Scry's own pages, whatever a link in an answer or preview says.
        .plugin(navigation::guard())
        .manage(state.clone())
        .register_asynchronous_uri_scheme_protocol(icons::SCHEME, |ctx, request, responder| {
            if request.uri().path() == remote_icons::PATH {
                remote_icons::handle(ctx, request, responder);
            } else {
                icons::handle(ctx, request, responder);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::ui_state_get,
            commands::status_get,
            commands::search,
            commands::execute,
            commands::forget,
            commands::launcher_hide,
            commands::launcher_resize,
            commands::settings_open,
            commands::providers,
            commands::settings_load,
            commands::settings_save,
            commands::settings_dirty,
            commands::settings_close,
            commands::secrets_list,
            commands::secrets_set,
            commands::secrets_delete,
            commands::credentials_list,
            commands::credentials_set,
            commands::vault_health,
            commands::integration_check,
            commands::twitch_state,
            commands::twitch_sign_in,
            commands::twitch_sign_in_wait,
            commands::twitch_sign_in_cancel,
            commands::twitch_sign_out,
            commands::certificate_inspect,
            commands::audit_entries,
            commands::history_clear,
            commands::config_reload,
            commands::open_location,
            commands::local_status,
            commands::settings_pick_path,
            commands::ai_ask,
            commands::ai_follow_up,
            commands::ai_cancel,
            commands::ai_conversation,
            commands::ai_copy,
            commands::ai_open_terminal,
            commands::ai_check,
            updates::update_status,
            updates::update_check,
            updates::update_install,
            updates::update_open_page,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let _ = ai_app.set(handle.clone());
            let state = app.state::<Arc<AppState>>().inner().clone();
            for d in state.diagnostics.read().iter() {
                tracing::warn!("{d}");
            }

            // Hotkey: the callback runs on the hotkey thread; window work goes to the main thread.
            let hk_handle = handle.clone();
            match scry_win::hotkey::HotkeyManager::start(move |id| {
                if id == HOTKEY_LAUNCHER {
                    let h = hk_handle.clone();
                    let _ = hk_handle.run_on_main_thread(move || launcher::toggle(&h));
                }
            }) {
                Ok(m) => *state.hotkeys.lock() = Some(m),
                Err(e) => tracing::error!(error = %e, "hotkeys unavailable"),
            }
            reload::register_providers(&handle, &state);
            {
                // Under the same lock as a reload, so the two never write the list at once.
                let _serialised = state.reload_lock.lock();
                reload::publish_app_list(&state, &state.config());
            }
            status::forward(&handle, &state);
            ipc::start(&handle, state.ipc_shutdown.clone());
            reload::register_hotkey(&state);
            reload::watch(&handle, &state);
            reload::sync_autostart(&state, &state.config());
            state.engine.maintain();
            spawn_maintenance(&state);

            if let Some(w) = launcher::window(&handle) {
                let ui = appearance::ui_state(&state);
                launcher::style(&state, &w, ui.backdrop, ui.theme == "dark");
            }
            tray::create(&handle)?;
            updates::start(&handle, &state);

            // Follow Windows when theme, accent or display language change.
            let theme_handle = handle.clone();
            match scry_win::theme::watch(move |_| {
                let state = theme_handle.state::<Arc<AppState>>().inner().clone();
                tracing::debug!("system appearance changed");
                reload::refresh_appearance(&theme_handle, &state);
            }) {
                Ok(w) => *state.appearance_watcher.lock() = Some(w),
                Err(e) => tracing::warn!(error = %e, "cannot follow the system appearance"),
            }

            if args.settings {
                let _ = commands_app::run_app_command(
                    &handle,
                    commands_app::AppCommand::Settings(None),
                );
            } else if !args.autostart {
                // Started by hand: show the launcher once so the user sees it is running.
                launcher::show(&handle, ShowReason::Explicit, args.query.clone());
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Focused(true) if window.label() == launcher::LABEL => {
                window
                    .state::<Arc<AppState>>()
                    .launcher_focused
                    .store(true, Ordering::SeqCst);
            }
            WindowEvent::Focused(false) if window.label() == launcher::LABEL => {
                let state = window.state::<Arc<AppState>>();
                // Windows may refuse the foreground to a window shown without user input; the
                // focus it got for a moment is then taken back at once. That is no "blur".
                let shown_for = state.shown_at.lock().map(|t| t.elapsed());
                let had_focus = state.launcher_focused.load(Ordering::SeqCst);
                if launcher::hides_on_blur(
                    state.config().general.hide_on_blur,
                    had_focus,
                    shown_for,
                ) {
                    state.launcher_focused.store(false, Ordering::SeqCst);
                    launcher::hide(window.app_handle());
                }
            }
            WindowEvent::CloseRequested { api, .. } if window.label() == launcher::LABEL => {
                // The launcher is never closed, only hidden.
                api.prevent_close();
                launcher::hide(window.app_handle());
            }
            WindowEvent::CloseRequested { api, .. }
                if window.label() == commands_app::SETTINGS_LABEL
                    && window
                        .state::<Arc<AppState>>()
                        .settings_dirty
                        .load(Ordering::SeqCst) =>
            {
                // Unsaved changes: the window asks (save, discard, cancel) and closes itself
                // through `settings_close`.
                api.prevent_close();
                let _ = tauri::Emitter::emit(
                    window,
                    "settings-close-requested",
                    commands_app::CloseRequest { quit: false },
                );
            }
            _ => {}
        })
        .build(tauri::generate_context!())?;

    app.run(|handle, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            // Closing the settings window must not end Scry; only "Quit" does.
            let state = handle.state::<Arc<AppState>>();
            if code.is_none() && !state.quitting.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            tracing::info!("Scry exiting");
            handle.state::<Arc<AppState>>().ipc_shutdown.cancel();
            LOG_GUARD.lock().take();
        }
        _ => {}
    });
    Ok(())
}

/// Prunes the history once a day.
fn spawn_maintenance(state: &Arc<AppState>) {
    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(24 * 3600));
        interval.tick().await;
        loop {
            interval.tick().await;
            state.engine.maintain();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Args {
        parse_args(std::iter::once("scry".to_owned()).chain(list.iter().map(|s| (*s).to_owned())))
    }

    #[test]
    fn command_line() {
        assert_eq!(args(&[]), Args::default());
        assert!(args(&["--autostart"]).autostart);
        assert!(args(&["--settings"]).settings);
        // The installer's start after an update and the copy Scry then starts with the user's
        // rights: both quiet, never a query.
        let after = args(&[scry_update::restart::AFTER_UPDATE_ARG]);
        assert!(after.autostart && after.query.is_none());
        let restarted: Vec<&str> = scry_update::restart::RESTARTED_ARGS.split(' ').collect();
        let restarted = args(&restarted);
        assert!(restarted.autostart && restarted.query.is_none());
        assert_eq!(args(&["px", "web"]).query.as_deref(), Some("px web"));
    }
}
