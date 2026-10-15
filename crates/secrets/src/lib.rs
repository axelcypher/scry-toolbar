//! Secret resolution of Scry.
//!
//! Configuration fields that hold credentials contain a [`SecretRef`]. [`Secrets::resolve`]
//! turns it into a [`SecretString`] at the moment an integration needs it, so a locked Vault or a
//! missing credential only affects that integration and is reported next to it.

pub mod credman;
pub mod error;
pub mod secret;
pub mod vault;

use std::sync::Arc;

pub use credman::{CredentialInfo, CredentialStore, MemoryStore, platform_store};
pub use error::SecretError;
pub use scry_config::SecretRef;
pub use secret::SecretString;
pub use vault::{EnvLookup, VaultClient, VaultHealth};

/// Resolves secret references from the Credential Manager, Vault and the environment.
#[derive(Clone)]
pub struct Secrets {
    store: Arc<dyn CredentialStore>,
    vault: Result<Option<Arc<VaultClient>>, Arc<str>>,
    env: EnvLookup,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Secrets")
            .field("store", &self.store)
            .field("vault", &self.vault)
            .finish_non_exhaustive()
    }
}

impl Secrets {
    /// Creates the resolver. A Vault configuration that cannot be used (invalid TLS options)
    /// does not fail construction; references to Vault then report the reason.
    pub fn new(store: Arc<dyn CredentialStore>, vault: Option<&scry_config::Vault>) -> Self {
        let env: EnvLookup = Arc::new(|name| std::env::var(name).ok().filter(|v| !v.is_empty()));
        Self::with_env(store, vault, env)
    }

    /// Like [`Secrets::new`] with a custom environment lookup (tests).
    pub fn with_env(
        store: Arc<dyn CredentialStore>,
        vault: Option<&scry_config::Vault>,
        env: EnvLookup,
    ) -> Self {
        let vault = match vault {
            None => Ok(None),
            Some(cfg) => match VaultClient::new(cfg, store.clone(), env.clone()) {
                Ok(client) => Ok(Some(Arc::new(client))),
                Err(e) => {
                    tracing::warn!(error = %e, "Vault is configured but unusable");
                    Err(Arc::from(e.to_string()))
                }
            },
        };
        Self { store, vault, env }
    }

    /// The credential store, for writing secrets from the settings window or `scryctl`.
    pub fn store(&self) -> &Arc<dyn CredentialStore> {
        &self.store
    }

    /// The Vault client, if Vault is configured and usable.
    pub fn vault(&self) -> Option<&Arc<VaultClient>> {
        self.vault.as_ref().ok().and_then(Option::as_ref)
    }

    /// Resolves a reference. Empty values are an error: no integration accepts an empty
    /// credential, and an empty one usually means a forgotten placeholder.
    pub async fn resolve(&self, reference: &SecretRef) -> Result<SecretString, SecretError> {
        let value = match reference {
            SecretRef::CredMan { target } => self.store.read(target)?.ok_or_else(|| {
                SecretError::NotFound {
                    reference: reference.to_string(),
                    hint: format!(
                        " in the Credential Manager (store it with `scryctl secrets set {target}`)"
                    ),
                }
            })?,
            SecretRef::Env { name } => {
                (self.env)(name)
                    .map(SecretString::new)
                    .ok_or_else(|| SecretError::NotFound {
                        reference: reference.to_string(),
                        hint: " (the environment variable is not set for the Scry process)"
                            .to_owned(),
                    })?
            }
            SecretRef::Vault { mount, path, field } => match &self.vault {
                Ok(Some(v)) => v.read(mount, path, field).await?,
                Ok(None) => {
                    return Err(SecretError::VaultNotConfigured {
                        reference: reference.to_string(),
                    });
                }
                Err(reason) => {
                    return Err(SecretError::VaultLogin(format!(
                        "Vault is unusable: {reason}"
                    )));
                }
            },
        };
        if value.is_empty() {
            return Err(SecretError::Empty {
                reference: reference.to_string(),
            });
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use wiremock::matchers::{body_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn env(vars: &[(&str, &str)]) -> EnvLookup {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        Arc::new(move |n| map.get(n).cloned())
    }

    fn store_with(entries: &[(&str, &str)]) -> Arc<dyn CredentialStore> {
        let s = MemoryStore::new();
        for (k, v) in entries {
            s.write(k, &SecretString::new(*v), None).unwrap();
        }
        Arc::new(s)
    }

    fn vault_config(server: &MockServer, extra: &str) -> scry_config::Vault {
        let text = format!(
            "[vault]\nurl = \"{}\"\ntimeout = \"5s\"\n{extra}",
            server.uri()
        );
        let l = scry_config::load_str(&text);
        assert!(l.diagnostics.is_empty(), "{:?}", l.diagnostics);
        l.config.vault.unwrap()
    }

    fn r(s: &str) -> SecretRef {
        s.parse().unwrap()
    }

    #[tokio::test]
    async fn credman_and_env() {
        let s = Secrets::with_env(
            store_with(&[("scry/a", "1")]),
            None,
            env(&[("TOK", "2"), ("EMPTY", "")]),
        );
        assert_eq!(s.resolve(&r("credman:scry/a")).await.unwrap().expose(), "1");
        assert_eq!(s.resolve(&r("env:TOK")).await.unwrap().expose(), "2");
        let e = s.resolve(&r("credman:scry/missing")).await.unwrap_err();
        assert!(
            e.to_string().contains("scryctl secrets set scry/missing"),
            "{e}"
        );
        assert_eq!(
            s.resolve(&r("env:NOPE")).await.unwrap_err().code(),
            "not-found"
        );
        assert_eq!(
            s.resolve(&r("env:EMPTY")).await.unwrap_err().code(),
            "empty"
        );
        assert_eq!(
            s.resolve(&r("vault:kv/x#y")).await.unwrap_err().code(),
            "vault-not-configured"
        );
    }

    #[tokio::test]
    async fn vault_token_read_and_cache() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/kv/data/scry/proxmox"))
            .and(header("x-vault-token", "hvs.test"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"data": {"secret": "s3cr3t", "port": 8006, "blank": ""}, "metadata": {}}
            })))
            .expect(1)
            .mount(&server)
            .await;
        let cfg = vault_config(&server, "token = \"credman:scry/vault\"\n");
        let s = Secrets::with_env(
            store_with(&[("scry/vault", "hvs.test")]),
            Some(&cfg),
            env(&[]),
        );
        assert_eq!(
            s.resolve(&r("vault:kv/scry/proxmox#secret"))
                .await
                .unwrap()
                .expose(),
            "s3cr3t"
        );
        // Second field of the same secret comes from the cache (expect(1) above).
        assert_eq!(
            s.resolve(&r("vault:kv/data/scry/proxmox#port"))
                .await
                .unwrap()
                .expose(),
            "8006"
        );
        assert_eq!(
            s.resolve(&r("vault:kv/scry/proxmox#blank"))
                .await
                .unwrap_err()
                .code(),
            "empty"
        );
        let e = s
            .resolve(&r("vault:kv/scry/proxmox#nope"))
            .await
            .unwrap_err();
        assert!(e.to_string().contains("fields: blank, port, secret"), "{e}");
    }

    #[tokio::test]
    async fn vault_error_mapping() {
        let server = MockServer::start().await;
        Mock::given(path("/v1/kv/data/sealed"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        Mock::given(path("/v1/kv/data/denied"))
            .respond_with(
                ResponseTemplate::new(403)
                    .set_body_json(serde_json::json!({"errors": ["permission denied"]})),
            )
            .mount(&server)
            .await;
        Mock::given(path("/v1/kv/data/absent"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let cfg = vault_config(&server, "token = \"env:VT\"\ncache_ttl = \"0s\"\n");
        let s = Secrets::with_env(
            Arc::new(MemoryStore::new()),
            Some(&cfg),
            env(&[("VT", "t")]),
        );
        let sealed = s.resolve(&r("vault:kv/sealed#x")).await.unwrap_err();
        assert_eq!(sealed.code(), "vault-sealed");
        assert!(sealed.is_transient());
        assert_eq!(
            s.resolve(&r("vault:kv/denied#x")).await.unwrap_err().code(),
            "vault-forbidden"
        );
        let absent = s.resolve(&r("vault:kv/absent#x")).await.unwrap_err();
        assert!(absent.to_string().contains("KV v2 mount"), "{absent}");
    }

    #[tokio::test]
    async fn vault_token_missing_from_credman() {
        let server = MockServer::start().await;
        let cfg = vault_config(&server, "token = \"credman:scry/vault\"\n");
        let s = Secrets::with_env(Arc::new(MemoryStore::new()), Some(&cfg), env(&[]));
        let e = s.resolve(&r("vault:kv/x#y")).await.unwrap_err();
        assert!(
            e.to_string().contains("scryctl secrets set scry/vault"),
            "{e}"
        );
    }

    #[tokio::test]
    async fn approle_login_and_relogin_after_403() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/auth/approle/login"))
            .and(body_json(
                serde_json::json!({"role_id": "role", "secret_id": "sid"}),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "auth": {"client_token": "hvs.fresh", "lease_duration": 3600}
            })))
            .expect(2)
            .mount(&server)
            .await;
        // First read is denied (revoked token), the retry after a new login succeeds.
        Mock::given(method("GET"))
            .and(path("/v1/kv/data/app"))
            .respond_with(ResponseTemplate::new(403))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/kv/data/app"))
            .and(header("x-vault-token", "hvs.fresh"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"data": {"data": {"k": "v"}}})),
            )
            .mount(&server)
            .await;
        let cfg = vault_config(
            &server,
            "auth = \"approle\"\nrole_id = \"role\"\nsecret_id = \"credman:scry/sid\"\n",
        );
        let s = Secrets::with_env(store_with(&[("scry/sid", "sid")]), Some(&cfg), env(&[]));
        assert_eq!(s.resolve(&r("vault:kv/app#k")).await.unwrap().expose(), "v");
    }

    #[tokio::test]
    async fn nested_approle_mount_and_sensitive_token() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/auth/team/approle/login"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "auth": {"client_token": "hvs.nested", "lease_duration": 60}
            })))
            // The 403 below makes the client sign in once more.
            .expect(2)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/kv/data/app"))
            .and(header("x-vault-token", "hvs.nested"))
            .respond_with(
                ResponseTemplate::new(403)
                    .set_body_json(serde_json::json!({"errors": ["token hvs.nested denied"]})),
            )
            .mount(&server)
            .await;
        let cfg = vault_config(
            &server,
            "auth = \"approle\"\napprole_mount = \"team/approle\"\nrole_id = \"r\"\nsecret_id = \"env:SID\"\n",
        );
        let s = Secrets::with_env(
            Arc::new(MemoryStore::new()),
            Some(&cfg),
            env(&[("SID", "secret-id-123")]),
        );
        let e = s.resolve(&r("vault:kv/app#k")).await.unwrap_err();
        assert!(!format!("{e} {e:?}").contains("hvs.nested"));
    }
    #[tokio::test]
    async fn approle_rejected() {
        let server = MockServer::start().await;
        Mock::given(path("/v1/auth/approle/login"))
            .respond_with(
                ResponseTemplate::new(400)
                    .set_body_json(serde_json::json!({"errors": ["invalid role or secret ID"]})),
            )
            .mount(&server)
            .await;
        let cfg = vault_config(
            &server,
            "auth = \"approle\"\nrole_id = \"role\"\nsecret_id = \"env:SID\"\n",
        );
        let s = Secrets::with_env(
            Arc::new(MemoryStore::new()),
            Some(&cfg),
            env(&[("SID", "bad")]),
        );
        let e = s.resolve(&r("vault:kv/app#k")).await.unwrap_err();
        assert_eq!(e.code(), "vault-login");
        assert!(e.to_string().contains("invalid role or secret ID"), "{e}");
        assert!(
            !e.to_string().contains("bad"),
            "the secret id is not echoed"
        );
    }

    #[tokio::test]
    async fn health_reports_seal_state() {
        let server = MockServer::start().await;
        Mock::given(path("/v1/sys/health"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "initialized": true, "sealed": true, "standby": false, "version": "1.21.4"
            })))
            .mount(&server)
            .await;
        let cfg = vault_config(&server, "token = \"env:VT\"\n");
        let s = Secrets::with_env(Arc::new(MemoryStore::new()), Some(&cfg), env(&[]));
        let h = s.vault().unwrap().health().await.unwrap();
        assert!(h.sealed);
        assert_eq!(h.version.as_deref(), Some("1.21.4"));
    }
}
