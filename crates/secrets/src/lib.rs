//! Secret resolution of Scry.
//!
//! Configuration fields that hold credentials contain a [`SecretRef`]. [`Secrets::resolve`]
//! turns it into a [`SecretString`] at the moment an integration needs it, so a locked Vault or a
//! missing credential only affects that integration and is reported next to it.
//!
//! Credential fields of integrations go through [`Secrets::resolve_field`]: an empty field reads
//! the standard entry of the Credential Manager, a `vault:` reference the entry named after it,
//! and a `credman:` name under the rule (`credman:apps/<path>/<FIELD>`) that entry (see
//! [`scry_config::standard`]); Castellan fills all of them from Vault. Only while such an entry is
//! missing and `[vault]` is configured does Scry still read Vault itself (deprecated; recorded in
//! [`Secrets::legacy_reads`] after a successful read). Fields of a credential conflict
//! ([`scry_config::standard::Conflict`]) are refused. [`app_list`] writes the list of these
//! entries for Castellan.

pub mod app_list;
pub mod credman;
pub mod error;
pub mod secret;
pub mod vault;

use std::collections::BTreeSet;
use std::sync::Arc;

use parking_lot::Mutex;
use scry_config::standard::{self, VaultSource};

pub use credman::{
    CredentialInfo, CredentialStore, MemoryStore, SCRY_PREFIX, SCRY_USER, platform_store,
    scry_target,
};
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
    legacy: Arc<Mutex<BTreeSet<LegacyRead>>>,
    /// Entry names (lower case) of credential conflicts; fields naming them are refused.
    conflicts: Arc<BTreeSet<String>>,
}

/// A `vault:` reference Scry read from Vault itself because its Credential Manager entry was
/// missing (deprecated; shown as a diagnostic).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LegacyRead {
    /// The reference as written (`vault:apps/server/k3s/api-scry#TOKEN`).
    pub reference: String,
    /// The entry Castellan would fill, if the reference can be named in the Credential Manager.
    pub target: Option<String>,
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
        Self {
            store,
            vault,
            env,
            legacy: Arc::default(),
            conflicts: Arc::default(),
        }
    }

    /// The resolver for `config`: its `[vault]` section, and the fields of its credential
    /// conflicts refused (see [`Secrets::with_conflicts`]).
    pub fn for_config(store: Arc<dyn CredentialStore>, config: &scry_config::Config) -> Self {
        Self::new(store, config.vault.as_ref()).with_conflicts(&standard::conflicts(config))
    }

    /// Refuses the fields of `conflicts` in [`Secrets::resolve_field`]
    /// ([`SecretError::Conflict`]): their entry could hold the value of another Vault source.
    #[must_use]
    pub fn with_conflicts(mut self, conflicts: &[standard::Conflict]) -> Self {
        self.conflicts = Arc::new(
            conflicts
                .iter()
                .map(|c| c.target.to_ascii_lowercase())
                .collect(),
        );
        self
    }

    /// The credential store, for writing secrets from the settings window or `scryctl`.
    pub fn store(&self) -> &Arc<dyn CredentialStore> {
        &self.store
    }

    /// The Vault client, if Vault is configured and usable.
    pub fn vault(&self) -> Option<&Arc<VaultClient>> {
        self.vault.as_ref().ok().and_then(Option::as_ref)
    }

    /// `vault:` references read from Vault itself since this resolver was created.
    pub fn legacy_reads(&self) -> Vec<LegacyRead> {
        self.legacy.lock().iter().cloned().collect()
    }

    /// Resolves the credential field `field` of the integration instance `kind`/`name`:
    ///
    /// - empty (`None`): the standard entry of the Credential Manager;
    /// - `vault:`: the entry named after the reference; only if it is missing and `[vault]` is
    ///   configured, Vault itself (deprecated, see [`Secrets::legacy_reads`]); if that fails as
    ///   well, [`SecretError::VaultFallback`] names the missing entry first;
    /// - `credman:` with a name under the rule ([`standard::credman_source`]): that entry, like the
    ///   standard (Castellan fills it; never Vault itself);
    /// - other `credman:` names and `env:`: as [`Secrets::resolve`].
    ///
    /// A missing entry is [`SecretError::Missing`], naming the entry and its Vault source. An
    /// entry of a credential conflict is [`SecretError::Conflict`] and is not read.
    pub async fn resolve_field(
        &self,
        kind: &str,
        name: &str,
        field: &str,
        reference: Option<&SecretRef>,
    ) -> Result<SecretString, SecretError> {
        let Some(reference) = reference else {
            let source = standard::default_source(kind, name, field).ok_or_else(|| {
                SecretError::NoDefault {
                    field: field.to_owned(),
                }
            })?;
            self.check_conflict(&source)?;
            return self.read_entry(&source)?.ok_or_else(|| missing(&source));
        };
        if let SecretRef::CredMan { target } = reference
            && let Some(source) = standard::credman_source(target)
        {
            self.check_conflict(&source)?;
            return self.read_entry(&source)?.ok_or_else(|| missing(&source));
        }
        if !matches!(reference, SecretRef::Vault { .. }) {
            return self.resolve(reference).await;
        }
        let source = standard::vault_source(reference);
        if let Some(source) = &source {
            self.check_conflict(source)?;
            if let Some(value) = self.read_entry(source)? {
                return Ok(value);
            }
        }
        let entry = match &source {
            Some(source) => missing(source),
            None => SecretError::NoTarget {
                reference: reference.to_string(),
            },
        };
        if matches!(self.vault, Ok(None)) {
            return Err(entry);
        }
        // Transition: Vault itself. If it fails too, the entry is still the way to fix it.
        let value =
            self.resolve(reference)
                .await
                .map_err(|vault_error| SecretError::VaultFallback {
                    entry: Box::new(entry),
                    vault_error: Box::new(vault_error),
                })?;
        let read = LegacyRead {
            reference: reference.to_string(),
            target: source.as_ref().map(VaultSource::target),
        };
        if self.legacy.lock().insert(read) {
            tracing::warn!(
                %reference,
                "read directly from Vault because its Credential Manager entry is missing (deprecated)"
            );
        }
        Ok(value)
    }

    /// [`SecretError::Conflict`] if the entry of `source` belongs to a credential conflict.
    fn check_conflict(&self, source: &VaultSource) -> Result<(), SecretError> {
        let target = source.target();
        if self.conflicts.contains(&target.to_ascii_lowercase()) {
            return Err(SecretError::Conflict { target });
        }
        Ok(())
    }

    /// The value of a Credential Manager entry under the shared rule, without a trailing line
    /// break; `Ok(None)` if there is no such entry.
    fn read_entry(&self, source: &VaultSource) -> Result<Option<SecretString>, SecretError> {
        let target = source.target();
        let Some(value) = self.store.read(&target)? else {
            return Ok(None);
        };
        let trimmed = value.expose().trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            return Err(SecretError::Empty { reference: target });
        }
        Ok(Some(if trimmed.len() == value.expose().len() {
            value
        } else {
            SecretString::new(trimmed)
        }))
    }

    /// Resolves a reference. Empty values are an error: no integration accepts an empty
    /// credential, and an empty one usually means a forgotten placeholder.
    pub async fn resolve(&self, reference: &SecretRef) -> Result<SecretString, SecretError> {
        let value = match reference {
            SecretRef::CredMan { target } => self.store.read(target)?.ok_or_else(|| {
                SecretError::NotFound {
                    reference: reference.to_string(),
                    hint: format!(
                        " in the Windows Credential Manager (store it as {target} on the settings page Credentials)"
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

/// The error of a missing entry under the shared rule.
fn missing(source: &VaultSource) -> SecretError {
    SecretError::Missing {
        target: source.target(),
        vault: source.display(),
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
        assert!(e.to_string().contains("store it as scry/missing"), "{e}");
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
        assert!(e.to_string().contains("store it as scry/vault"), "{e}");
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
    async fn empty_fields_read_the_standard_entry() {
        let s = Secrets::with_env(
            store_with(&[
                ("apps/server/proxmox/api-scry/TOKEN_SECRET", "px-secret\r\n"),
                ("apps/server/nas/api-scry/USERNAME", "scry"),
                ("apps/server/blank/api-scry/TOKEN", "\n"),
            ]),
            None,
            env(&[]),
        );
        let v = s
            .resolve_field("proxmox", "cluster", "token_secret", None)
            .await
            .unwrap();
        assert_eq!(
            v.expose(),
            "px-secret",
            "the line break at the end is removed"
        );
        let user = s
            .resolve_field("synology", "nas", "username", None)
            .await
            .unwrap();
        assert_eq!(user.expose(), "scry");
        let e = s
            .resolve_field("pbs", "backup", "token_secret", None)
            .await
            .unwrap_err();
        assert_eq!(e.code(), "missing");
        assert_eq!(
            e.to_string(),
            "The entry \"apps/server/pbs/api-scry/TOKEN_SECRET\" is missing from the Windows \
             Credential Manager. Castellan creates it from Vault \
             (apps/server/pbs/api-scry#TOKEN_SECRET); without Castellan, store it by hand under \
             Settings › Credentials."
        );
        assert_eq!(
            s.resolve_field("kubernetes", "blank", "token", None)
                .await
                .unwrap_err()
                .code(),
            "empty"
        );
        // No standard: a name that cannot be part of a path, or a field without one.
        assert_eq!(
            s.resolve_field("kubernetes", "..", "token", None)
                .await
                .unwrap_err()
                .code(),
            "no-default"
        );
        assert_eq!(
            s.resolve_field("glances", "nas", "password", None)
                .await
                .unwrap_err()
                .code(),
            "no-default"
        );
    }

    #[tokio::test]
    async fn vault_references_read_their_entry_without_vault() {
        let s = Secrets::with_env(
            store_with(&[("kv/scry/k3s/token", "k3s-token"), ("scry/x", "1")]),
            None,
            env(&[("T", "2")]),
        );
        let f = |r: &str| r.parse::<SecretRef>().unwrap();
        let k = f("vault:kv/scry/k3s#token");
        assert_eq!(
            s.resolve_field("kubernetes", "k3s", "token", Some(&k))
                .await
                .unwrap()
                .expose(),
            "k3s-token"
        );
        let missing = f("vault:kv/scry/argo#token");
        let e = s
            .resolve_field("argocd", "argo", "token", Some(&missing))
            .await
            .unwrap_err();
        assert_eq!(e.code(), "missing");
        assert!(e.to_string().contains("\"kv/scry/argo/token\""), "{e}");
        assert!(e.to_string().contains("(kv/scry/argo#token)"), "{e}");
        let unnamed = f("vault:kv/scry argo#token");
        assert_eq!(
            s.resolve_field("argocd", "argo", "token", Some(&unnamed))
                .await
                .unwrap_err()
                .code(),
            "no-target"
        );
        // credman: and env: as before.
        let c = f("credman:scry/x");
        assert_eq!(
            s.resolve_field("argocd", "a", "token", Some(&c))
                .await
                .unwrap()
                .expose(),
            "1"
        );
        let v = f("env:T");
        assert_eq!(
            s.resolve_field("argocd", "a", "token", Some(&v))
                .await
                .unwrap()
                .expose(),
            "2"
        );
        assert!(s.legacy_reads().is_empty());
    }

    /// A `credman:` name under the rule is read like the standard: its entry, trimmed; a missing
    /// one names the Vault source Castellan fills it from, and Vault itself is never read.
    #[tokio::test]
    async fn credman_names_under_the_rule_read_their_entry_like_the_standard() {
        let server = MockServer::start().await;
        let cfg = vault_config(&server, "token = \"env:VT\"");
        let s = Secrets::with_env(
            store_with(&[(
                "apps/extern/github/latinum-releases-read/TOKEN",
                "gh-token\r\n",
            )]),
            Some(&cfg),
            env(&[("VT", "vault-token")]),
        );
        let gh = r("credman:apps/extern/github/latinum-releases-read/TOKEN");
        assert_eq!(
            s.resolve_field("github", "gh", "token", Some(&gh))
                .await
                .unwrap()
                .expose(),
            "gh-token"
        );
        let absent = r("credman:apps/server/gitea/api-scry/TOKEN");
        let e = s
            .resolve_field("gitea", "git", "token", Some(&absent))
            .await
            .unwrap_err();
        assert_eq!(e.code(), "missing");
        assert!(
            e.to_string().contains("(apps/server/gitea/api-scry#TOKEN)"),
            "{e}"
        );
        // Never Vault itself, not even with `[vault]` configured.
        assert!(
            server
                .received_requests()
                .await
                .unwrap_or_default()
                .is_empty()
        );
        assert!(s.legacy_reads().is_empty());
        // Other names are kept by hand, as before.
        let e = s
            .resolve_field("gitea", "git", "token", Some(&r("credman:scry/gitea")))
            .await
            .unwrap_err();
        assert_eq!(e.code(), "not-found");
    }

    /// While an entry is missing and `[vault]` is configured, Vault is read directly; an entry
    /// that exists wins, and a default never goes to Vault.
    #[tokio::test]
    async fn vault_is_read_directly_only_as_a_transition() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/kv/data/scry/argo"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"data": {"token": "from-vault"}}
            })))
            .expect(1)
            .mount(&server)
            .await;
        let cfg = vault_config(&server, "token = \"env:VT\"\n");
        let s = Secrets::with_env(
            store_with(&[("kv/scry/k3s/token", "from-credman")]),
            Some(&cfg),
            env(&[("VT", "t")]),
        );
        let f = |r: &str| r.parse::<SecretRef>().unwrap();
        let k = f("vault:kv/scry/k3s#token");
        assert_eq!(
            s.resolve_field("kubernetes", "k3s", "token", Some(&k))
                .await
                .unwrap()
                .expose(),
            "from-credman"
        );
        let a = f("vault:kv/scry/argo#token");
        assert_eq!(
            s.resolve_field("argocd", "argo", "token", Some(&a))
                .await
                .unwrap()
                .expose(),
            "from-vault"
        );
        assert_eq!(
            s.legacy_reads(),
            [LegacyRead {
                reference: "vault:kv/scry/argo#token".into(),
                target: Some("kv/scry/argo/token".into()),
            }]
        );
        // The standard never asks Vault (the mock would see a second request).
        let e = s
            .resolve_field("argocd", "argo", "token", None)
            .await
            .unwrap_err();
        assert_eq!(e.code(), "missing");
        assert!(!format!("{e} {e:?}").contains("from-vault"));
    }

    /// P1v3-N1: if Vault fails during the transition, the error names the missing entry (and
    /// Castellan) first and keeps Vault's reason and whether a retry may help; nothing is
    /// recorded as read from Vault.
    #[tokio::test]
    async fn a_failed_transition_still_names_the_missing_entry() {
        let server = MockServer::start().await;
        Mock::given(path("/v1/apps/data/server/argocd/api-scry"))
            .respond_with(
                ResponseTemplate::new(403)
                    .set_body_json(serde_json::json!({"errors": ["permission denied"]})),
            )
            .mount(&server)
            .await;
        Mock::given(path("/v1/kv/data/sealed"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        let cfg = vault_config(&server, "token = \"env:VT\"\ncache_ttl = \"0s\"\n");
        let s = Secrets::with_env(
            Arc::new(MemoryStore::new()),
            Some(&cfg),
            env(&[("VT", "t")]),
        );
        let denied = r("vault:apps/server/argocd/api-scry#TOKEN");
        let e = s
            .resolve_field("argocd", "argo", "token", Some(&denied))
            .await
            .unwrap_err();
        assert_eq!(e.code(), "missing");
        assert!(!e.is_transient());
        let text = e.to_string();
        assert!(
            text.starts_with(
                "The entry \"apps/server/argocd/api-scry/TOKEN\" is missing from the Windows \
                 Credential Manager. Castellan creates it from Vault"
            ),
            "{text}"
        );
        assert!(
            text.ends_with(
                "Reading Vault directly (deprecated) failed as well: Vault denied access to \
                 apps/data/server/argocd/api-scry: the token's policy lacks read permission"
            ),
            "{text}"
        );
        let sealed = s
            .resolve_field("argocd", "argo", "token", Some(&r("vault:kv/sealed#x")))
            .await
            .unwrap_err();
        assert_eq!(sealed.code(), "missing");
        assert!(sealed.is_transient(), "Scry retries a sealed Vault");
        let unnamed = s
            .resolve_field("argocd", "argo", "token", Some(&r("vault:kv/sealed x#y")))
            .await
            .unwrap_err();
        assert_eq!(unnamed.code(), "no-target");
        assert!(unnamed.to_string().contains("failed as well"), "{unnamed}");
        assert!(s.legacy_reads().is_empty(), "{:?}", s.legacy_reads());
    }

    /// P1v3-N3: fields of a credential conflict are refused, also the one whose spelling the
    /// entry happens to have, and also while `[vault]` is configured; other fields still read.
    #[tokio::test]
    async fn fields_of_a_conflict_are_refused() {
        let l = scry_config::load_str(
            r#"
[[integrations.argocd]]
name = "a"
url = "https://a.example.internal"
token = "vault:apps/server/team/api-scry#TOKEN"

[[integrations.argocd]]
name = "b"
url = "https://b.example.internal"
token = "vault:apps/server/Team/api-scry#TOKEN"

[[integrations.kubernetes]]
name = "TEAM"
url = "https://k3s.example.internal:6443"
"#,
        );
        let server = MockServer::start().await;
        let cfg = vault_config(&server, "token = \"env:VT\"\n");
        let s = Secrets::with_env(
            store_with(&[
                ("apps/server/team/api-scry/TOKEN", "token-of-a"),
                ("apps/server/argocd/api-scry/TOKEN", "argo"),
            ]),
            Some(&cfg),
            env(&[("VT", "t")]),
        )
        .with_conflicts(&standard::conflicts(&l.config));
        for (name, reference) in [
            ("a", l.config.integrations.argocd[0].token.as_ref()),
            ("b", l.config.integrations.argocd[1].token.as_ref()),
            ("TEAM", None),
        ] {
            let kind = if name == "TEAM" {
                "kubernetes"
            } else {
                "argocd"
            };
            let e = s
                .resolve_field(kind, name, "token", reference)
                .await
                .unwrap_err();
            assert_eq!(e.code(), "conflict", "{name}");
            assert!(!format!("{e} {e:?}").contains("token-of-a"));
        }
        // Not part of the conflict: read as usual.
        assert_eq!(
            s.resolve_field("argocd", "x", "token", None)
                .await
                .unwrap()
                .expose(),
            "argo"
        );
        // A resolver without the conflicts of a configuration refuses nothing.
        let plain = Secrets::with_env(
            store_with(&[("apps/server/team/api-scry/TOKEN", "token-of-a")]),
            None,
            env(&[]),
        );
        assert!(
            plain
                .resolve_field(
                    "argocd",
                    "a",
                    "token",
                    l.config.integrations.argocd[0].token.as_ref()
                )
                .await
                .is_ok()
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
