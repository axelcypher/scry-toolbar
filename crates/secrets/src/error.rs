//! Errors of secret resolution. Messages name the reference, never the value.

use scry_net::NetError;

/// Why a secret could not be resolved or stored.
#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("{reference}: no such secret{hint}")]
    NotFound { reference: String, hint: String },
    #[error("{reference} needs Vault, but no [vault] section is configured")]
    VaultNotConfigured { reference: String },
    #[error("Vault is sealed; unseal it, then Scry retries automatically")]
    VaultSealed,
    #[error("Vault denied access to {path}: the token's policy lacks read permission")]
    VaultForbidden { path: String },
    #[error("Vault sign-in failed: {0}")]
    VaultLogin(String),
    #[error("Vault: {0}")]
    Vault(#[source] NetError),
    #[error("{reference}: field `{field}` does not exist in the secret (fields: {available})")]
    MissingField {
        reference: String,
        field: String,
        available: String,
    },
    #[error(
        "The entry \"{target}\" is missing from the Windows Credential Manager. Castellan creates \
         it from Vault ({vault}); without Castellan, store it by hand under Settings › Credentials."
    )]
    Missing { target: String, vault: String },
    #[error(
        "{field} is empty and has no default here (the instance name cannot be part of a Vault \
         path); enter a reference such as \"credman:<name>\""
    )]
    NoDefault { field: String },
    #[error(
        "{reference} cannot be named in the Windows Credential Manager (mount, path and field \
         allow only letters, digits, '_', '.' and '-', the name at most 256 characters)."
    )]
    NoTarget { reference: String },
    /// The entry of a `vault:` reference is missing ([`SecretError::Missing`]) or cannot be named
    /// ([`SecretError::NoTarget`]), and reading Vault itself during the transition failed too.
    /// The entry comes first: it is the way to fix it.
    #[error("{entry} Reading Vault directly (deprecated) failed as well: {vault_error}")]
    VaultFallback {
        entry: Box<SecretError>,
        vault_error: Box<SecretError>,
    },
    /// The entry is named by fields with different Vault sources, or is the update token's (see
    /// `scry_config::standard::Conflict`); it is not read.
    #[error(
        "The entry \"{target}\" is not read: it is named with different Vault sources or is the \
         update token's entry (entry names in the Windows Credential Manager ignore case). Write \
         the same Vault field the same way."
    )]
    Conflict { target: String },
    #[error("{reference}: the value is empty")]
    Empty { reference: String },
    #[error("the stored value is neither UTF-8 nor UTF-16 text")]
    Encoding,
    #[error("the secret is longer than {max} characters")]
    TooLarge { max: usize },
    #[error("{0:?} is not a valid credential name")]
    InvalidTarget(String),
    #[error("Credential Manager ({op}): {detail}")]
    Platform { op: &'static str, detail: String },
}

impl SecretError {
    /// Stable category for the user interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound { .. } => "not-found",
            Self::VaultNotConfigured { .. } => "vault-not-configured",
            Self::VaultSealed => "vault-sealed",
            Self::VaultForbidden { .. } => "vault-forbidden",
            Self::VaultLogin(_) => "vault-login",
            Self::Vault(_) => "vault-unreachable",
            Self::MissingField { .. } => "missing-field",
            Self::Missing { .. } => "missing",
            Self::NoDefault { .. } => "no-default",
            Self::NoTarget { .. } => "no-target",
            Self::VaultFallback { entry, .. } => entry.code(),
            Self::Conflict { .. } => "conflict",
            Self::Empty { .. } => "empty",
            Self::Encoding => "encoding",
            Self::TooLarge { .. } => "too-large",
            Self::InvalidTarget(_) => "invalid-target",
            Self::Platform { .. } => "platform",
        }
    }

    /// Whether a later attempt may succeed without a configuration change.
    pub fn is_transient(&self) -> bool {
        match self {
            Self::VaultSealed => true,
            Self::Vault(e) => e.is_transient(),
            Self::VaultFallback { vault_error, .. } => vault_error.is_transient(),
            _ => false,
        }
    }
}
