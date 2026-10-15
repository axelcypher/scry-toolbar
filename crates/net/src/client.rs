//! HTTP client bound to one homelab system.

use std::time::{Duration, Instant};

use reqwest::{Method, RequestBuilder, Response, StatusCode};
use scry_common::redact;
use scry_config::{HttpUrl, Tls};
use serde::de::DeserializeOwned;
use url::Url;

use crate::error::{NetError, classify, status_error};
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
        // Cheap jitter without a random number generator: the clock's sub-millisecond noise.
        let noise = Instant::now().elapsed().subsec_nanos() ^ std::process::id().rotate_left(retry);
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
    /// Follow redirects (at most 5). Off for APIs: a redirect to a login page is an error.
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

/// HTTP client for one system: base URL, TLS trust, timeouts, retries and error classification.
///
/// Cloning is cheap; clones share the connection pool.
#[derive(Debug, Clone)]
pub struct Http {
    client: reqwest::Client,
    base: HttpUrl,
    retry: RetryPolicy,
    service: String,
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
            reqwest::redirect::Policy::limited(5)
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
        })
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
            let (error, retry_after) = match outcome {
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
                    let retry_after = retry_after(&response);
                    let body = response.text().await.unwrap_or_default();
                    (
                        status_error(&self.service, &url, status.as_u16(), &body),
                        retry_after,
                    )
                }
                Err(e) => (classify(&self.service, &url, e), None),
            };
            let retry = attempt < attempts && pending.is_some() && error.is_transient();
            tracing::debug!(
                service = %self.service, %method, url = %redact::url(&url), attempt,
                ms = elapsed.as_millis() as u64, error = %error, retry, "request failed"
            );
            if !retry {
                return Err(error);
            }
            tokio::time::sleep(self.retry.delay(attempt, retry_after)).await;
        }
        Err(NetError::Config("request could not be sent".to_owned()))
    }

    /// Sends the request and decodes a JSON response.
    pub async fn json<T: DeserializeOwned>(&self, builder: RequestBuilder) -> Result<T, NetError> {
        let response = self.send(builder).await?;
        let url = response.url().clone();
        let bytes = response
            .bytes()
            .await
            .map_err(|e| classify(&self.service, &url, e))?;
        serde_json::from_slice(&bytes).map_err(|e| NetError::Decode {
            service: self.service.clone(),
            detail: format!("{} (at {})", e, redact::url(&url)),
        })
    }

    /// `GET path` and decode JSON.
    pub async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, NetError> {
        self.json(self.get(path)?).await
    }
}

fn retry_after(response: &Response) -> Option<Duration> {
    if !matches!(
        response.status(),
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE
    ) {
        return None;
    }
    let value = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?;
    value.trim().parse::<u64>().ok().map(Duration::from_secs)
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
            ..HttpOptions::default()
        };
        let h = Http::new("Test", base, &options).unwrap();
        let e = h.get_json::<serde_json::Value>("x").await.unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Unreachable, "{e}");
        assert!(e.to_string().contains(&format!("127.0.0.1:{port}")), "{e}");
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
