//! Commands the user interface calls (`invoke`). Errors are returned as messages for the user;
//! secrets never leave the backend except where the user explicitly types them in.
//!
//! Which window may call which command is decided by the capabilities in `app/capabilities`
//! (the launcher only searches and runs actions). Commands that wait for files, the registry or
//! the shell are `async`, so they run off the main thread and cannot freeze the windows.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use scry_config::{Diagnostic, EditError, EditOp};
use scry_core::{ActionOutcome, AuditEntry, ExecError, ProviderSummary};
use scry_secrets::{CredentialInfo, SecretString};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::appearance::{UiState, ui_state};
use crate::autostart::AutostartStatus;
use crate::commands_app::{AppCommand, SETTINGS_LABEL, run_app_command};
use crate::launcher;
use crate::reload::{self, Source};
use crate::state::AppState;

type S<'a> = State<'a, Arc<AppState>>;

/// Prefix of Scry's own credentials. The settings window can only list, write and delete these;
/// other programs' entries in the Credential Manager stay out of reach.
pub const CREDENTIAL_PREFIX: &str = "scry/";

/// Checks that a credential target belongs to Scry.
pub fn check_target(target: &str) -> Result<&str, String> {
    let t = target.trim();
    match t.strip_prefix(CREDENTIAL_PREFIX) {
        Some(rest) if !rest.trim().is_empty() && !t.contains(['\r', '\n']) => Ok(t),
        _ => Err(format!(
            "only entries starting with {CREDENTIAL_PREFIX} can be changed here"
        )),
    }
}

/// Checks the address of a certificate inspection: an `https` URL with a host.
pub fn check_inspect_url(url: &str) -> Result<url::Url, String> {
    let u = url::Url::parse(url).map_err(|e| e.to_string())?;
    if u.scheme() != "https" || u.host_str().is_none_or(str::is_empty) {
        return Err("only https:// addresses have a certificate".to_owned());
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

#[tauri::command(async)]
pub fn settings_load(state: S<'_>) -> Result<SettingsSnapshot, String> {
    let config = state.config();
    let text = scry_config::edit::read(&state.paths.config_file()).map_err(|e| e.to_string())?;
    Ok(SettingsSnapshot {
        config: serde_json::to_value(config.as_ref()).map_err(|e| e.to_string())?,
        schema: scry_config::json_schema(),
        diagnostics: state.diagnostics.read().clone(),
        revision: scry_config::edit::revision(&text),
        config_file: state.paths.config_file().display().to_string(),
        data_dir: state.paths.data_dir.display().to_string(),
        log_dir: state.paths.log_dir.display().to_string(),
        autostart: crate::autostart::status(state.autostart.as_ref()),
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
    /// Not written for another reason (`code` from `EditError::code`).
    Failed { code: &'static str, message: String },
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
    match scry_config::edit::save_if_unchanged(
        &state.paths.config_file(),
        &ops,
        revision.as_deref(),
    ) {
        Ok(loaded) => {
            reload::reload_from_disk(&app, state.inner(), Source::Save);
            state.settings_dirty.store(false, Ordering::SeqCst);
            SaveResult::Saved {
                diagnostics: loaded.diagnostics,
            }
        }
        Err(EditError::Invalid(diagnostics)) => SaveResult::Invalid { diagnostics },
        Err(EditError::Conflict) => SaveResult::Conflict,
        Err(e) => SaveResult::Failed {
            code: e.code(),
            message: e.to_string(),
        },
    }
}

/// The settings window reports whether it has unsaved changes (it is asked before closing).
#[tauri::command]
pub fn settings_dirty(state: S<'_>, dirty: bool) {
    state.settings_dirty.store(dirty, Ordering::SeqCst);
}

/// Closes the settings window, discarding unsaved changes (after the user agreed).
#[tauri::command]
pub fn settings_close(app: AppHandle, state: S<'_>) {
    state.settings_dirty.store(false, Ordering::SeqCst);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = handle.get_webview_window(SETTINGS_LABEL) {
            let _ = w.destroy();
        }
    });
}

#[tauri::command(async)]
pub fn secrets_list(state: S<'_>) -> Result<Vec<CredentialInfo>, String> {
    state
        .store
        .list(CREDENTIAL_PREFIX)
        .map_err(|e| e.to_string())
}

/// Stores a secret typed into the settings window. The value is wiped after writing.
#[tauri::command]
pub async fn secrets_set(state: S<'_>, target: String, value: String) -> Result<(), String> {
    let secret = SecretString::new(value);
    let target = check_target(&target)?;
    state
        .store
        .write(target, &secret, Some("Scry"))
        .map_err(|e| e.to_string())?;
    if let Some(v) = state.secrets().vault() {
        v.clear().await;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn secrets_delete(state: S<'_>, target: String) -> Result<bool, String> {
    let target = check_target(&target)?;
    state.store.delete(target).map_err(|e| e.to_string())
}

/// Health of the configured (saved) Vault.
#[tauri::command]
pub async fn vault_health(state: S<'_>) -> Result<scry_secrets::VaultHealth, String> {
    let secrets = state.secrets();
    let vault = secrets
        .vault()
        .ok_or_else(|| "Vault is not configured".to_owned())?;
    vault.health().await.map_err(|e| e.to_string())
}

/// Reads the certificate an https server presents (for "trust this certificate").
#[tauri::command]
pub async fn certificate_inspect(url: String) -> Result<scry_net::CertificateInfo, String> {
    let url = check_inspect_url(&url)?;
    scry_net::inspect(&url, std::time::Duration::from_secs(15))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn audit_entries(state: S<'_>, limit: Option<usize>) -> Result<Vec<AuditEntry>, String> {
    let Some(h) = &state.history else {
        return Ok(Vec::new());
    };
    h.audit_entries(limit.unwrap_or(200).min(5000))
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn history_clear(app: AppHandle) -> Result<ActionOutcome, String> {
    run_app_command(&app, AppCommand::ClearHistory)
}

#[tauri::command(async)]
pub fn config_reload(app: AppHandle) -> Result<ActionOutcome, String> {
    run_app_command(&app, AppCommand::Reload)
}

/// Opens a folder or file of Scry (`config`, `config-folder`, `logs`, `data`).
#[tauri::command(async)]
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
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(check_target(bad).is_err(), "{bad:?}");
        }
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
    }
}
