//! Commands the user interface calls (`invoke`). The settings window's commands fail with a
//! [`CommandError`] (a code it words in the user's language); secrets never leave the backend
//! except where the user explicitly types them in.
//!
//! Which window may call which command is decided by the capabilities in `app/capabilities`
//! (the launcher only searches and runs actions). Commands that wait for files, the registry or
//! the shell are `async`, so they run off the main thread and cannot freeze the windows.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use scry_config::{Config, Diagnostic, EditError, EditOp};
use scry_core::{ActionOutcome, AuditEntry, ExecError, ProviderSummary};
use scry_secrets::{CredentialInfo, SecretString};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::appearance::{UiState, ui_state};
use crate::autostart::{self, AutostartStatus};
use crate::commands_app::{self, AppCommand, SETTINGS_LABEL, run_app_command};
use crate::errors::CommandError;
use crate::launcher;
use crate::reload::{self, Source};
use crate::state::AppState;

type S<'a> = State<'a, Arc<AppState>>;

/// Prefix of Scry's own credentials. The settings window can only list, write and delete these;
/// other programs' entries in the Credential Manager stay out of reach.
pub const CREDENTIAL_PREFIX: &str = "scry/";

/// Checks that a credential target belongs to Scry.
pub fn check_target(target: &str) -> Result<&str, CommandError> {
    let t = target.trim();
    match t.strip_prefix(CREDENTIAL_PREFIX) {
        Some(rest) if !rest.trim().is_empty() && !t.contains(['\r', '\n']) => Ok(t),
        _ => Err(CommandError::new(
            "foreign-credential",
            format!("only entries starting with {CREDENTIAL_PREFIX} can be changed here"),
        )),
    }
}

/// Checks the address of a certificate inspection: an `https` URL with a host.
pub fn check_inspect_url(url: &str) -> Result<url::Url, CommandError> {
    let u = url::Url::parse(url).map_err(|e| CommandError::new("invalid-url", e.to_string()))?;
    if u.scheme() != "https" || u.host_str().is_none_or(str::is_empty) {
        return Err(CommandError::new(
            "https-only",
            "only https:// addresses have a certificate",
        ));
    }
    Ok(u)
}

#[tauri::command]
pub fn ui_state_get(state: S<'_>) -> UiState {
    ui_state(&state)
}

/// The health of the homelab for the status line (also sent as `status-changed`).
#[tauri::command]
pub fn status_get(state: S<'_>) -> crate::status::StatusLine {
    crate::status::line(&state.status.snapshot(), ui_state(&state).language == "de")
}

/// Starts a search; updates arrive as `search-update` events on the launcher window.
#[tauri::command]
pub fn search(app: AppHandle, state: S<'_>, query: String) {
    // A synchronous command runs on the main thread, outside the Tokio runtime; the engine
    // starts the search as a task and needs the runtime's context for that.
    let mut rx = {
        let _runtime = tauri::async_runtime::handle().inner().enter();
        state.engine.search(&query)
    };
    tauri::async_runtime::spawn(async move {
        while let Some(update) = rx.recv().await {
            if let Some(w) = launcher::window(&app)
                && let Err(e) = w.emit("search-update", &update)
            {
                tracing::debug!(error = %e, "cannot deliver a search update");
                break;
            }
        }
    });
}

/// Runs an action. On success with `close`, the launcher hides.
#[tauri::command]
pub async fn execute(
    app: AppHandle,
    state: S<'_>,
    item_id: String,
    action_id: String,
    confirmation: Option<String>,
    query: String,
) -> Result<ActionOutcome, ExecError> {
    let outcome = state
        .engine
        .execute(&item_id, &action_id, confirmation.as_deref(), &query)
        .await?;
    if outcome.close {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || launcher::hide(&handle));
    }
    Ok(outcome)
}

#[tauri::command(async)]
pub fn forget(state: S<'_>, item_id: String) {
    state.engine.forget(&item_id);
}

#[tauri::command]
pub fn launcher_hide(app: AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || launcher::hide(&handle));
}

#[tauri::command]
pub fn launcher_resize(app: AppHandle, height: f64) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || launcher::resize(&handle, height));
}

#[tauri::command]
pub fn settings_open(app: AppHandle, section: Option<String>) -> Result<(), String> {
    run_app_command(&app, AppCommand::Settings(section)).map(|_| ())
}

#[tauri::command]
pub fn providers(state: S<'_>) -> Vec<ProviderSummary> {
    state.engine.providers()
}

/// Everything the settings window shows when it opens.
#[derive(Debug, Serialize)]
pub struct SettingsSnapshot {
    pub config: serde_json::Value,
    pub schema: serde_json::Value,
    pub diagnostics: Vec<Diagnostic>,
    /// Revision of the file this snapshot shows; saving checks it.
    pub revision: String,
    pub config_file: String,
    pub data_dir: String,
    pub log_dir: String,
    pub autostart: AutostartStatus,
}

/// What the settings window edits of one version of `scry.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct FileView {
    pub config: Config,
    pub diagnostics: Vec<Diagnostic>,
    pub revision: String,
}

/// The configuration, diagnostics and revision of the file text `text`, all from that one text:
/// the window shows what the file says (also while a change is still on its way to the running
/// configuration), and saving checks the revision of exactly what it showed. A file that is not
/// valid TOML shows the `active` configuration with the parse error; saving refuses such a file
/// until it is fixed by hand.
pub fn file_view(text: &str, active: &Config) -> FileView {
    let loaded = scry_config::load_str(text);
    FileView {
        config: if loaded.fatal {
            active.clone()
        } else {
            loaded.config
        },
        diagnostics: loaded.diagnostics,
        revision: scry_config::edit::revision(text),
    }
}

#[tauri::command(async)]
pub fn settings_load(state: S<'_>) -> Result<SettingsSnapshot, CommandError> {
    let text = scry_config::edit::read(&state.paths.config_file())?;
    let view = file_view(&text, &state.config());
    let mut diagnostics = view.diagnostics;
    // Integrations that could not be set up belong to the active configuration: shown while
    // the window shows the text that is active.
    if state.revision.read().as_deref() == Some(view.revision.as_str()) {
        diagnostics.extend(
            state
                .integration_failures
                .read()
                .iter()
                .map(scry_integrations::SetupFailure::diagnostic),
        );
    }
    Ok(SettingsSnapshot {
        config: serde_json::to_value(&view.config).map_err(CommandError::failed)?,
        schema: scry_config::json_schema(),
        diagnostics,
        revision: view.revision,
        config_file: state.paths.config_file().display().to_string(),
        data_dir: state.paths.data_dir.display().to_string(),
        log_dir: state.paths.log_dir.display().to_string(),
        autostart: autostart::current(state.autostart.as_ref(), &state.autostart_status.read()),
    })
}

/// Result of saving settings.
#[derive(Debug, Serialize)]
#[serde(tag = "result", rename_all = "kebab-case")]
pub enum SaveResult {
    /// Written; the diagnostics of the new configuration (warnings).
    Saved { diagnostics: Vec<Diagnostic> },
    /// Not written: the change would add these errors.
    Invalid { diagnostics: Vec<Diagnostic> },
    /// Not written: the file changed since the window loaded it.
    Conflict,
    /// Not written: the changes would leave the file as it is (a cleared field the file does not
    /// set, values it already has).
    Unchanged,
    /// Not written for another reason (`code` from `EditError::code`).
    Failed { code: &'static str, message: String },
}

impl From<Result<scry_config::Loaded, EditError>> for SaveResult {
    fn from(result: Result<scry_config::Loaded, EditError>) -> Self {
        match result {
            Ok(loaded) => Self::Saved {
                diagnostics: loaded.diagnostics,
            },
            Err(EditError::Invalid(diagnostics)) => Self::Invalid { diagnostics },
            Err(EditError::Conflict) => Self::Conflict,
            Err(EditError::Unchanged) => Self::Unchanged,
            Err(e) => Self::Failed {
                code: e.code(),
                message: e.to_string(),
            },
        }
    }
}

/// Applies the changes to `scry.toml` (comments and layout are kept) and activates them, unless
/// the file changed since `revision` was read.
#[tauri::command(async)]
pub fn settings_save(
    app: AppHandle,
    state: S<'_>,
    ops: Vec<EditOp>,
    revision: Option<String>,
) -> SaveResult {
    let result =
        scry_config::edit::save_if_unchanged(&state.paths.config_file(), &ops, revision.as_deref());
    if result.is_ok() {
        reload::reload_from_disk(&app, state.inner(), Source::Save);
        state.settings_dirty.store(false, Ordering::SeqCst);
    }
    SaveResult::from(result)
}

/// The settings window reports whether it has unsaved changes (it is asked before closing).
#[tauri::command]
pub fn settings_dirty(state: S<'_>, dirty: bool) {
    state.settings_dirty.store(dirty, Ordering::SeqCst);
}

/// Closes the settings window, discarding unsaved changes (after the user agreed). With `quit`,
/// the user had chosen "Quit" and Scry ends now.
#[tauri::command]
pub fn settings_close(app: AppHandle, state: S<'_>, quit: Option<bool>) {
    state.settings_dirty.store(false, Ordering::SeqCst);
    let handle = app.clone();
    let quit = quit.unwrap_or(false);
    let _ = app.run_on_main_thread(move || {
        if quit {
            commands_app::quit(&handle);
        } else if let Some(w) = handle.get_webview_window(SETTINGS_LABEL) {
            let _ = w.destroy();
        }
    });
}

#[tauri::command(async)]
pub fn secrets_list(state: S<'_>) -> Result<Vec<CredentialInfo>, CommandError> {
    Ok(state.store.list(CREDENTIAL_PREFIX)?)
}

/// Stores a secret typed into the settings window. The value is wiped after writing.
#[tauri::command]
pub async fn secrets_set(state: S<'_>, target: String, value: String) -> Result<(), CommandError> {
    let secret = SecretString::new(value);
    let target = check_target(&target)?;
    state.store.write(target, &secret, Some("Scry"))?;
    if let Some(v) = state.secrets().vault() {
        v.clear().await;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn secrets_delete(state: S<'_>, target: String) -> Result<bool, CommandError> {
    let target = check_target(&target)?;
    Ok(state.store.delete(target)?)
}

/// Health of the configured (saved) Vault.
#[tauri::command]
pub async fn vault_health(state: S<'_>) -> Result<scry_secrets::VaultHealth, CommandError> {
    let secrets = state.secrets();
    let vault = secrets
        .vault()
        .ok_or_else(|| CommandError::new("vault-not-configured", "Vault is not configured"))?;
    Ok(vault.health().await?)
}

/// Asks one saved integration instance once ("check connection"): what it reports, or why it
/// cannot be reached. The window saves first; an entry that is not saved yet is
/// `integration-unknown`.
#[tauri::command]
pub async fn integration_check(
    state: S<'_>,
    kind: String,
    name: String,
) -> Result<scry_integrations::ConnectionReport, CommandError> {
    let config = state.config();
    let ctx = scry_integrations::Ctx {
        secrets: state.secrets(),
        german: ui_state(&state).language == "de",
    };
    Ok(scry_integrations::check_connection(&config.integrations, &ctx, &kind, &name).await?)
}

/// Reads the certificate an https server presents (for "trust this certificate").
#[tauri::command]
pub async fn certificate_inspect(url: String) -> Result<scry_net::CertificateInfo, CommandError> {
    let url = check_inspect_url(&url)?;
    Ok(scry_net::inspect(&url, std::time::Duration::from_secs(15)).await?)
}

#[tauri::command(async)]
pub fn audit_entries(state: S<'_>, limit: Option<usize>) -> Result<Vec<AuditEntry>, CommandError> {
    let Some(h) = &state.history else {
        return Ok(Vec::new());
    };
    h.audit_entries(limit.unwrap_or(200).min(5000))
        .map_err(CommandError::failed)
}

#[tauri::command(async)]
pub fn history_clear(app: AppHandle) -> Result<ActionOutcome, CommandError> {
    run_app_command(&app, AppCommand::ClearHistory).map_err(CommandError::failed)
}

#[tauri::command(async)]
pub fn config_reload(app: AppHandle) -> Result<ActionOutcome, CommandError> {
    run_app_command(&app, AppCommand::Reload).map_err(CommandError::failed)
}

/// Opens a folder or file of Scry (`config`, `config-folder`, `logs`, `data`).
#[tauri::command(async)]
pub fn open_location(state: S<'_>, which: String) -> Result<(), CommandError> {
    let path = match which.as_str() {
        "config" => state.paths.config_file(),
        "config-folder" => state.paths.config_dir.clone(),
        "logs" => state.paths.log_dir.clone(),
        "data" => state.paths.data_dir.clone(),
        other => {
            return Err(CommandError::new(
                "unknown-location",
                format!("unknown location {other:?}"),
            ));
        }
    };
    if which == "config" && !path.exists() {
        // Create an empty file so the editor opens something.
        std::fs::create_dir_all(&state.paths.config_dir).map_err(CommandError::failed)?;
        std::fs::write(
            &path,
            "# Scry configuration, see docs/configuration.md\nversion = 1\n",
        )
        .map_err(CommandError::failed)?;
    }
    Ok(scry_core::Platform::open(
        state.platform.as_ref(),
        &path.display().to_string(),
    )?)
}

/// What the local sources found: Everything, the Obsidian vaults and the applications. Runs on
/// a blocking thread: finding Everything.exe looks at the disk.
#[tauri::command]
pub async fn local_status(state: S<'_>) -> Result<crate::sources::LocalStatus, CommandError> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let config = state.config();
        let (obsidian, apps) = state.local_sources.lock().indexes();
        let program = scry_local::files::find_everything(config.files.everything.as_deref());
        crate::sources::status(
            obsidian.as_deref(),
            apps.as_deref(),
            scry_win::everything::is_running(),
            program.as_deref(),
        )
    })
    .await
    .map_err(CommandError::failed)
}

/// Lets the user choose a folder or a program (`kind`: `folder` or `program`) in Windows' own
/// dialog, in front of the settings window. `None` when the dialog was cancelled. The dialog is
/// waited for on a blocking thread, not on a worker of the async runtime.
#[tauri::command]
pub async fn settings_pick_path(
    app: AppHandle,
    kind: String,
    title: String,
) -> Result<Option<String>, CommandError> {
    tauri::async_runtime::spawn_blocking(move || pick_path(&app, &kind, &title))
        .await
        .map_err(CommandError::failed)?
}

/// Why an AI command did not work: a code of `scry_ai::ErrorCode`, or `platform.<kind>` when
/// Windows refused (clipboard, starting the terminal). The launcher words it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AiFailure {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl From<scry_ai::AiError> for AiFailure {
    fn from(e: scry_ai::AiError) -> Self {
        Self {
            code: e.code.as_str().to_owned(),
            message: e.message,
            detail: e.detail,
        }
    }
}

impl From<scry_core::PlatformError> for AiFailure {
    fn from(e: scry_core::PlatformError) -> Self {
        let kind = serde_json::to_value(e.kind)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "failed".to_owned());
        let message = e.to_string();
        // What it was about (the program) and Windows' own words.
        let detail = [e.target, e.detail]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(": ");
        Self {
            code: format!("platform.{kind}"),
            message,
            detail: (!detail.is_empty()).then_some(detail),
        }
    }
}

/// Asks Claude Code or Codex (`tool`; the default program when `None`). Returns the
/// conversation; the answer arrives as `ai-event`s on the launcher window. Nothing is sent
/// before the user pressed Enter on an "ask" result or in the answer view.
#[tauri::command]
pub fn ai_ask(
    state: S<'_>,
    tool: Option<scry_ai::Tool>,
    question: String,
) -> Result<u64, AiFailure> {
    Ok(state.ai.ask(tool, &question)?)
}

/// A follow-up question in a conversation (continues the program's session). Returns its turn,
/// the number its `ai-event`s carry; a refused follow-up adds no turn.
#[tauri::command]
pub fn ai_follow_up(state: S<'_>, conversation: u64, question: String) -> Result<usize, AiFailure> {
    Ok(state.ai.follow_up(conversation, &question)?)
}

/// Cancels the running question of a conversation (or all of them); the program and everything
/// it started are ended.
#[tauri::command]
pub fn ai_cancel(state: S<'_>, conversation: Option<u64>) {
    state.ai.cancel(conversation);
}

/// A conversation as the backend keeps it: after an answer the launcher asks whether "Open in
/// terminal" is possible, and it rebuilds its view from it should the turns ever disagree.
#[tauri::command]
pub fn ai_conversation(state: S<'_>, conversation: u64) -> Option<scry_ai::ConversationView> {
    state.ai.conversation(conversation)
}

/// Copies the last answer or the whole conversation. The text comes from the backend's own
/// copy of the conversation, not from the web view.
#[tauri::command(async)]
pub fn ai_copy(state: S<'_>, conversation: u64, what: scry_ai::CopyWhat) -> Result<(), AiFailure> {
    let text = state.ai.copy_text(conversation, what)?;
    Ok(state.platform.copy(&text)?)
}

/// Continues a conversation in a new console window (Windows Terminal when installed) and
/// hides the launcher. The program and its arguments are built by the backend from the
/// conversation's session, never taken from the web view.
#[tauri::command(async)]
pub fn ai_open_terminal(app: AppHandle, state: S<'_>, conversation: u64) -> Result<(), AiFailure> {
    let launch = state.ai.terminal(conversation)?;
    state
        .platform
        .launch(&launch.program, &launch.args, Some(&launch.cwd), false)?;
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || launcher::hide(&handle));
    Ok(())
}

/// Finds Claude Code and Codex with the saved settings and asks them for their version (the
/// settings page "AI").
#[tauri::command]
pub async fn ai_check(state: S<'_>) -> Result<Vec<scry_ai::ToolStatus>, CommandError> {
    let hub = state.ai.clone();
    Ok(hub.check().await)
}

fn pick_path(app: &AppHandle, kind: &str, title: &str) -> Result<Option<String>, CommandError> {
    let kind = match kind {
        "folder" => scry_win::dialog::Pick::Folder,
        "program" => scry_win::dialog::Pick::Program,
        other => {
            return Err(CommandError::new(
                "unknown-kind",
                format!("unknown kind {other:?}"),
            ));
        }
    };
    let owner = app
        .get_webview_window(SETTINGS_LABEL)
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize);
    scry_win::dialog::pick(kind, owner, title)
        .map(|p| p.map(|p| p.display().to_string()))
        .map_err(CommandError::failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_sees_one_version_of_the_file() {
        let active = Config::default();
        let text = "[appearance]\nwidth = 900\n";
        let view = file_view(text, &active);
        assert_eq!(
            view.config.appearance.width, 900,
            "the file, not the active state"
        );
        assert_eq!(view.revision, scry_config::edit::revision(text));
        assert!(view.diagnostics.is_empty());

        let text = "[appearance]\nwidth = 100\n";
        let view = file_view(text, &active);
        assert_eq!(view.diagnostics[0].path, "appearance.width");

        // Not valid TOML: the running configuration with the parse error and the file's revision.
        let mut running = Config::default();
        running.appearance.width = 1000;
        let broken = "[appearance\nwidth = 900\n";
        let view = file_view(broken, &running);
        assert_eq!(view.config.appearance.width, 1000);
        assert_eq!(view.diagnostics[0].code, Some("not-toml"));
        assert_eq!(view.revision, scry_config::edit::revision(broken));
    }

    #[test]
    fn save_results_name_why_nothing_was_written() {
        let v = |r: SaveResult| serde_json::to_value(r).unwrap();
        assert_eq!(
            v(SaveResult::from(Err(EditError::Unchanged))),
            serde_json::json!({"result": "unchanged"})
        );
        assert_eq!(
            v(SaveResult::from(Err(EditError::Conflict))),
            serde_json::json!({"result": "conflict"})
        );
        let failed = v(SaveResult::from(Err(EditError::Parse("x".into()))));
        assert_eq!(failed["result"], "failed");
        assert_eq!(failed["code"], "parse");
    }

    #[test]
    fn only_scry_credentials_can_be_changed() {
        assert_eq!(check_target(" scry/px-token "), Ok("scry/px-token"));
        for bad in [
            "",
            "scry/",
            "scry/   ",
            "git:https://github.com",
            "Scry/x",
            "xscry/a",
            "scry/a\nb",
        ] {
            let err = check_target(bad).unwrap_err();
            assert_eq!(err.code, "foreign-credential", "{bad:?}");
        }
    }

    #[test]
    fn ai_failures_carry_codes() {
        let v = |f: AiFailure| serde_json::to_value(f).unwrap();
        let ai = v(AiFailure::from(
            scry_ai::AiError::new(scry_ai::ErrorCode::NoSession, "no session").with_detail("x"),
        ));
        assert_eq!(ai["code"], "no-session");
        assert_eq!(ai["detail"], "x");
        let platform = v(AiFailure::from(scry_core::PlatformError::new(
            scry_core::PlatformErrorKind::ClipboardBusy,
        )));
        assert_eq!(platform["code"], "platform.clipboard-busy");
        assert!(platform.get("detail").is_none());
    }

    #[test]
    fn certificates_only_for_https() {
        assert!(check_inspect_url("https://pve.example.internal:8006").is_ok());
        for bad in [
            "http://pve.example.internal",
            "file:///c:/x",
            "ftp://x",
            "https://",
            "nope",
        ] {
            assert!(check_inspect_url(bad).is_err(), "{bad}");
        }
        assert_eq!(check_inspect_url("nope").unwrap_err().code, "invalid-url");
        assert_eq!(
            check_inspect_url("http://pve.example.internal")
                .unwrap_err()
                .code,
            "https-only"
        );
    }
}
