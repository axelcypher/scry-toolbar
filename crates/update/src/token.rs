//! The token for the releases: a generic credential in the Windows Credential Manager
//! ([`TOKEN_TARGET`]), shared by all Latinum apps.
//!
//! The password is the token (a fine-grained personal access token with *Contents: Read* for
//! the repositories); the user name does not matter. `cmdkey` and the Windows dialog store it as
//! UTF-16LE, other tools as UTF-8: both are accepted (`scry_secrets::credman::decode_blob`). It
//! is read again for every check, so a token stored later works without a restart.

use std::sync::Arc;

use scry_secrets::{CredentialStore, SecretString};

use crate::release::TOKEN_TARGET;
use crate::updater::{Problem, TokenSource};

/// Reads the token from a credential store (the Credential Manager in Scry).
#[derive(Debug, Clone)]
pub struct CredentialToken {
    store: Arc<dyn CredentialStore>,
}

impl CredentialToken {
    pub fn new(store: Arc<dyn CredentialStore>) -> Self {
        Self { store }
    }
}

impl TokenSource for CredentialToken {
    fn token(&self) -> Result<Option<SecretString>, Problem> {
        let secret = self.store.read(TOKEN_TARGET).map_err(|e| {
            Problem::new(
                "token-unreadable",
                format!("the token under {TOKEN_TARGET} cannot be read: {e}"),
            )
            .arg("target", TOKEN_TARGET)
            .arg("detail", e)
        })?;
        Ok(secret.and_then(|s| {
            let trimmed = s.expose().trim();
            (!trimmed.is_empty()).then(|| SecretString::new(trimmed))
        }))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use scry_secrets::MemoryStore;

    use super::*;

    #[test]
    fn the_token_is_read_trimmed_and_empty_means_none() {
        let store: Arc<dyn CredentialStore> = Arc::new(MemoryStore::new());
        let token = CredentialToken::new(store.clone());
        assert!(token.token().unwrap().is_none());
        store
            .write(TOKEN_TARGET, &SecretString::new(" github_pat_x \r\n"), None)
            .unwrap();
        assert_eq!(token.token().unwrap().unwrap().expose(), "github_pat_x");
        store
            .write(TOKEN_TARGET, &SecretString::new("  "), None)
            .unwrap();
        assert!(token.token().unwrap().is_none());
    }

    /// Reading and the app list agree: the entry the updater reads is in the app list of every
    /// configuration, with the update token's Vault source. Each listed entry holds its own name,
    /// so the value read names the entry the updater asked for.
    #[test]
    fn the_entry_read_is_in_the_app_list() {
        let config = scry_config::load_str("").config;
        let list = scry_secrets::app_list::AppList::from_config(&config, true);
        let store: Arc<dyn CredentialStore> = Arc::new(MemoryStore::new());
        for e in &list.credentials {
            store
                .write(&e.target, &SecretString::new(e.target.clone()), None)
                .unwrap();
        }
        let read = CredentialToken::new(store).token().unwrap().unwrap();
        let entry = list
            .credentials
            .iter()
            .find(|e| e.target == read.expose())
            .unwrap();
        let (mount, path, field) = scry_config::standard::UPDATE_TOKEN_SOURCE;
        assert_eq!(
            (
                entry.mount.as_str(),
                entry.path.as_str(),
                entry.field.as_str()
            ),
            (mount, path, field)
        );
    }
}
