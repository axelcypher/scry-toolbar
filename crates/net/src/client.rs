//! HTTP client bound to one homelab system.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use parking_lot::RwLock;
use reqwest::header::HeaderValue;
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use scry_common::redact;
use scry_config::{HttpUrl, Tls};
use serde::de::DeserializeOwned;
use url::Url;

use crate::error::{NetError, RateLimit, classify, status_error};
use crate::tls::client_config;

/// Retry behaviour for idempotent requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Total attempts including the first one (1 disables retries).
    pub attempts: u32,
    /// Delay before the first retry; doubled for each further one.
    pub base_delay: Duration,
    /// Upper bound of a single delay (also caps `Retry-After`).
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            attempts: 3,
            base_delay: Duration::from_millis(200),
            max_delay: Duration::from_secs(2),
        }
    }
}

impl RetryPolicy {
    pub const NONE: Self = Self {
        attempts: 1,
        base_delay: Duration::ZERO,
        max_delay: Duration::ZERO,
    };

    /// Delay before retry number `retry` (1-based), with ±20 % jitter.
    fn delay(&self, retry: u32, retry_after: Option<Duration>) -> Duration {
        if let Some(after) = retry_after {
            return after.min(self.max_delay);
        }
        let exp = self.base_delay.saturating_mul(1u32 << (retry - 1).min(16));
        let capped = exp.min(self.max_delay);
        // Cheap jitter without a random number generator: the wall clock's nanoseconds.
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let noise = nanos ^ std::process::id().rotate_left(retry);
        let factor = 0.8 + f64::from(noise % 400) / 1000.0;
        capped.mul_f64(factor)
    }
}

/// Options of an [`Http`] client.
#[derive(Debug, Clone)]
pub struct HttpOptions {
    /// Total time for one attempt.
    pub timeout: Duration,
    /// Time to establish the connection.
    pub connect_timeout: Duration,
    pub tls: Tls,
    pub retry: RetryPolicy,
    /// Follow redirects within the same origin (at most 5); a redirect to another host is
    /// returned as response instead. Off for APIs: a redirect to a login page is an error.
    pub follow_redirects: bool,
}

impl Default for HttpOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
            connect_timeout: Duration::from_secs(4),
            tls: Tls::default(),
            retry: RetryPolicy::default(),
            follow_redirects: false,
        }
    }
}

/// A remembered secret, optionally in a named slot.
type SecretSlot = (Option<&'static str>, zeroize::Zeroizing<String>);

/// Most secrets remembered per connection.
const MAX_SECRETS: usize = 64;

/// Largest response body read for a successful request.
pub const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
/// Largest error body read (only a short message is extracted from it).
pub const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;

/// HTTP client for one system: base URL, TLS trust, timeouts, retries and error classification.
///
/// The client knows the secrets of its connection ([`Http::register_secret`],
/// [`Http::secret_header`]) and removes them from every error it returns, including error
/// messages of the remote system that echo a token.
///
/// Cloning is cheap; clones share the connection pool and the registered secrets.
#[derive(Clone)]
pub struct Http {
    client: reqwest::Client,
    base: HttpUrl,
    retry: RetryPolicy,
    service: String,
    secrets: Arc<RwLock<Vec<SecretSlot>>>,
}

impl std::fmt::Debug for Http {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Http")
            .field("service", &self.service)
            .field("base", &self.base.to_string())
            .finish_non_exhaustive()
    }
}

impl Http {
    /// `service` names the system in errors and logs ("Proxmox cluster").
    pub fn new(
        service: impl Into<String>,
        base: HttpUrl,
        options: &HttpOptions,
    ) -> Result<Self, NetError> {
        let tls = client_config(&options.tls)?;
        let redirect = if options.follow_redirects {
            // Only within the same origin (scheme, host, port): credential headers set with
            // `secret_header` must never reach another host.
            reqwest::redirect::Policy::custom(|attempt| {
                let same_origin = attempt
                    .previous()
                    .first()
                    .is_some_and(|first| first.origin() == attempt.url().origin());
                if attempt.previous().len() > 5 {
                    attempt.error("too many redirects")
                } else if same_origin {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            })
        } else {
            reqwest::redirect::Policy::none()
        };
        let client = reqwest::Client::builder()
            .tls_backend_preconfigured(tls)
            .timeout(options.timeout)
            .connect_timeout(options.connect_timeout)
            .pool_idle_timeout(Duration::from_secs(60))
            .redirect(redirect)
            .user_agent(concat!("Scry/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| NetError::Config(format!("cannot build the HTTP client: {e}")))?;
        Ok(Self {
            client,
            base,
            retry: options.retry,
            service: service.into(),
            secrets: Arc::new(RwLock::new(Vec::new())),
        })
    }

    /// The same connection with another retry policy. Pool and registered secrets are shared,
    /// so a secret one of them learns is removed from the errors of both (a status poll asks
    /// once, a search retries).
    pub fn with_retry(&self, retry: RetryPolicy) -> Self {
        Self {
            retry,
            ..self.clone()
        }
    }

    /// Remembers a credential of this connection so it never appears in an error message.
    /// Values shorter than four characters are ignored (see [`redact::text`]).
    pub fn register_secret(&self, value: &str) {
        self.store_secret(None, value);
    }

    /// Like [`Http::register_secret`], but replaces the previous value of the same `slot`
    /// (a renewed token replaces the old one instead of piling up).
    pub fn set_secret(&self, slot: &'static str, value: &str) {
        self.store_secret(Some(slot), value);
    }

    fn store_secret(&self, slot: Option<&'static str>, value: &str) {
        if value.len() < 4 {
            return;
        }
        let mut secrets = self.secrets.write();
        if let Some(slot) = slot {
            secrets.retain(|(s, _)| *s != Some(slot));
        } else if secrets.iter().any(|(_, s)| s.as_str() == value) {
            return;
        }
        // A bounded list: the oldest unnamed entries go first.
        if secrets.len() >= MAX_SECRETS
            && let Some(pos) = secrets.iter().position(|(s, _)| s.is_none())
        {
            secrets.remove(pos);
        }
        secrets.push((slot, zeroize::Zeroizing::new(value.to_owned())));
    }

    /// Adds a header that carries a credential: marked sensitive (hidden in `Debug` output of
    /// requests) and registered for redaction.
    pub fn secret_header(
        &self,
        builder: RequestBuilder,
        name: &'static str,
        value: &str,
    ) -> Result<RequestBuilder, NetError> {
        // One slot per header: a renewed token replaces the previous one.
        self.set_secret(name, value);
        let mut header = HeaderValue::from_str(value).map_err(|_| {
            NetError::Config(format!(
                "the credential for {name} contains characters not allowed in a header"
            ))
        })?;
        header.set_sensitive(true);
        Ok(builder.header(name, header))
    }

    /// Removes registered secrets from an error.
    fn scrub(&self, error: NetError) -> NetError {
        let secrets = self.secrets.read();
        let values: Vec<&str> = secrets.iter().map(|(_, s)| s.as_str()).collect();
        error.redact(&values)
    }

    pub fn service(&self) -> &str {
        &self.service
    }

    pub fn base(&self) -> &HttpUrl {
        &self.base
    }

    /// Absolute URL for an API path relative to the base URL.
    pub fn url(&self, path: &str) -> Result<Url, NetError> {
        self.base
            .join(path)
            .map_err(|e| NetError::Config(format!("invalid API path {path:?}: {e}")))
    }

    /// Starts a request to `path`.
    pub fn request(&self, method: Method, path: &str) -> Result<RequestBuilder, NetError> {
        Ok(self.client.request(method, self.url(path)?))
    }

    /// Starts a request to an absolute URL (built with [`Http::url`] and `path_segments_mut`
    /// when segments need percent-encoding).
    pub fn request_url(&self, method: Method, url: Url) -> RequestBuilder {
        self.client.request(method, url)
    }

    pub fn get(&self, path: &str) -> Result<RequestBuilder, NetError> {
        self.request(Method::GET, path)
    }

    pub fn post(&self, path: &str) -> Result<RequestBuilder, NetError> {
        self.request(Method::POST, path)
    }

    /// Sends the request. Status codes of 400 and above become errors. `GET`, `HEAD` and
    /// `OPTIONS` are retried on transient failures; other methods are sent exactly once, so an
    /// action is never triggered twice.
    pub async fn send(&self, builder: RequestBuilder) -> Result<Response, NetError> {
        let request = builder
            .build()
            .map_err(|e| NetError::Config(format!("invalid request: {e}")))?;
        let idempotent = matches!(
            *request.method(),
            Method::GET | Method::HEAD | Method::OPTIONS
        );
        let attempts = if idempotent {
            self.retry.attempts.max(1)
        } else {
            1
        };
        let url = request.url().clone();
        let method = request.method().clone();
        let mut pending = Some(request);

        for attempt in 1..=attempts {
            let Some(current) = pending.take() else { break };
            // Keep a copy for a possible retry (bodies of GET requests are always clonable).
            pending = if attempt < attempts {
                current.try_clone()
            } else {
                None
            };
            let started = Instant::now();
            let outcome = self.client.execute(current).await;
            let elapsed = started.elapsed();
            let (error, limit) = match outcome {
                Ok(response) if response.status().as_u16() < 400 => {
                    tracing::debug!(
                        service = %self.service, %method, url = %redact::url(&url),
                        status = response.status().as_u16(), ms = elapsed.as_millis() as u64,
                        "request"
                    );
                    return Ok(response);
                }
                Ok(response) => {
                    let status = response.status();
                    let limit = rate_limit(&response);
                    let body = read_limited(response, MAX_ERROR_BODY_BYTES)
                        .await
                        .map(|b| String::from_utf8_lossy(&b).into_owned())
                        .unwrap_or_default();
                    (
                        status_error(&self.service, &url, status.as_u16(), &body, limit),
                        limit,
                    )
                }
                Err(e) => (classify(&self.service, &url, e), RateLimit::default()),
            };
            // Scrubbed before anything else sees it, the debug log included.
            let error = self.scrub(error);
            // A used-up quota, or a server that asks for a longer pause than a retry waits, is
            // not asked again now: the answer would be the same.
            let retry = attempt < attempts
                && pending.is_some()
                && error.is_transient()
                && !limit.exhausted
                && limit.wait.is_none_or(|d| d <= self.retry.max_delay);
            tracing::debug!(
                service = %self.service, %method, url = %redact::url(&url), attempt,
                ms = elapsed.as_millis() as u64, error = %error, retry, "request failed"
            );
            if !retry {
                return Err(error);
            }
            tokio::time::sleep(self.retry.delay(attempt, limit.wait)).await;
        }
        Err(NetError::Config("request could not be sent".to_owned()))
    }

    /// Sends the request and decodes a JSON response.
    pub async fn json<T: DeserializeOwned>(&self, builder: RequestBuilder) -> Result<T, NetError> {
        let bytes = self.body(builder).await?;
        self.decode(&bytes.0, &bytes.1)
    }

    /// Decodes a JSON body that came from `url` (errors name the address without secrets).
    pub fn decode<T: DeserializeOwned>(&self, bytes: &[u8], url: &Url) -> Result<T, NetError> {
        serde_json::from_slice(bytes).map_err(|e| {
            self.scrub(NetError::Decode {
                service: self.service.clone(),
                detail: format!("{} (at {})", e, redact::url(url)),
            })
        })
    }

    /// Sends the request and returns the body (at most [`MAX_BODY_BYTES`]) and the final URL.
    pub async fn body(&self, builder: RequestBuilder) -> Result<(Vec<u8>, Url), NetError> {
        let response = self.send(builder).await?;
        self.read_body(response).await
    }

    /// Reads the body of a response from [`Http::send`] (at most [`MAX_BODY_BYTES`]), for
    /// callers that look at its headers first; returns it with the final URL.
    pub async fn read_body(&self, response: Response) -> Result<(Vec<u8>, Url), NetError> {
        let url = response.url().clone();
        match read_limited(response, MAX_BODY_BYTES).await {
            Ok(bytes) => Ok((bytes, url)),
            Err(Overflow::Transport(e)) => Err(self.scrub(classify(&self.service, &url, e))),
            Err(Overflow::TooLarge) => Err(NetError::Decode {
                service: self.service.clone(),
                detail: format!(
                    "the response is larger than {} MiB",
                    MAX_BODY_BYTES / (1024 * 1024)
                ),
            }),
        }
    }

    /// `GET path` and decode JSON.
    pub async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, NetError> {
        self.json(self.get(path)?).await
    }
}

enum Overflow {
    Transport(reqwest::Error),
    TooLarge,
}

/// Reads a body chunk by chunk, stopping at `limit` bytes.
async fn read_limited(mut response: Response, limit: usize) -> Result<Vec<u8>, Overflow> {
    if response.content_length().is_some_and(|n| n > limit as u64) {
        return Err(Overflow::TooLarge);
    }
    let mut out = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(Overflow::Transport)? {
        if out.len() + chunk.len() > limit {
            return Err(Overflow::TooLarge);
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// What a failed answer says about waiting: `Retry-After` (on 403, 429 and 503) and a used-up
/// quota (`x-ratelimit-remaining: 0`, with `x-ratelimit-reset` as the time it is renewed, in
/// seconds since 1970; GitHub, Gitea and others send these).
fn rate_limit(response: &Response) -> RateLimit {
    let status = response.status();
    if !matches!(
        status,
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE
    ) {
        return RateLimit::default();
    }
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
    };
    let retry_after = header(reqwest::header::RETRY_AFTER.as_str())
        .and_then(|v| v.parse::<u64>().ok())
        .map(Duration::from_secs);
    let used_up = header("x-ratelimit-remaining") == Some("0");
    let until_reset = header("x-ratelimit-reset")
        .and_then(|v| v.parse::<u64>().ok())
        .map(|at| {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            Duration::from_secs(at.saturating_sub(now))
        });
    let wait = retry_after.or(if used_up { until_reset } else { None });
    RateLimit {
        // A 403 that asks to wait is GitHub's secondary rate limit.
        exhausted: used_up || (status == StatusCode::FORBIDDEN && retry_after.is_some()),
        wait,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    fn http(server: &MockServer, retry: RetryPolicy) -> Http {
        http_with_timeout(server, retry, Duration::from_secs(5))
    }

    fn http_with_timeout(server: &MockServer, retry: RetryPolicy, timeout: Duration) -> Http {
        let base: HttpUrl = format!("{}/api", server.uri()).parse().unwrap();
        let options = HttpOptions {
            retry: RetryPolicy {
                base_delay: Duration::from_millis(5),
                ..retry
            },
            timeout,
            // Patient: a busy machine may take seconds to accept a local connection.
            connect_timeout: Duration::from_secs(30),
            ..HttpOptions::default()
        };
        Http::new("Test", base, &options).unwrap()
    }

    #[tokio::test]
    async fn get_json_with_base_path() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/nodes"))
            .and(header(
                "user-agent",
                concat!("Scry/", env!("CARGO_PKG_VERSION")),
            ))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": [1, 2]})),
            )
            .mount(&server)
            .await;
        let v: serde_json::Value = http(&server, RetryPolicy::default())
            .get_json("nodes")
            .await
            .unwrap();
        assert_eq!(v["data"][1], 2);
    }

    /// Answers with the given statuses in turn.
    struct Sequence(std::sync::Mutex<Vec<u16>>);

    impl Respond for Sequence {
        fn respond(&self, _: &Request) -> ResponseTemplate {
            let mut s = self.0.lock().unwrap();
            let status = if s.len() > 1 { s.remove(0) } else { s[0] };
            ResponseTemplate::new(status).set_body_string("{}")
        }
    }

    #[tokio::test]
    async fn retries_transient_get_failures() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(Sequence(std::sync::Mutex::new(vec![503, 502, 200])))
            .expect(3)
            .mount(&server)
            .await;
        let r: serde_json::Value = http(&server, RetryPolicy::default())
            .get_json("x")
            .await
            .unwrap();
        assert!(r.is_object());
    }

    #[tokio::test]
    async fn gives_up_after_the_attempts() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .expect(3)
            .mount(&server)
            .await;
        let e = http(&server, RetryPolicy::default())
            .get_json::<serde_json::Value>("x")
            .await
            .unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Server);
    }

    #[tokio::test]
    async fn a_client_without_retries_shares_the_secrets() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503).set_body_string("token tok-1234 rejected"))
            .expect(1)
            .mount(&server)
            .await;
        let retrying = http(&server, RetryPolicy::default());
        let once = retrying.with_retry(RetryPolicy::NONE);
        // Learned by the retrying client, removed from the errors of the other one.
        retrying.register_secret("tok-1234");
        let e = once.get_json::<serde_json::Value>("x").await.unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Server);
        assert!(!e.to_string().contains("tok-1234"), "{e}");
    }

    #[tokio::test]
    async fn never_retries_posts() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(503))
            .expect(1)
            .mount(&server)
            .await;
        let h = http(&server, RetryPolicy::default());
        let e = h.send(h.post("deploy").unwrap()).await.unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Server);
    }

    #[tokio::test]
    async fn does_not_retry_auth_errors() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .expect(1)
            .mount(&server)
            .await;
        let e = http(&server, RetryPolicy::default())
            .get_json::<serde_json::Value>("x")
            .await
            .unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Unauthorized);
    }

    #[tokio::test]
    async fn a_used_up_quota_is_not_asked_again() {
        let server = MockServer::start().await;
        let reset = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 900;
        Mock::given(method("GET"))
            .and(path("/api/quota"))
            .respond_with(
                ResponseTemplate::new(403)
                    .insert_header("x-ratelimit-remaining", "0")
                    .insert_header("x-ratelimit-reset", reset.to_string().as_str())
                    .set_body_string(r#"{"message":"API rate limit exceeded"}"#),
            )
            .expect(1)
            .mount(&server)
            .await;
        // A pause longer than a retry waits: asked once as well.
        Mock::given(method("GET"))
            .and(path("/api/busy"))
            .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "120"))
            .expect(1)
            .mount(&server)
            .await;
        let h = http(&server, RetryPolicy::default());
        let e = h.get_json::<serde_json::Value>("quota").await.unwrap_err();
        let NetError::RateLimited {
            retry_after: Some(wait),
            ..
        } = e
        else {
            panic!("{e:?}");
        };
        assert!(
            wait > Duration::from_secs(800) && wait <= Duration::from_secs(900),
            "{wait:?}"
        );
        let e = h.get_json::<serde_json::Value>("busy").await.unwrap_err();
        assert!(
            matches!(e, NetError::RateLimited { retry_after: Some(d), .. } if d == Duration::from_secs(120)),
            "{e:?}"
        );
    }

    #[tokio::test]
    async fn a_short_rate_limit_is_retried() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(Sequence(std::sync::Mutex::new(vec![429, 200])))
            .expect(2)
            .mount(&server)
            .await;
        let v: serde_json::Value = http(&server, RetryPolicy::default())
            .get_json("x")
            .await
            .unwrap();
        assert!(v.is_object());
    }

    #[tokio::test]
    async fn headers_first_then_the_body() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("etag", "\"v1\"")
                    .set_body_string(r#"{"a":1}"#),
            )
            .mount(&server)
            .await;
        let h = http(&server, RetryPolicy::NONE);
        let response = h.send(h.get("x").unwrap()).await.unwrap();
        assert_eq!(response.headers()["etag"], "\"v1\"");
        let (bytes, url) = h.read_body(response).await.unwrap();
        let v: serde_json::Value = h.decode(&bytes, &url).unwrap();
        assert_eq!(v["a"], 1);
        let e = h.decode::<serde_json::Value>(b"nope", &url).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Decode);
    }

    #[tokio::test]
    async fn redirects_follow_only_the_same_origin() {
        let server = MockServer::start().await;
        let other = MockServer::start().await;
        Mock::given(path("/api/moved"))
            .respond_with(ResponseTemplate::new(302).insert_header("location", "/api/here"))
            .mount(&server)
            .await;
        Mock::given(path("/api/here"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .mount(&server)
            .await;
        Mock::given(path("/api/away"))
            .respond_with(
                ResponseTemplate::new(302)
                    .insert_header("location", format!("{}/steal", other.uri())),
            )
            .mount(&server)
            .await;
        Mock::given(path("/steal"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&other)
            .await;
        let base: HttpUrl = format!("{}/api", server.uri()).parse().unwrap();
        let options = HttpOptions {
            follow_redirects: true,
            retry: RetryPolicy::NONE,
            ..HttpOptions::default()
        };
        let h = Http::new("Test", base, &options).unwrap();
        let v: serde_json::Value = h.get_json("moved").await.unwrap();
        assert!(v.is_object());
        let r = h
            .send(
                h.secret_header(h.get("away").unwrap(), "X-Vault-Token", "hvs.secret")
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            r.status(),
            302,
            "the cross-origin redirect is returned, not followed"
        );
    }
    #[tokio::test]
    async fn redirects_are_not_followed_by_default() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(302).insert_header("location", "/login"))
            .mount(&server)
            .await;
        let h = http(&server, RetryPolicy::NONE);
        let r = h.send(h.get("x").unwrap()).await.unwrap();
        assert_eq!(r.status(), 302);
    }

    #[tokio::test]
    async fn invalid_json_is_a_decode_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;
        let e = http(&server, RetryPolicy::NONE)
            .get_json::<serde_json::Value>("x")
            .await
            .unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Decode);
    }

    #[tokio::test]
    async fn timeout_is_classified() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(5)))
            .mount(&server)
            .await;
        let e = http_with_timeout(&server, RetryPolicy::NONE, Duration::from_millis(300))
            .get_json::<serde_json::Value>("x")
            .await
            .unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Timeout);
    }

    #[tokio::test]
    async fn connection_refused_is_unreachable() {
        // Bind and drop a listener to get a port nobody listens on.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let base: HttpUrl = format!("http://127.0.0.1:{port}").parse().unwrap();
        let options = HttpOptions {
            retry: RetryPolicy::NONE,
            // Windows tries a refused connection again for about two seconds; a busy machine
            // must not turn that into a timeout.
            connect_timeout: Duration::from_secs(30),
            ..HttpOptions::default()
        };
        let h = Http::new("Test", base, &options).unwrap();
        let e = h.get_json::<serde_json::Value>("x").await.unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Unreachable, "{e}");
        assert!(e.to_string().contains(&format!("127.0.0.1:{port}")), "{e}");
    }

    /// No error type may carry a secret from the query string or one the server echoes back.
    #[tokio::test]
    async fn errors_never_contain_secrets() {
        let server = MockServer::start().await;
        Mock::given(path("/api/status"))
            .respond_with(
                ResponseTemplate::new(500)
                    .set_body_string("internal error for api_key=SuperSecret123"),
            )
            .mount(&server)
            .await;
        Mock::given(path("/api/decode"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{not json"))
            .mount(&server)
            .await;
        Mock::given(path("/api/echo"))
            .respond_with(
                ResponseTemplate::new(400).set_body_json(
                    serde_json::json!({"message": "token hvs.EchoedToken is invalid"}),
                ),
            )
            .mount(&server)
            .await;
        let h = http(&server, RetryPolicy::NONE);
        h.register_secret("SuperSecret123");
        let check = |e: NetError| {
            let text = format!("{e} {e:?}");
            assert!(!text.contains("SuperSecret123"), "{text}");
            assert!(!text.contains("hvs.EchoedToken"), "{text}");
        };
        check(
            h.get_json::<serde_json::Value>("status?api_key=SuperSecret123")
                .await
                .unwrap_err(),
        );
        check(
            h.get_json::<serde_json::Value>("decode?api_key=SuperSecret123")
                .await
                .unwrap_err(),
        );
        let req = h
            .secret_header(h.get("echo").unwrap(), "X-Vault-Token", "hvs.EchoedToken")
            .unwrap();
        check(h.json::<serde_json::Value>(req).await.unwrap_err());

        // Transport errors do not include the URL either.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let base: HttpUrl = format!("http://127.0.0.1:{port}").parse().unwrap();
        let dead = Http::new(
            "Test",
            base,
            &HttpOptions {
                retry: RetryPolicy::NONE,
                // Windows tries a refused connection again for about two seconds.
                connect_timeout: Duration::from_secs(30),
                ..HttpOptions::default()
            },
        )
        .unwrap();
        check(
            dead.get_json::<serde_json::Value>("x?token=SuperSecret123")
                .await
                .unwrap_err(),
        );
    }

    #[tokio::test]
    async fn secret_headers_are_sensitive() {
        let server = MockServer::start().await;
        let h = http(&server, RetryPolicy::NONE);
        let req = h
            .secret_header(h.get("x").unwrap(), "X-Vault-Token", "hvs.abcdef")
            .unwrap()
            .build()
            .unwrap();
        assert!(req.headers()["x-vault-token"].is_sensitive());
        assert!(!format!("{req:?}").contains("hvs.abcdef"));
        assert!(
            h.secret_header(h.get("x").unwrap(), "X-Bad", "line\nbreak")
                .is_err()
        );
    }

    #[tokio::test]
    async fn oversized_bodies_are_refused() {
        let server = MockServer::start().await;
        Mock::given(path("/api/big"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b' '; MAX_BODY_BYTES + 1]))
            .mount(&server)
            .await;
        let e = http(&server, RetryPolicy::NONE)
            .get_json::<serde_json::Value>("big")
            .await
            .unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Decode);
        assert!(e.to_string().contains("larger than"), "{e}");
    }
    #[test]
    fn retry_delays_grow_and_are_capped() {
        let p = RetryPolicy {
            attempts: 5,
            base_delay: Duration::from_millis(100),
            max_delay: Duration::from_millis(500),
        };
        let d1 = p.delay(1, None);
        let d3 = p.delay(3, None);
        let d9 = p.delay(9, None);
        assert!(
            d1 >= Duration::from_millis(80) && d1 <= Duration::from_millis(120),
            "{d1:?}"
        );
        assert!(
            d3 >= Duration::from_millis(320) && d3 <= Duration::from_millis(480),
            "{d3:?}"
        );
        assert!(d9 <= Duration::from_millis(600), "{d9:?}");
        assert_eq!(
            p.delay(1, Some(Duration::from_secs(30))),
            Duration::from_millis(500)
        );
    }
}
