//! Errors of the settings window's commands, as codes the window words in the user's language.

use scry_config::EditError;
use scry_core::{PlatformError, ProviderError, ProviderErrorKind};
use scry_integrations::ConnectionError;
use scry_net::NetError;
use scry_secrets::SecretError;
use serde::Serialize;

/// Why a command failed: a stable code and the English text (for logs, and wherever the window
/// does not know the code).
///
/// Codes: `foreign-credential`, `unlisted-credential`, `https-only`, `invalid-url`, `vault-not-configured`, `read`,
/// `unknown-location`, `integration-unknown`, `failed`, and `secret.<code>` (see
/// `SecretError::code`), `net.<kind>` (see `scry_net::ErrorKind`), `platform.<kind>` (see
/// `PlatformErrorKind`), `integration.<kind>` (see `ProviderErrorKind`, for provider errors
/// without a finer code).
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

/// The codes of `scry_net::ErrorKind` (`ProviderError::code` of an HTTP failure).
const NET_CODES: &[&str] = &[
    "config",
    "unreachable",
    "timeout",
    "tls",
    "unauthorized",
    "forbidden",
    "not-found",
    "rate-limited",
    "server",
    "client",
    "decode",
];

impl From<ProviderError> for CommandError {
    /// A provider error carries the code of the error it came from: an HTTP failure (`net.`) or
    /// a credential that cannot be read (`secret.`, always "unauthorized" or "unavailable").
    /// Both know `not-found`; a missing secret is the one that is "unauthorized".
    fn from(e: ProviderError) -> Self {
        let credential = matches!(
            e.kind,
            ProviderErrorKind::Unauthorized | ProviderErrorKind::Unavailable
        );
        let code = match e.code.as_deref() {
            Some("not-found") if e.kind == ProviderErrorKind::Unauthorized => {
                "secret.not-found".to_owned()
            }
            Some(c) if NET_CODES.contains(&c) => format!("net.{c}"),
            Some(c) if credential => format!("secret.{c}"),
            _ => format!("integration.{}", serialised_name(e.kind)),
        };
        Self::new(code, e.message)
    }
}

impl From<ConnectionError> for CommandError {
    fn from(e: ConnectionError) -> Self {
        match e {
            ConnectionError::UnknownInstance { .. } => {
                CommandError::new("integration-unknown", e.to_string())
            }
            ConnectionError::Setup(e) | ConnectionError::Query(e) => e.into(),
        }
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
            retry_after: None,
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
    fn provider_errors_keep_the_code_of_their_origin() {
        use scry_net::ErrorKind as K;
        // Every kind of HTTP failure has its code in the list (and a German text in the window).
        for kind in [
            K::Config,
            K::Unreachable,
            K::Timeout,
            K::Tls,
            K::Unauthorized,
            K::Forbidden,
            K::NotFound,
            K::RateLimited,
            K::Server,
            K::Client,
            K::Decode,
        ] {
            // A new kind fails to compile here until it is listed.
            match kind {
                K::Config
                | K::Unreachable
                | K::Timeout
                | K::Tls
                | K::Unauthorized
                | K::Forbidden
                | K::NotFound
                | K::RateLimited
                | K::Server
                | K::Client
                | K::Decode => {}
            }
            assert!(
                NET_CODES.contains(&serialised_name(kind).as_str()),
                "{kind:?}"
            );
        }
        let net = ProviderError::from(NetError::Timeout {
            service: "Proxmox lab".into(),
            host: "pve.example.internal:8006".into(),
        });
        assert_eq!(CommandError::from(net).code, "net.timeout");
        let secret = ProviderError::from(SecretError::VaultSealed);
        assert_eq!(CommandError::from(secret).code, "secret.vault-sealed");
        let missing = ProviderError::from(SecretError::NotFound {
            reference: "credman:scry/px".into(),
            hint: String::new(),
        });
        assert_eq!(CommandError::from(missing).code, "secret.not-found");
        let page = ProviderError::failed("no API v4").with_code("not-found");
        assert_eq!(CommandError::from(page).code, "net.not-found");
        let plain = ProviderError::config("the address cannot take a path");
        let e = CommandError::from(plain);
        assert_eq!(e.code, "integration.config");
        assert_eq!(e.message, "the address cannot take a path");
        let e = CommandError::from(ConnectionError::UnknownInstance {
            kind: "proxmox".into(),
            name: "new-1".into(),
        });
        assert_eq!(e.code, "integration-unknown");
        assert!(e.message.contains("new-1"), "{}", e.message);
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
