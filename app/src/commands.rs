//! Commands the user interface calls (`invoke`). Errors are returned as messages for the user;
//! secrets never leave the backend except where the user explicitly types them in.

use std::sync::Arc;

use scry_config::{Diagnostic, EditError, EditOp};
use scry_core::{ActionOutcome, AuditEntry, ExecError, ProviderSummary};
use scry_secrets::{CredentialInfo, SecretString};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::appearance::{UiState, ui_state};
use crate::commands_app::{AppCommand, run_app_command};
use crate::launcher::{self, ShowReason};
use crate::state::AppState;

type S<'a> = State<'a, Arc<AppState>>;

/// Prefix shown and used by default for Scry's own credentials.
pub const CREDENTIAL_PREFIX: &str = "scry/";

#[tauri::command]
pub fn ui_state_get(state: S<'_>) -> UiState {
    ui_state(&state)
}

/// Starts a search; updates arrive as `search-update` events on the launcher window.
#[tauri::command]
pub fn search(app: AppHandle, state: S<'_>, query: String) {
    let mut rx = state.engine.search(&query);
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

#[tauri::command]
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
pub fn launcher_show(app: AppHandle, query: Option<String>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || launcher::show(&handle, ShowReason::Explicit, query));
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
    pub config_file: String,
    pub data_dir: String,
    pub log_dir: String,
    pub autostart: AutostartDto,
}

#[derive(Debug, Serialize)]
pub struct AutostartDto {
    /// `off`, `on` or `disabled-by-user`.
    pub state: &'static str,
    pub error: Option<String>,
}

fn autostart_dto() -> AutostartDto {
    use scry_win::autostart::{AutostartState, state};
    match state() {
        Ok(AutostartState::Off) => AutostartDto {
            state: "off",
            error: None,
        },
        Ok(AutostartState::On { .. }) => AutostartDto {
            state: "on",
            error: None,
        },
        Ok(AutostartState::DisabledByUser) => AutostartDto {
            state: "disabled-by-user",
            error: None,
        },
        Err(e) => AutostartDto {
            state: "off",
            error: Some(e),
        },
    }
}

#[tauri::command]
pub fn settings_load(state: S<'_>) -> Result<SettingsSnapshot, String> {
    let config = state.config();
    Ok(SettingsSnapshot {
        config: serde_json::to_value(config.as_ref()).map_err(|e| e.to_string())?,
        schema: scry_config::json_schema(),
        diagnostics: state.diagnostics.read().clone(),
        config_file: state.paths.config_file().display().to_string(),
        data_dir: state.paths.data_dir.display().to_string(),
        log_dir: state.paths.log_dir.display().to_string(),
        autostart: autostart_dto(),
    })
}

/// Result of saving settings.
#[derive(Debug, Serialize)]
#[serde(tag = "result", rename_all = "kebab-case")]
pub enum SaveResult {
    /// Written; the diagnostics of the new configuration (warnings).
    Saved { diagnostics: Vec<Diagnostic> },
    /// Not written: the change would make the configuration invalid.
    Invalid { diagnostics: Vec<Diagnostic> },
    /// Not written for another reason.
    Failed { message: String },
}

/// Applies the changes to `scry.toml` (comments and layout are kept) and activates them.
#[tauri::command]
pub fn settings_save(app: AppHandle, state: S<'_>, ops: Vec<EditOp>) -> SaveResult {
    match scry_config::edit::save(&state.paths.config_file(), &ops) {
        Ok(loaded) => {
            let diagnostics = loaded.diagnostics.clone();
            // The watcher reloads as well; applying here makes the change visible at once.
            crate::reload::apply(&app, state.inner(), loaded);
            SaveResult::Saved { diagnostics }
        }
        Err(EditError::Invalid(diagnostics)) => SaveResult::Invalid { diagnostics },
        Err(e) => SaveResult::Failed {
            message: e.to_string(),
        },
    }
}

#[tauri::command]
pub fn autostart_set(enabled: bool) -> Result<AutostartDto, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    scry_win::autostart::set(enabled, &exe)?;
    Ok(autostart_dto())
}

#[tauri::command]
pub fn secrets_list(state: S<'_>, prefix: Option<String>) -> Result<Vec<CredentialInfo>, String> {
    let prefix = prefix.unwrap_or_else(|| CREDENTIAL_PREFIX.to_owned());
    state.store.list(&prefix).map_err(|e| e.to_string())
}

/// Stores a secret typed into the settings window. The value is wiped after writing.
#[tauri::command]
pub async fn secrets_set(state: S<'_>, target: String, value: String) -> Result<(), String> {
    let secret = SecretString::new(value);
    state
        .store
        .write(&target, &secret, Some("Scry"))
        .map_err(|e| e.to_string())?;
    if let Some(v) = state.secrets().vault() {
        v.clear().await;
    }
    Ok(())
}

#[tauri::command]
pub fn secrets_delete(state: S<'_>, target: String) -> Result<bool, String> {
    state.store.delete(&target).map_err(|e| e.to_string())
}

/// Health of the configured Vault.
#[tauri::command]
pub async fn vault_health(state: S<'_>) -> Result<scry_secrets::VaultHealth, String> {
    let secrets = state.secrets();
    let vault = secrets
        .vault()
        .ok_or_else(|| "Vault is not configured".to_owned())?;
    vault.health().await.map_err(|e| e.to_string())
}

/// Reads the certificate a server presents (for "trust this certificate").
#[tauri::command]
pub async fn certificate_inspect(url: String) -> Result<scry_net::CertificateInfo, String> {
    let url = url::Url::parse(&url).map_err(|e| e.to_string())?;
    scry_net::inspect(&url, std::time::Duration::from_secs(15))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn audit_entries(state: S<'_>, limit: Option<usize>) -> Result<Vec<AuditEntry>, String> {
    let Some(h) = &state.history else {
        return Ok(Vec::new());
    };
    h.audit_entries(limit.unwrap_or(200).min(5000))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn history_clear(app: AppHandle) -> Result<(), String> {
    run_app_command(&app, AppCommand::ClearHistory).map(|_| ())
}

#[tauri::command]
pub fn config_reload(app: AppHandle) -> Result<ActionOutcome, String> {
    run_app_command(&app, AppCommand::Reload)
}

/// Opens a folder or file of Scry (`config`, `config-folder`, `logs`, `data`).
#[tauri::command]
pub fn open_location(state: S<'_>, which: String) -> Result<(), String> {
    let path = match which.as_str() {
        "config" => state.paths.config_file(),
        "config-folder" => state.paths.config_dir.clone(),
        "logs" => state.paths.log_dir.clone(),
        "data" => state.paths.data_dir.clone(),
        other => return Err(format!("unknown location {other:?}")),
    };
    if which == "config" && !path.exists() {
        // Create an empty file so the editor opens something.
        std::fs::create_dir_all(&state.paths.config_dir).map_err(|e| e.to_string())?;
        std::fs::write(
            &path,
            "# Scry configuration, see docs/configuration.md\nversion = 1\n",
        )
        .map_err(|e| e.to_string())?;
    }
    scry_core::Platform::open(state.platform.as_ref(), &path.display().to_string())
}
