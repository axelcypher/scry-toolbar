//! Tauri build step. Every command of the app is listed, so Tauri generates one permission per
//! command (`allow-<command>`); the capabilities grant each window only the commands it needs.

const COMMANDS: &[&str] = &[
    "ui_state_get",
    "status_get",
    "search",
    "execute",
    "forget",
    "launcher_hide",
    "launcher_resize",
    "settings_open",
    "providers",
    "settings_load",
    "settings_save",
    "settings_dirty",
    "settings_close",
    "secrets_list",
    "secrets_set",
    "secrets_delete",
    "credentials_list",
    "credentials_set",
    "vault_health",
    "integration_check",
    "twitch_state",
    "twitch_sign_in",
    "twitch_sign_in_wait",
    "twitch_sign_in_cancel",
    "twitch_sign_out",
    "certificate_inspect",
    "audit_entries",
    "history_clear",
    "config_reload",
    "open_location",
    "local_status",
    "settings_pick_path",
    "ai_ask",
    "ai_follow_up",
    "ai_cancel",
    "ai_conversation",
    "ai_copy",
    "ai_open_terminal",
    "ai_check",
    "update_status",
    "update_check",
    "update_install",
    "update_open_page",
];

fn main() {
    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    if let Err(e) = tauri_build::try_build(attributes) {
        panic!("tauri build step failed: {e:#}");
    }
}
