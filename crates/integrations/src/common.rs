//! What every integration needs: its HTTP client, its provider description, a cache for its
//! inventory and the mapping of errors.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use parking_lot::Mutex;
use scry_config::{CommonFields, HttpUrl, SecretRef};
use scry_core::{Badge, Icon, Item, ProviderError, ProviderInfo, Tone};
use scry_net::{Http, HttpOptions, RetryPolicy};
use scry_secrets::{SecretString, Secrets};
use serde::{Deserialize, Deserializer};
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

/// The HTTP client of an instance: its address, TLS options and timeout. Reads are retried on
/// transient failures.
pub fn http(kind: &Kind, common: &CommonFields<'_>, url: &HttpUrl) -> Result<Http, ProviderError> {
    client(kind, common, url, RetryPolicy::default())
}

/// The two clients of an instance, sharing one connection pool and the registered secrets: the
/// first retries reads (search, actions), the second asks once (status polls, see
/// [`check_http`]).
pub fn clients(
    kind: &Kind,
    common: &CommonFields<'_>,
    url: &HttpUrl,
) -> Result<(Http, Http), ProviderError> {
    let http = http(kind, common, url)?;
    let check = http.with_retry(RetryPolicy::NONE);
    Ok((http, check))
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
        timeout: common
            .timeout
            .map_or_else(|| default_timeout(kind), |d| d.get()),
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

/// The request timeout of a type when the instance sets none.
#[cfg(not(test))]
fn default_timeout(kind: &Kind) -> Duration {
    kind.timeout
}

/// In the unit tests (a local mock server) far more than the type's default, so a busy machine
/// does not turn a slow answer into a timeout and a retried request; tests about timeouts set
/// their own.
#[cfg(test)]
fn default_timeout(_kind: &Kind) -> Duration {
    Duration::from_secs(60)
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
    /// The last fetch failed: the value shows what the system said before.
    failed: AtomicBool,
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
pub const STALE_FACTOR: u32 = 10;

impl<T: Send + Sync> Cache<T> {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            value: Mutex::new(None),
            failed: AtomicBool::new(false),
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

    fn store(&self, v: T) -> Arc<T> {
        let v = Arc::new(v);
        *self.value.lock() = Some((Instant::now(), v.clone()));
        self.failed.store(false, Ordering::Relaxed);
        v
    }

    /// The value, fetched with `fetch` if it is missing or too old. When the fetch fails, the
    /// previous value is served for up to ten times the time to live (see [`Cache::stale`]).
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
            Ok(v) => Ok(self.store(v)),
            Err(e) => {
                self.failed.store(true, Ordering::Relaxed);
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

    /// Fetches the value now, whatever its age (the status wants to know how the system is,
    /// not how it was). A failure is returned as it is, but the previous value stays for
    /// [`Cache::get`] to fall back on; a success replaces it for the search as well.
    pub async fn get_fresh<F, Fut>(&self, fetch: F) -> Result<Arc<T>, ProviderError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, ProviderError>>,
    {
        let _one = self.fetching.lock().await;
        match fetch().await {
            Ok(v) => Ok(self.store(v)),
            Err(e) => {
                self.failed.store(true, Ordering::Relaxed);
                Err(e)
            }
        }
    }

    /// How old an answer may be when it is still served in place of a failed one: ten times
    /// the time to live. Also the limit for parts taken over with [`AnsweredParts::carry`].
    pub fn max_age(&self) -> Duration {
        self.ttl * STALE_FACTOR
    }

    /// The value of the last successful fetch (at most ten times the time to live old): what a
    /// fetch takes over for the parts it could not read this time. The value may itself hold
    /// parts taken over from before; their own age is in [`AnsweredParts`], not here.
    pub fn last(&self) -> Option<Arc<T>> {
        self.value
            .lock()
            .as_ref()
            .filter(|(at, _)| at.elapsed() < self.ttl * STALE_FACTOR)
            .map(|(_, v)| v.clone())
    }

    /// Whether the value is left over from before a failed fetch.
    pub fn stale(&self) -> bool {
        self.failed.load(Ordering::Relaxed) && self.value.lock().is_some()
    }

    /// Forgets the value (after an action changed the system).
    pub fn invalidate(&self) {
        *self.value.lock() = None;
        self.failed.store(false, Ordering::Relaxed);
    }
}

/// The first wait after a rejected sign-in.
pub const SIGN_IN_BACKOFF: Duration = Duration::from_secs(60);
/// The longest wait between two sign-ins with a rejected credential.
pub const SIGN_IN_BACKOFF_MAX: Duration = Duration::from_secs(30 * 60);

/// Remembers a credential the system rejected, so it is not sent again on every search and
/// every poll: DSM's "Auto Block" and Home Assistant's `ip_ban_enabled` block the address of
/// the computer after a few failed sign-ins, and the block then hits the user's browser too.
///
/// After a rejection the same credential is tried again only after a wait that starts at
/// [`SIGN_IN_BACKOFF`] and doubles with every further rejection up to [`SIGN_IN_BACKOFF_MAX`];
/// until then [`SignInGuard::check`] returns the remembered error without asking the system.
/// A changed credential (a new password in the Credential Manager) is tried at once, and an
/// accepted one forgets the rejection. A new instance (a reloaded configuration, the "check
/// connection" button) starts without a rejection, so it may try once.
#[derive(Default)]
pub struct SignInGuard {
    state: Mutex<Option<Rejected>>,
}

struct Rejected {
    /// The rejected value, compared with the next one (kept in memory only, zeroed on drop).
    credential: SecretString,
    error: ProviderError,
    at: Instant,
    wait: Duration,
}

impl std::fmt::Debug for SignInGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignInGuard")
            .field("rejected", &self.state.lock().is_some())
            .finish()
    }
}

impl SignInGuard {
    /// Whether `credential` may be sent now: `Err` with the remembered rejection while its wait
    /// lasts.
    pub fn check(&self, credential: &SecretString, ctx: &Ctx) -> Result<(), ProviderError> {
        let mut state = self.state.lock();
        let Some(r) = state.as_ref() else {
            return Ok(());
        };
        if r.credential != *credential {
            // A new credential: tried at once.
            *state = None;
            return Ok(());
        }
        let left = (r.at + r.wait).saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        let minutes = left.as_secs().div_ceil(60).max(1);
        let mut error = r.error.clone();
        error.message = if ctx.german {
            format!(
                "{}; Scry versucht es in {minutes} Min. wieder oder sobald sich das Passwort ändert",
                r.error.message
            )
        } else {
            format!(
                "{}; Scry tries again in {minutes} min or as soon as the password changes",
                r.error.message
            )
        };
        Err(error)
    }

    /// The system rejected `credential`: wait before it is sent again (longer each time).
    pub fn rejected(&self, credential: &SecretString, error: &ProviderError) {
        let mut state = self.state.lock();
        let wait = match state.as_ref() {
            Some(r) if r.credential == *credential => (r.wait * 2).min(SIGN_IN_BACKOFF_MAX),
            _ => SIGN_IN_BACKOFF,
        };
        tracing::debug!(
            seconds = wait.as_secs(),
            "sign-in rejected; not sent again before the wait is over"
        );
        *state = Some(Rejected {
            credential: credential.clone(),
            error: error.clone(),
            at: Instant::now(),
            wait,
        });
    }

    /// The system accepted the credential: the rejection is forgotten.
    pub fn accepted(&self) {
        *self.state.lock() = None;
    }
}

/// When the system last answered for each part of an inventory (one list of several: a
/// namespace's pods, one of Komodo's lists, a datastore's backup groups, an owner's
/// repositories), and which parts a fetch took over from the previous inventory because it
/// could not read them this time.
///
/// A fetch records each part that answered with [`AnsweredParts::answered`]. For a part that
/// failed, [`AnsweredParts::carry`] takes over the time of its last real answer from the
/// previous inventory, so carrying a part again and again does not make it any younger: once
/// that answer is older than the limit (ten times the cache time, [`Cache::max_age`]) the part
/// is no longer carried, and only its gap is reported. Results from a carried part are stale
/// ([`AnsweredParts::is_carried`], [`stale_badge`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnsweredParts {
    at: BTreeMap<String, Instant>,
    carried: BTreeSet<String>,
}

impl AnsweredParts {
    /// The system answered for `part` just now.
    pub fn answered(&mut self, part: impl Into<String>) {
        let part = part.into();
        self.carried.remove(&part);
        self.at.insert(part, Instant::now());
    }

    /// Whether `part`, which did not answer this time, may be taken over from `previous`: it
    /// may when its last real answer is younger than `limit`. Then the part keeps that time
    /// and counts as carried.
    pub fn carry(&mut self, previous: &AnsweredParts, part: &str, limit: Duration) -> bool {
        match previous.at.get(part) {
            Some(at) if at.elapsed() < limit => {
                self.at.insert(part.to_owned(), *at);
                self.carried.insert(part.to_owned());
                true
            }
            _ => false,
        }
    }

    /// Whether `part` was taken over from an earlier answer.
    pub fn is_carried(&self, part: &str) -> bool {
        self.carried.contains(part)
    }

    /// Whether any part was taken over.
    pub fn any_carried(&self) -> bool {
        !self.carried.is_empty()
    }

    /// When the system last answered for `part`.
    pub fn answered_at(&self, part: &str) -> Option<Instant> {
        self.at.get(part).copied()
    }
}

/// The badge of a result that shows what the system said before (*stale*).
pub fn stale_badge(ctx: &Ctx) -> Badge {
    Badge::new(ctx.tr("veraltet", "stale"), Tone::Warning)
}

/// Marks a result as stale when `stale` is set (once, even if asked twice).
pub fn mark_stale_one(item: Item, stale: bool, ctx: &Ctx) -> Item {
    let badge = stale_badge(ctx);
    if !stale || item.badges.contains(&badge) {
        return item;
    }
    item.badge(badge)
}

/// Marks results that come from a stale inventory ([`Cache::stale`]): they show what the
/// system said before it stopped answering.
pub fn mark_stale(items: Vec<Item>, stale: bool, ctx: &Ctx) -> Vec<Item> {
    if !stale {
        return items;
    }
    items
        .into_iter()
        .map(|i| mark_stale_one(i, true, ctx))
        .collect()
}

/// The `{"data": ...}` wrapper of the Proxmox VE and Backup Server APIs.
#[derive(Debug, Deserialize)]
pub struct Envelope<T> {
    pub data: T,
}

/// Treats `null` like a missing field (Docker and Komodo send both for empty values).
pub fn nullable<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// A text that is set and not blank.
pub fn present(s: Option<&str>) -> Option<&str> {
    s.map(str::trim).filter(|s| !s.is_empty())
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

    #[tokio::test(start_paused = true)]
    async fn a_fresh_fetch_keeps_the_previous_value_as_fallback() {
        let cache: Cache<u32> = Cache::new(Duration::from_secs(10));
        let down = || async { Err::<u32, _>(ProviderError::failed("down")) };
        assert_eq!(*cache.get(|| async { Ok(1) }).await.unwrap(), 1);
        assert!(!cache.stale());
        // The status asks now, although the value is fresh, and sees the failure ...
        assert!(cache.get_fresh(down).await.is_err());
        // ... while the search keeps the last value, marked as stale.
        assert_eq!(
            *cache.get(|| async { Ok(9) }).await.unwrap(),
            1,
            "still fresh"
        );
        assert!(cache.stale());
        tokio::time::advance(Duration::from_secs(11)).await;
        assert_eq!(
            *cache.get(down).await.unwrap(),
            1,
            "past its time to live, the fallback"
        );
        assert!(cache.stale());
        // A fresh fetch that succeeds replaces it for the search too.
        assert_eq!(*cache.get_fresh(|| async { Ok(2) }).await.unwrap(), 2);
        assert!(!cache.stale());
        assert_eq!(*cache.get(|| async { Ok(9) }).await.unwrap(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_rejected_credential_waits_longer_each_time_and_a_new_one_goes_at_once() {
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(scry_secrets::MemoryStore::default()), None),
            german: false,
        };
        let guard = SignInGuard::default();
        let old = SecretString::new("old-password");
        let rejection =
            ProviderError::new(scry_core::ProviderErrorKind::Unauthorized, "wrong password");
        assert!(guard.check(&old, &ctx).is_ok(), "nothing rejected yet");
        guard.rejected(&old, &rejection);
        let e = guard.check(&old, &ctx).unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(e.message.starts_with("wrong password; "), "{}", e.message);
        assert!(e.message.contains("1 min"), "{}", e.message);
        assert!(!e.message.contains("old-password"));
        tokio::time::advance(SIGN_IN_BACKOFF).await;
        assert!(
            guard.check(&old, &ctx).is_ok(),
            "one more try after the wait"
        );
        guard.rejected(&old, &rejection);
        tokio::time::advance(SIGN_IN_BACKOFF).await;
        assert!(guard.check(&old, &ctx).is_err(), "twice as long now");
        tokio::time::advance(SIGN_IN_BACKOFF).await;
        assert!(guard.check(&old, &ctx).is_ok());
        // The wait stops growing.
        for _ in 0..10 {
            guard.rejected(&old, &rejection);
        }
        tokio::time::advance(SIGN_IN_BACKOFF_MAX - Duration::from_secs(1)).await;
        assert!(guard.check(&old, &ctx).is_err());
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(guard.check(&old, &ctx).is_ok());
        // A changed password is tried at once; an accepted one forgets the rejection.
        guard.rejected(&old, &rejection);
        assert!(
            guard
                .check(&SecretString::new("new-password"), &ctx)
                .is_ok()
        );
        guard.rejected(&old, &rejection);
        guard.accepted();
        assert!(guard.check(&old, &ctx).is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn carried_parts_keep_the_time_of_their_last_answer() {
        let limit = Duration::from_secs(100);
        let mut first = AnsweredParts::default();
        first.answered("pods");
        first.answered("nodes");
        tokio::time::advance(Duration::from_secs(60)).await;
        // The pods fail; the nodes answer.
        let mut second = AnsweredParts::default();
        second.answered("nodes");
        assert!(second.carry(&first, "pods", limit));
        assert!(second.is_carried("pods") && !second.is_carried("nodes"));
        assert!(second.any_carried());
        assert_eq!(second.answered_at("pods"), first.answered_at("pods"));
        tokio::time::advance(Duration::from_secs(39)).await;
        let mut third = AnsweredParts::default();
        assert!(third.carry(&second, "pods", limit), "99 s after the answer");
        tokio::time::advance(Duration::from_secs(1)).await;
        let mut fourth = AnsweredParts::default();
        assert!(
            !fourth.carry(&third, "pods", limit),
            "carrying again does not make it younger"
        );
        assert!(!fourth.carry(&third, "never", limit));
        fourth.answered("pods");
        assert!(!fourth.is_carried("pods"));
    }

    #[test]
    fn stale_results_get_a_badge() {
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(scry_secrets::MemoryStore::default()), None),
            german: true,
        };
        let items = vec![Item::new("a", "A")];
        assert!(mark_stale(items.clone(), false, &ctx)[0].badges.is_empty());
        let marked = mark_stale(items, true, &ctx);
        assert_eq!(marked[0].badges[0].text, "veraltet");
        assert_eq!(marked[0].badges[0].tone, Tone::Warning);
        let twice = mark_stale(marked, true, &ctx);
        assert_eq!(twice[0].badges.len(), 1, "once");
    }

    #[test]
    fn shared_helpers_read_tolerantly() {
        #[derive(Deserialize)]
        struct S {
            #[serde(default, deserialize_with = "nullable")]
            list: Vec<u32>,
        }
        let s: S = serde_json::from_str(r#"{"list":null}"#).unwrap();
        assert!(s.list.is_empty());
        let e: Envelope<Vec<u32>> = serde_json::from_str(r#"{"data":[1]}"#).unwrap();
        assert_eq!(e.data, [1]);
        assert_eq!(present(Some("  ")), None);
        assert_eq!(present(Some(" x ")), Some("x"));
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
