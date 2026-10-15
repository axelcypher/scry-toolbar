//! Classified network errors.
//!
//! The launcher shows errors next to the provider that caused them, so they must say what went
//! wrong in terms of the user's setup ("credentials rejected", "certificate not trusted") and
//! never contain credentials. [`ErrorKind`] is the stable, serialisable category the user
//! interface translates; the `Display` text is the English detail for logs and tooltips.

use std::error::Error as StdError;
use std::time::Duration;

use scry_common::redact;
use url::Url;

use crate::tls::{FingerprintMismatch, format_fingerprint};

/// Longest detail text kept in an error.
pub const MAX_DETAIL_CHARS: usize = 300;

/// Category of a [`NetError`], stable for the user interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorKind {
    Config,
    Unreachable,
    Timeout,
    Tls,
    Unauthorized,
    Forbidden,
    NotFound,
    RateLimited,
    Server,
    Client,
    Decode,
}

/// Error of an HTTP call to a homelab system.
#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("configuration: {0}")]
    Config(String),
    #[error("{service}: cannot reach {host}: {detail}")]
    Unreachable {
        service: String,
        host: String,
        detail: String,
    },
    #[error("{service}: no answer from {host} within the time limit")]
    Timeout { service: String, host: String },
    #[error("{service}: TLS problem with {host}: {detail}")]
    Tls {
        service: String,
        host: String,
        detail: String,
        /// Fingerprint of the certificate the server presented, when known (for pinning).
        presented_fingerprint: Option<String>,
    },
    #[error("{service}: the credentials were rejected (HTTP {status})")]
    Unauthorized { service: String, status: u16 },
    #[error("{service}: the credentials lack the permission for this request (HTTP 403){detail}")]
    Forbidden { service: String, detail: String },
    #[error("{service}: not found: {path}")]
    NotFound { service: String, path: String },
    #[error("{service}: too many requests, try again later")]
    RateLimited {
        service: String,
        /// How long the server asks to wait (`Retry-After`, or until a used-up quota is reset,
        /// `x-ratelimit-reset`), if it says.
        retry_after: Option<Duration>,
    },
    #[error("{service}: HTTP {status}: {detail}")]
    Status {
        service: String,
        status: u16,
        detail: String,
    },
    #[error("{service}: unexpected response: {detail}")]
    Decode { service: String, detail: String },
}

impl NetError {
    /// The HTTP status the server answered with, if the error is an answer.
    pub fn http_status(&self) -> Option<u16> {
        match self {
            Self::Unauthorized { status, .. } | Self::Status { status, .. } => Some(*status),
            Self::Forbidden { .. } => Some(403),
            Self::NotFound { .. } => Some(404),
            Self::RateLimited { .. } => Some(429),
            _ => None,
        }
    }

    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Config(_) => ErrorKind::Config,
            Self::Unreachable { .. } => ErrorKind::Unreachable,
            Self::Timeout { .. } => ErrorKind::Timeout,
            Self::Tls { .. } => ErrorKind::Tls,
            Self::Unauthorized { .. } => ErrorKind::Unauthorized,
            Self::Forbidden { .. } => ErrorKind::Forbidden,
            Self::NotFound { .. } => ErrorKind::NotFound,
            Self::RateLimited { .. } => ErrorKind::RateLimited,
            Self::Status { status, .. } if *status >= 500 => ErrorKind::Server,
            Self::Status { .. } => ErrorKind::Client,
            Self::Decode { .. } => ErrorKind::Decode,
        }
    }

    /// Replaces every occurrence of the given secret values in the error's texts, then shortens
    /// them for display. Errors are built with full texts and must pass through here before they
    /// leave the crate or reach a log: shortening first would leave the start of a secret behind.
    pub fn redact(self, secrets: &[&str]) -> Self {
        let r = |s: String| redact::truncate(&redact::text(&s, secrets), MAX_DETAIL_CHARS);
        match self {
            Self::Config(m) => Self::Config(r(m)),
            Self::Unreachable {
                service,
                host,
                detail,
            } => Self::Unreachable {
                service,
                host,
                detail: r(detail),
            },
            Self::Timeout { .. } | Self::Unauthorized { .. } | Self::RateLimited { .. } => self,
            Self::Tls {
                service,
                host,
                detail,
                presented_fingerprint,
            } => Self::Tls {
                service,
                host,
                detail: r(detail),
                presented_fingerprint,
            },
            Self::Forbidden { service, detail } => Self::Forbidden {
                service,
                detail: r(detail),
            },
            Self::NotFound { service, path } => Self::NotFound {
                service,
                path: r(path),
            },
            Self::Status {
                service,
                status,
                detail,
            } => Self::Status {
                service,
                status,
                detail: r(detail),
            },
            Self::Decode { service, detail } => Self::Decode {
                service,
                detail: r(detail),
            },
        }
    }

    /// Whether repeating the same request later may succeed.
    pub fn is_transient(&self) -> bool {
        matches!(
            self.kind(),
            ErrorKind::Unreachable
                | ErrorKind::Timeout
                | ErrorKind::RateLimited
                | ErrorKind::Server
        )
    }
}

fn host_of(url: &Url) -> String {
    match (url.host_str(), url.port()) {
        (Some(h), Some(p)) => format!("{h}:{p}"),
        (Some(h), None) => h.to_owned(),
        _ => redact::url(url),
    }
}

/// Classifies a transport error of reqwest.
pub(crate) fn classify(service: &str, url: &Url, err: reqwest::Error) -> NetError {
    // reqwest's messages include the full URL, query parameters (API keys) and all; the host
    // is reported separately and redacted.
    let err = err.without_url();
    let service = service.to_owned();
    let host = host_of(url);
    if err.is_timeout() {
        return NetError::Timeout { service, host };
    }
    if let Some(tls) = find_tls_error(&err) {
        return tls_error(service, host, tls);
    }
    if err.is_decode() {
        return NetError::Decode {
            service,
            detail: chain_text(&err),
        };
    }
    if err.is_connect() || err.is_request() {
        return NetError::Unreachable {
            service,
            host,
            detail: connect_detail(&err),
        };
    }
    NetError::Unreachable {
        service,
        host,
        detail: chain_text(&err),
    }
}

/// Finds the rustls error in a reqwest error chain.
///
/// hyper-util reports it as `io::Error(Other)` around `io::Error(InvalidData)` around the
/// `rustls::Error`, and `io::Error::source` skips the wrapped error itself, so every
/// `io::Error` is also unwrapped through `get_ref`.
fn find_tls_error<'e>(err: &'e (dyn StdError + 'static)) -> Option<&'e rustls::Error> {
    fn search<'e>(err: &'e (dyn StdError + 'static), depth: usize) -> Option<&'e rustls::Error> {
        if depth > 16 {
            return None;
        }
        if let Some(tls) = err.downcast_ref::<rustls::Error>() {
            return Some(tls);
        }
        if let Some(inner) = err
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::get_ref)
        {
            let inner: &(dyn StdError + 'static) = inner;
            if let Some(tls) = search(inner, depth + 1) {
                return Some(tls);
            }
        }
        err.source().and_then(|next| search(next, depth + 1))
    }
    search(err, 0)
}

fn tls_error(service: String, host: String, err: &rustls::Error) -> NetError {
    use rustls::CertificateError as C;
    let mut presented_fingerprint = None;
    let detail = match err {
        rustls::Error::InvalidCertificate(C::Other(other)) => {
            match other.0.downcast_ref::<FingerprintMismatch>() {
                Some(m) => {
                    presented_fingerprint = Some(format_fingerprint(&m.presented));
                    m.to_string()
                }
                None => format!("certificate rejected: {}", other.0),
            }
        }
        rustls::Error::InvalidCertificate(C::UnknownIssuer) => {
            "the certificate is not trusted (unknown issuer, e.g. self-signed): install the CA in \
             Windows, set tls.ca_file, or pin it with tls.fingerprint_sha256"
                .to_owned()
        }
        rustls::Error::InvalidCertificate(
            C::NotValidForName | C::NotValidForNameContext { .. },
        ) => {
            "the certificate is issued for a different host name; use the name in the certificate \
             or pin it with tls.fingerprint_sha256"
                .to_owned()
        }
        rustls::Error::InvalidCertificate(C::Expired | C::ExpiredContext { .. }) => {
            "the certificate has expired".to_owned()
        }
        other => other.to_string(),
    };
    NetError::Tls {
        service,
        host,
        detail,
        presented_fingerprint,
    }
}

/// The innermost useful message of a connect error ("connection refused", "dns error: …").
fn connect_detail(err: &reqwest::Error) -> String {
    let mut current: Option<&(dyn StdError + 'static)> = Some(err);
    let mut last = err.to_string();
    while let Some(e) = current {
        last = e.to_string();
        current = e.source();
    }
    last
}

fn chain_text(err: &(dyn StdError + 'static)) -> String {
    let mut parts = vec![err.to_string()];
    let mut current = err.source();
    while let Some(e) = current {
        let s = e.to_string();
        if parts.last() != Some(&s) {
            parts.push(s);
        }
        current = e.source();
    }
    parts.join(": ")
}

/// What an answer says about a rate limit: whether the quota is used up and how long to wait.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RateLimit {
    /// `x-ratelimit-remaining: 0`, or a 403 with `Retry-After` (GitHub's secondary limits).
    pub exhausted: bool,
    pub wait: Option<Duration>,
}

/// Builds the error for an HTTP status of 400 or above. A 403 that says the rate limit is used
/// up is a rate limit, not missing permission (GitHub answers so).
pub(crate) fn status_error(
    service: &str,
    url: &Url,
    status: u16,
    body: &str,
    limit: RateLimit,
) -> NetError {
    let service = service.to_owned();
    if status == 429 || (status == 403 && limit.exhausted) {
        return NetError::RateLimited {
            service,
            retry_after: limit.wait,
        };
    }
    let detail = body_message(body);
    match status {
        401 => NetError::Unauthorized { service, status },
        403 => NetError::Forbidden {
            service,
            detail: if detail.is_empty() {
                String::new()
            } else {
                format!(": {detail}")
            },
        },
        404 => NetError::NotFound {
            service,
            path: url.path().to_owned(),
        },
        _ => NetError::Status {
            service,
            status,
            detail,
        },
    }
}

/// Extracts a short message from an error body (JSON `message`/`error`/`errors`, else text).
fn body_message(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(trimmed) {
        for key in ["message", "error", "detail", "errors", "msg"] {
            match json.get(key) {
                Some(serde_json::Value::String(s)) => return s.clone(),
                Some(serde_json::Value::Array(a)) => {
                    let texts: Vec<String> = a
                        .iter()
                        .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
                        .collect();
                    return texts.join("; ");
                }
                Some(serde_json::Value::Object(o)) => {
                    if let Some(serde_json::Value::String(s)) = o.get("message") {
                        return s.clone();
                    }
                }
                _ => {}
            }
        }
    }
    // HTML error pages are noise; keep only plain text.
    if trimmed.starts_with('<') {
        return String::new();
    }
    trimmed.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url() -> Url {
        Url::parse("https://pve.example.internal:8006/api2/json/nodes").unwrap()
    }

    #[test]
    fn status_mapping() {
        assert_eq!(
            status_error("px", &url(), 401, "", RateLimit::default()).kind(),
            ErrorKind::Unauthorized
        );
        assert_eq!(
            status_error("px", &url(), 403, "", RateLimit::default()).kind(),
            ErrorKind::Forbidden
        );
        assert_eq!(
            status_error("px", &url(), 404, "", RateLimit::default()).kind(),
            ErrorKind::NotFound
        );
        assert_eq!(
            status_error("px", &url(), 429, "", RateLimit::default()).kind(),
            ErrorKind::RateLimited
        );
        assert_eq!(
            status_error("px", &url(), 503, "", RateLimit::default()).kind(),
            ErrorKind::Server
        );
        assert_eq!(
            status_error("px", &url(), 400, "", RateLimit::default()).kind(),
            ErrorKind::Client
        );
        assert!(status_error("px", &url(), 503, "", RateLimit::default()).is_transient());
        assert!(!status_error("px", &url(), 401, "", RateLimit::default()).is_transient());
    }

    #[test]
    fn a_used_up_quota_is_a_rate_limit_even_as_403() {
        let used_up = RateLimit {
            exhausted: true,
            wait: Some(Duration::from_secs(600)),
        };
        let e = status_error(
            "GitHub",
            &url(),
            403,
            r#"{"message":"API rate limit exceeded"}"#,
            used_up,
        );
        assert!(
            matches!(
                e,
                NetError::RateLimited {
                    retry_after: Some(d),
                    ..
                } if d == Duration::from_secs(600)
            ),
            "{e:?}"
        );
        assert_eq!(e.http_status(), Some(429));
        // Without the quota header a 403 stays missing permission.
        assert_eq!(
            status_error("GitHub", &url(), 403, "", RateLimit::default()).kind(),
            ErrorKind::Forbidden
        );
    }

    #[test]
    fn body_messages() {
        assert_eq!(body_message(r#"{"message":"no such vm"}"#), "no such vm");
        assert_eq!(body_message(r#"{"errors":["a","b"]}"#), "a; b");
        assert_eq!(body_message(r#"{"error":{"message":"bad"}}"#), "bad");
        assert_eq!(body_message("<html><body>500</body></html>"), "");
        assert_eq!(body_message("  plain text  "), "plain text");
        // Kept whole here; shortened only after redaction.
        assert_eq!(body_message(&"x".repeat(500)).chars().count(), 500);
    }

    #[test]
    fn redaction_happens_before_shortening() {
        let secret = "Sup3rS3cretTokenValue-0123456789";
        let e = NetError::Status {
            service: "s".into(),
            status: 400,
            detail: format!("{}{secret}", "x".repeat(290)),
        };
        let NetError::Status { detail, .. } = e.redact(&[secret]) else {
            panic!()
        };
        assert!(!detail.contains("Sup3r"), "{detail}");
        assert!(detail.chars().count() <= MAX_DETAIL_CHARS + 1);
    }

    #[test]
    fn forbidden_includes_detail() {
        let e = status_error(
            "Proxmox",
            &url(),
            403,
            r#"{"message":"Permission check failed (/vms/100, VM.PowerMgmt)"}"#,
            RateLimit::default(),
        );
        assert!(e.to_string().contains("VM.PowerMgmt"), "{e}");
    }

    #[test]
    fn fingerprint_mismatch_is_reported_with_presented_value() {
        let m = FingerprintMismatch {
            expected: [1; 32],
            presented: [2; 32],
        };
        let err = rustls::Error::InvalidCertificate(rustls::CertificateError::Other(
            rustls::OtherError(std::sync::Arc::new(m)),
        ));
        match tls_error("px".into(), "h".into(), &err) {
            NetError::Tls {
                presented_fingerprint: Some(fp),
                detail,
                ..
            } => {
                assert!(fp.starts_with("02:02"));
                assert!(detail.contains("is pinned"));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn unknown_issuer_has_a_hint() {
        let err = rustls::Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer);
        let e = tls_error("px".into(), "h".into(), &err);
        assert!(e.to_string().contains("fingerprint_sha256"), "{e}");
    }
}
