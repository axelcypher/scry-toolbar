//! Errors of the settings window's commands, as codes the window words in the user's language.

use scry_config::EditError;
use scry_core::PlatformError;
use scry_net::NetError;
use scry_secrets::SecretError;
use serde::Serialize;

/// Why a command failed: a stable code and the English text (for logs, and wherever the window
/// does not know the code).
///
/// Codes: `foreign-credential`, `https-only`, `invalid-url`, `vault-not-configured`, `read`,
/// `unknown-location`, `failed`, and `secret.<code>` (see `SecretError::code`),
/// `net.<kind>` (see `scry_net::ErrorKind`), `platform.<kind>` (see `PlatformErrorKind`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct CommandError {
    pub code: String,
    pub message: String,
}

impl CommandError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    /// Anything without a more specific code; the message says what.
    pub fn failed(message: impl ToString) -> Self {
        Self::new("failed", message.to_string())
    }
}

/// The kebab-case name a serialisable enum value has in the user interface.
fn serialised_name(value: impl Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "failed".to_owned())
}

impl From<SecretError> for CommandError {
    fn from(e: SecretError) -> Self {
        Self::new(format!("secret.{}", e.code()), e.to_string())
    }
}

impl From<NetError> for CommandError {
    fn from(e: NetError) -> Self {
        Self::new(format!("net.{}", serialised_name(e.kind())), e.to_string())
    }
}

impl From<PlatformError> for CommandError {
    fn from(e: PlatformError) -> Self {
        Self::new(
            format!("platform.{}", serialised_name(e.kind)),
            e.to_string(),
        )
    }
}

impl From<EditError> for CommandError {
    fn from(e: EditError) -> Self {
        let code = match e {
            EditError::Read { .. } => "read",
            _ => "failed",
        };
        Self::new(code, e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_core::PlatformErrorKind;

    #[test]
    fn errors_of_other_crates_keep_their_codes() {
        let e = CommandError::from(SecretError::VaultSealed);
        assert_eq!(e.code, "secret.vault-sealed");
        assert!(e.message.contains("sealed"));

        let e = CommandError::from(NetError::Timeout {
            service: "certificate".into(),
            host: "pve.example.internal:8006".into(),
        });
        assert_eq!(e.code, "net.timeout");
        let e = CommandError::from(NetError::RateLimited {
            service: "x".into(),
        });
        assert_eq!(e.code, "net.rate-limited");

        let e =
            CommandError::from(PlatformError::new(PlatformErrorKind::NotFound).with_target("C:/x"));
        assert_eq!(e.code, "platform.not-found");
        assert!(e.message.contains("C:/x"));

        let dir = std::env::temp_dir().join(format!("scry-errors-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("scry.toml")).expect("folder");
        let read = scry_config::edit::read(&dir.join("scry.toml")).expect_err("a folder");
        let _ = std::fs::remove_dir_all(&dir);
        let e = CommandError::from(read);
        assert_eq!(e.code, "read");
        assert!(e.message.starts_with("cannot read"), "{}", e.message);
    }

    #[test]
    fn reaches_the_window_as_code_and_message() {
        let v = serde_json::to_value(CommandError::new("https-only", "only https")).expect("json");
        assert_eq!(
            v,
            serde_json::json!({"code": "https-only", "message": "only https"})
        );
    }
}
