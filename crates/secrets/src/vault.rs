//! HashiCorp Vault client for KV version 2 secrets.
//!
//! * Authentication with a token or AppRole; the credentials themselves come from the Credential
//!   Manager or the environment (never from Vault).
//! * Secrets are cached per path for `cache_ttl`, so the launcher does not hit Vault on every
//!   search. A sealed or unreachable Vault fails only the references that need it.
//! * An AppRole token is renewed by signing in again shortly before it expires, and once more
//!   when Vault answers 403 (the token may have been revoked).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use scry_config::{SecretRef, Vault as VaultConfig, VaultAuthMethod};
use scry_net::{ErrorKind, Http, HttpOptions, Method, NetError, RetryPolicy};
use serde::Deserialize;

use crate::credman::CredentialStore;
use crate::error::SecretError;
use crate::secret::SecretString;

/// Looks up environment variables (replaceable in tests).
pub type EnvLookup = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Health of a Vault server (`sys/health`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct VaultHealth {
    pub initialized: bool,
    pub sealed: bool,
    pub standby: bool,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug)]
struct Token {
    value: SecretString,
    /// `None` for tokens without a known lifetime (token auth).
    renew_at: Option<Instant>,
}

type Fields = Arc<HashMap<String, SecretString>>;

/// Client of one Vault server.
pub struct VaultClient {
    http: Http,
    config: VaultConfig,
    store: Arc<dyn CredentialStore>,
    env: EnvLookup,
    token: tokio::sync::Mutex<Option<Token>>,
    cache: Mutex<HashMap<String, (Instant, Fields)>>,
}

impl std::fmt::Debug for VaultClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultClient")
            .field("url", &self.config.url.to_string())
            .finish_non_exhaustive()
    }
}

impl VaultClient {
    pub fn new(
        config: &VaultConfig,
        store: Arc<dyn CredentialStore>,
        env: EnvLookup,
    ) -> Result<Self, SecretError> {
        let options = HttpOptions {
            timeout: config.timeout.get(),
            tls: config.tls.clone(),
            retry: RetryPolicy::default(),
            ..HttpOptions::default()
        };
        let http = Http::new("Vault", config.url.clone(), &options).map_err(SecretError::Vault)?;
        Ok(Self {
            http,
            config: config.clone(),
            store,
            env,
            token: tokio::sync::Mutex::new(None),
            cache: Mutex::new(HashMap::new()),
        })
    }

    /// Drops cached secrets and the current token (e.g. after the user changed a credential).
    pub async fn clear(&self) {
        self.cache.lock().clear();
        *self.token.lock().await = None;
    }

    /// Server health, without authentication.
    pub async fn health(&self) -> Result<VaultHealth, SecretError> {
        let mut url = self.http.url("v1/sys/health").map_err(SecretError::Vault)?;
        // Report every state with 200 so the body can be read.
        url.query_pairs_mut()
            .append_pair("standbyok", "true")
            .append_pair("sealedcode", "200")
            .append_pair("uninitcode", "200")
            .append_pair("perfstandbyok", "true");
        self.http
            .json(self.http.request_url(Method::GET, url))
            .await
            .map_err(SecretError::Vault)
    }

    /// Reads `field` of the KV v2 secret `mount/path`.
    pub async fn read(
        &self,
        mount: &str,
        path: &str,
        field: &str,
    ) -> Result<SecretString, SecretError> {
        let reference = SecretRef::Vault {
            mount: mount.to_owned(),
            path: path.to_owned(),
            field: field.to_owned(),
        }
        .to_string();
        let fields = self.fields(mount, path, &reference).await?;
        match fields.get(field) {
            Some(v) if v.is_empty() => Err(SecretError::Empty { reference }),
            Some(v) => Ok(v.clone()),
            None => {
                let mut names: Vec<&str> = fields.keys().map(String::as_str).collect();
                names.sort_unstable();
                Err(SecretError::MissingField {
                    reference,
                    field: field.to_owned(),
                    available: if names.is_empty() {
                        "none".to_owned()
                    } else {
                        names.join(", ")
                    },
                })
            }
        }
    }

    async fn fields(
        &self,
        mount: &str,
        path: &str,
        reference: &str,
    ) -> Result<Fields, SecretError> {
        let key = format!("{mount}/{path}");
        let ttl = self.config.cache_ttl.get();
        if let Some((at, fields)) = self.cache.lock().get(&key)
            && at.elapsed() < ttl
        {
            return Ok(fields.clone());
        }
        let fields = match self.fetch(mount, path, reference).await {
            // A revoked or expired token: sign in again once.
            Err(SecretError::VaultForbidden { .. })
                if self.config.auth == VaultAuthMethod::Approle =>
            {
                *self.token.lock().await = None;
                self.fetch(mount, path, reference).await?
            }
            other => other?,
        };
        if !ttl.is_zero() {
            self.cache
                .lock()
                .insert(key, (Instant::now(), fields.clone()));
        }
        Ok(fields)
    }

    async fn fetch(&self, mount: &str, path: &str, reference: &str) -> Result<Fields, SecretError> {
        let token = self.token().await?;
        let mut url = self.http.url("v1/").map_err(SecretError::Vault)?;
        {
            let mut segments = url.path_segments_mut().map_err(|()| {
                SecretError::Vault(NetError::Config("Vault URL cannot have a path".to_owned()))
            })?;
            segments.pop_if_empty().push(mount).push("data");
            for seg in path.split('/').filter(|s| !s.is_empty()) {
                segments.push(seg);
            }
        }
        let request = self
            .authorize(self.http.request_url(Method::GET, url), &token)
            .map_err(SecretError::Vault)?;
        let response: KvResponse = match self.http.json(request).await {
            Ok(r) => r,
            Err(e) => return Err(self.map_error(e, mount, path, reference)),
        };
        let fields = response
            .data
            .data
            .unwrap_or_default()
            .into_iter()
            .map(|(k, v)| {
                let text = match v {
                    serde_json::Value::String(s) => s,
                    serde_json::Value::Null => String::new(),
                    other => other.to_string(),
                };
                (k, SecretString::new(text))
            })
            .collect();
        Ok(Arc::new(fields))
    }

    fn map_error(&self, e: NetError, mount: &str, path: &str, reference: &str) -> SecretError {
        match (&e, e.kind()) {
            (NetError::Status { status: 503, .. }, _) => SecretError::VaultSealed,
            (_, ErrorKind::Forbidden | ErrorKind::Unauthorized) => SecretError::VaultForbidden {
                path: format!("{mount}/data/{path}"),
            },
            (_, ErrorKind::NotFound) => SecretError::NotFound {
                reference: reference.to_owned(),
                hint: format!(
                    " (looked for KV v2 secret {mount}/data/{path}; is `{mount}` a KV v2 mount?)"
                ),
            },
            _ => SecretError::Vault(e),
        }
    }

    fn authorize(
        &self,
        request: scry_net::RequestBuilder,
        token: &SecretString,
    ) -> Result<scry_net::RequestBuilder, NetError> {
        let request = self
            .http
            .secret_header(request, "X-Vault-Token", token.expose())?;
        Ok(match &self.config.namespace {
            Some(ns) => request.header("X-Vault-Namespace", ns),
            None => request,
        })
    }

    /// The current token, signing in when needed.
    async fn token(&self) -> Result<SecretString, SecretError> {
        let mut slot = self.token.lock().await;
        if let Some(t) = slot.as_ref()
            && t.renew_at.is_none_or(|at| Instant::now() < at)
        {
            return Ok(t.value.clone());
        }
        let token = match self.config.auth {
            VaultAuthMethod::Token => {
                let r = self
                    .config
                    .token
                    .as_ref()
                    .ok_or_else(|| SecretError::VaultLogin("no token configured".to_owned()))?;
                Token {
                    value: self.local(r)?,
                    renew_at: None,
                }
            }
            VaultAuthMethod::Approle => self.approle_login().await?,
        };
        let value = token.value.clone();
        *slot = Some(token);
        Ok(value)
    }

    async fn approle_login(&self) -> Result<Token, SecretError> {
        let role_id = self
            .config
            .role_id
            .clone()
            .ok_or_else(|| SecretError::VaultLogin("no role_id configured".to_owned()))?;
        let secret_ref = self
            .config
            .secret_id
            .as_ref()
            .ok_or_else(|| SecretError::VaultLogin("no secret_id configured".to_owned()))?;
        let secret_id = self.local(secret_ref)?;
        let mut url = self.http.url("v1/auth/").map_err(SecretError::Vault)?;
        {
            let mut segments = url.path_segments_mut().map_err(|()| {
                SecretError::Vault(NetError::Config("Vault URL cannot have a path".to_owned()))
            })?;
            segments.pop_if_empty();
            // Nested mounts ("team/approle") are separate path segments.
            for seg in self
                .config
                .approle_mount
                .split('/')
                .filter(|s| !s.is_empty())
            {
                segments.push(seg);
            }
            segments.push("login");
        }
        self.http
            .set_secret("approle-secret-id", secret_id.expose());
        // Serialised straight from borrowed strings (no intermediate JSON value holding a copy);
        // the buffer is handed to the HTTP stack, which does not wipe its own copies.
        #[derive(serde::Serialize)]
        struct Login<'a> {
            role_id: &'a str,
            secret_id: &'a str,
        }
        let body = serde_json::to_vec(&Login {
            role_id: &role_id,
            secret_id: secret_id.expose(),
        })
        .map_err(|e| SecretError::VaultLogin(e.to_string()))?;
        let mut request = self
            .http
            .request_url(Method::POST, url)
            .header(scry_net::header::CONTENT_TYPE, "application/json")
            .body(body);
        if let Some(ns) = &self.config.namespace {
            request = request.header("X-Vault-Namespace", ns);
        }
        let response: LoginResponse = self.http.json(request).await.map_err(|e| match e {
            NetError::Status { status: 503, .. } => SecretError::VaultSealed,
            NetError::Status {
                status: 400,
                ref detail,
                ..
            } => SecretError::VaultLogin(detail.clone()),
            other if other.kind() == ErrorKind::Forbidden => {
                SecretError::VaultLogin("role id or secret id rejected".to_owned())
            }
            other => SecretError::Vault(other),
        })?;
        let lease = Duration::from_secs(response.auth.lease_duration);
        // Renew at 80 % of the lease, at least 5 s before it ends.
        let renew_at = (!lease.is_zero()).then(|| {
            let margin = (lease / 5).max(Duration::from_secs(5)).min(lease);
            Instant::now() + (lease - margin)
        });
        Ok(Token {
            value: SecretString::new(response.auth.client_token),
            renew_at,
        })
    }

    /// Resolves a credential of Vault itself (Credential Manager or environment).
    fn local(&self, r: &SecretRef) -> Result<SecretString, SecretError> {
        match r {
            SecretRef::CredMan { target } => {
                self.store
                    .read(target)?
                    .ok_or_else(|| SecretError::NotFound {
                        reference: r.to_string(),
                        hint: format!(" (store it as {target} on the settings page Credentials)"),
                    })
            }
            SecretRef::Env { name } => {
                (self.env)(name)
                    .map(SecretString::new)
                    .ok_or_else(|| SecretError::NotFound {
                        reference: r.to_string(),
                        hint: " (environment variable not set)".to_owned(),
                    })
            }
            SecretRef::Vault { .. } => Err(SecretError::VaultLogin(
                "the Vault credentials cannot come from Vault itself".to_owned(),
            )),
        }
    }
}

#[derive(Deserialize)]
struct KvResponse {
    data: KvData,
}

#[derive(Deserialize)]
struct KvData {
    /// `null` for a deleted version.
    data: Option<HashMap<String, serde_json::Value>>,
}

#[derive(Deserialize)]
struct LoginResponse {
    auth: LoginAuth,
}

#[derive(Deserialize)]
struct LoginAuth {
    client_token: String,
    #[serde(default)]
    lease_duration: u64,
}
