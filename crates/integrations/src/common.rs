//! What every integration needs: its HTTP client, its provider description, a cache for its
//! inventory and the mapping of errors.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use parking_lot::Mutex;
use scry_config::{AccessMode, CommonFields, HttpUrl, SecretRef};
use scry_core::{Icon, ProviderError, ProviderInfo};
use scry_net::{Http, HttpOptions, RetryPolicy};
use scry_secrets::{SecretString, Secrets};
use tokio::time::Instant;

/// Shared by the integrations of one configuration.
#[derive(Clone)]
pub struct Ctx {
    pub secrets: Secrets,
    /// Texts for the user in German (else English).
    pub german: bool,
}

impl std::fmt::Debug for Ctx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ctx")
            .field("german", &self.german)
            .finish_non_exhaustive()
    }
}

impl Ctx {
    /// German or English.
    pub fn tr<'a>(&self, de: &'a str, en: &'a str) -> &'a str {
        if self.german { de } else { en }
    }

    /// Resolves a credential of the configuration.
    pub async fn secret(&self, reference: &SecretRef) -> Result<SecretString, ProviderError> {
        self.secrets
            .resolve(reference)
            .await
            .map_err(ProviderError::from)
    }
}

/// Static facts of an integration type.
#[derive(Debug, Clone, Copy)]
pub struct Kind {
    /// Type key in the configuration (`proxmox`).
    pub key: &'static str,
    /// Display name of the system ("Proxmox VE").
    pub label: &'static str,
    /// Default keyword of the type.
    pub keyword: &'static str,
    /// Icon of the type (`Icon::Builtin`).
    pub icon: &'static str,
    /// Default request timeout.
    pub timeout: Duration,
    /// Default status poll interval.
    pub poll: Duration,
    /// How long an inventory (the list of VMs, stacks, …) is used before it is fetched again.
    pub inventory_ttl: Duration,
}

/// The provider id of an instance: `<type>.<name>` (`proxmox.cluster`).
pub fn provider_id(kind: &Kind, name: &str) -> String {
    format!("{}.{}", kind.key, name)
}

/// The display name of an instance: "Proxmox VE cluster".
pub fn display_name(kind: &Kind, name: &str) -> String {
    format!("{} {name}", kind.label)
}

/// The provider description of an instance: remote, with the instance's keyword and mode.
pub fn provider_info(kind: &Kind, common: &CommonFields<'_>) -> ProviderInfo {
    ProviderInfo::remote(
        provider_id(kind, common.name),
        display_name(kind, common.name),
    )
    .keyword(common.keyword.unwrap_or(kind.keyword))
    .mode(common.mode)
    .icon(Icon::Builtin(kind.icon.to_owned()))
}

/// Whether actions that change something are allowed for the instance.
pub fn writable(common: &CommonFields<'_>) -> bool {
    common.mode == AccessMode::Full
}

/// The HTTP client of an instance: its address, TLS options and timeout. Reads are retried on
/// transient failures.
pub fn http(kind: &Kind, common: &CommonFields<'_>, url: &HttpUrl) -> Result<Http, ProviderError> {
    client(kind, common, url, RetryPolicy::default())
}

/// A client for health checks: no retries, the hub confirms a failure over two polls itself,
/// and a retried check would only report a dead system later.
pub fn check_http(
    kind: &Kind,
    common: &CommonFields<'_>,
    url: &HttpUrl,
) -> Result<Http, ProviderError> {
    client(kind, common, url, RetryPolicy::NONE)
}

fn client(
    kind: &Kind,
    common: &CommonFields<'_>,
    url: &HttpUrl,
    retry: RetryPolicy,
) -> Result<Http, ProviderError> {
    let options = HttpOptions {
        timeout: common.timeout.map_or(kind.timeout, |d| d.get()),
        tls: common.tls.clone(),
        retry,
        ..HttpOptions::default()
    };
    Http::new(display_name(kind, common.name), url.clone(), &options).map_err(ProviderError::from)
}

/// The `Authorization` value for HTTP Basic (`Basic base64(user:password)`), encoded straight
/// into a value that is zeroed when dropped.
pub fn basic_auth(user: &str, password: &str) -> SecretString {
    let pair = SecretString::new(format!("{user}:{password}"));
    let mut value = String::with_capacity(6 + pair.expose().len().div_ceil(3) * 4);
    value.push_str("Basic ");
    STANDARD.encode_string(pair.expose(), &mut value);
    SecretString::new(value)
}

/// The poll interval of an instance.
pub fn poll_interval(kind: &Kind, common: &CommonFields<'_>) -> Duration {
    common.poll_interval.map_or(kind.poll, |d| d.get())
}

/// An inventory that is fetched again when it is older than its time to live. Fetches never run
/// twice at once; a failed fetch keeps serving the previous value for a while.
pub struct Cache<T> {
    ttl: Duration,
    value: Mutex<Option<(Instant, Arc<T>)>>,
    fetching: tokio::sync::Mutex<()>,
}

impl<T> std::fmt::Debug for Cache<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cache")
            .field("ttl", &self.ttl)
            .finish_non_exhaustive()
    }
}

/// How much older than its time to live a value may be when a fetch fails.
const STALE_FACTOR: u32 = 10;

impl<T: Send + Sync> Cache<T> {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            value: Mutex::new(None),
            fetching: tokio::sync::Mutex::new(()),
        }
    }

    fn fresh(&self) -> Option<Arc<T>> {
        self.value
            .lock()
            .as_ref()
            .filter(|(at, _)| at.elapsed() < self.ttl)
            .map(|(_, v)| v.clone())
    }

    /// The value, fetched with `fetch` if it is missing or too old.
    pub async fn get<F, Fut>(&self, fetch: F) -> Result<Arc<T>, ProviderError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, ProviderError>>,
    {
        if let Some(v) = self.fresh() {
            return Ok(v);
        }
        let _one = self.fetching.lock().await;
        // Someone else may have fetched it while we waited.
        if let Some(v) = self.fresh() {
            return Ok(v);
        }
        match fetch().await {
            Ok(v) => {
                let v = Arc::new(v);
                *self.value.lock() = Some((Instant::now(), v.clone()));
                Ok(v)
            }
            Err(e) => {
                let stale = self
                    .value
                    .lock()
                    .as_ref()
                    .filter(|(at, _)| at.elapsed() < self.ttl * STALE_FACTOR)
                    .map(|(_, v)| v.clone());
                match stale {
                    Some(v) => {
                        tracing::debug!(error = %e, "fetch failed; using the previous inventory");
                        Ok(v)
                    }
                    None => Err(e),
                }
            }
        }
    }

    /// Forgets the value (after an action changed the system).
    pub fn invalidate(&self) {
        *self.value.lock() = None;
    }
}

/// Bytes in binary units: "1.5 GiB" / "1,5 GiB".
pub fn bytes(n: u64, german: bool) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    #[allow(clippy::cast_precision_loss)]
    let mut v = n as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    let text = if unit == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    };
    if german { text.replace('.', ",") } else { text }
}

/// A share as percent, e.g. 0.923 → "92 %".
pub fn percent(part: f64, german: bool) -> String {
    let p = (part * 100.0).round();
    if german {
        format!("{p} %")
    } else {
        format!("{p}%")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[tokio::test(start_paused = true)]
    async fn cache_fetches_when_stale_and_serves_old_values_on_failure() {
        let cache: Cache<u32> = Cache::new(Duration::from_secs(10));
        let calls = AtomicU32::new(0);
        let fetch = |ok: bool| {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            async move {
                if ok {
                    Ok(n)
                } else {
                    Err(ProviderError::failed("down"))
                }
            }
        };
        assert_eq!(*cache.get(|| fetch(true)).await.unwrap(), 0);
        assert_eq!(*cache.get(|| fetch(true)).await.unwrap(), 0, "fresh");
        tokio::time::advance(Duration::from_secs(11)).await;
        assert_eq!(
            *cache.get(|| fetch(true)).await.unwrap(),
            2 - 1,
            "fetched again"
        );
        tokio::time::advance(Duration::from_secs(11)).await;
        assert_eq!(
            *cache.get(|| fetch(false)).await.unwrap(),
            1,
            "old value while it fails"
        );
        tokio::time::advance(Duration::from_secs(200)).await;
        assert!(
            cache.get(|| fetch(false)).await.is_err(),
            "too old to serve"
        );
        cache.invalidate();
        assert_eq!(*cache.get(|| fetch(true)).await.unwrap(), 4);
    }

    #[test]
    fn formats() {
        assert_eq!(bytes(512, false), "512 B");
        assert_eq!(bytes(3 * 1024 * 1024 * 1024 / 2, true), "1,5 GiB");
        assert_eq!(percent(0.923, true), "92 %");
        assert_eq!(percent(0.5, false), "50%");
    }

    #[test]
    fn basic_authorization() {
        assert_eq!(
            basic_auth("glances", "glances-pw-77").expose(),
            "Basic Z2xhbmNlczpnbGFuY2VzLXB3LTc3"
        );
    }
}
