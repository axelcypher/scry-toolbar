//! Redaction of sensitive values.
//!
//! Everything that may end up in a log line, an error message shown in the launcher or an audit
//! entry passes through these helpers first.

use url::Url;

/// Placeholder that replaces a redacted value.
pub const REDACTED: &str = "[redacted]";

/// Query parameter names (lower case, compared case-insensitively) whose values are hidden.
const SENSITIVE_PARAMS: &[&str] = &[
    "access_token",
    "api_key",
    "apikey",
    "auth",
    "client_secret",
    "code",
    "key",
    "pass",
    "password",
    "secret",
    "sid",
    "signature",
    "token",
    "x-api-key",
];

/// Header names (lower case) whose values are hidden.
const SENSITIVE_HEADERS: &[&str] = &[
    "authorization",
    "cookie",
    "proxy-authorization",
    "set-cookie",
    "x-api-key",
    "x-auth-token",
    "x-vault-token",
    "x-api-secret",
    "csrfpreventiontoken",
];

/// Returns `true` if a query parameter of this name carries a credential.
pub fn is_sensitive_param(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SENSITIVE_PARAMS.contains(&lower.as_str())
        || lower.ends_with("_token")
        || lower.ends_with("_secret")
        || lower.ends_with("password")
        // Session ids: Synology `_sid`, `sessionid`, `session_key`, …
        || lower.ends_with("_sid")
        || lower.contains("session")
}

/// Returns `true` if a header of this name carries a credential.
pub fn is_sensitive_header(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SENSITIVE_HEADERS.contains(&lower.as_str())
        || lower.contains("token")
        || lower.contains("secret")
}

/// Renders a URL without user info and with sensitive query values replaced.
pub fn url(url: &Url) -> String {
    let mut clean = url.clone();
    // Both setters only fail for URLs that cannot have credentials, which is fine to ignore.
    let _ = clean.set_username("");
    let _ = clean.set_password(None);
    if clean.query().is_some() {
        let pairs: Vec<(String, String)> = clean
            .query_pairs()
            .map(|(k, v)| {
                let value = if is_sensitive_param(&k) {
                    REDACTED.to_owned()
                } else {
                    v.into_owned()
                };
                (k.into_owned(), value)
            })
            .collect();
        clean.query_pairs_mut().clear().extend_pairs(pairs);
    }
    clean.to_string()
}

/// Replaces every occurrence of the given secret values in `text`.
///
/// Values shorter than four characters are ignored: replacing them would garble ordinary text
/// and they are not worth protecting this way.
pub fn text(text: &str, secrets: &[&str]) -> String {
    let mut out = text.to_owned();
    for secret in secrets.iter().filter(|s| s.len() >= 4) {
        if out.contains(secret) {
            out = out.replace(secret, REDACTED);
        }
    }
    out
}

/// Shortens a text for display (error bodies of remote APIs), keeping at most `max` characters.
pub fn truncate(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_drops_userinfo_and_secret_params() {
        let u =
            Url::parse("https://user:pw@host.example/api?token=abc&name=x&API_KEY=k&my_token=t")
                .unwrap();
        let s = url(&u);
        assert!(!s.contains("user"));
        assert!(!s.contains("pw@"));
        assert!(!s.contains("abc"));
        assert!(!s.contains("=k"));
        assert!(!s.contains("=t"));
        assert!(s.contains("name=x"));
        assert!(s.contains("token=%5Bredacted%5D"));
    }

    #[test]
    fn url_without_query_is_unchanged_apart_from_userinfo() {
        let u = Url::parse("https://host.example:8006/api2/json").unwrap();
        assert_eq!(url(&u), "https://host.example:8006/api2/json");
    }

    #[test]
    fn headers() {
        assert!(is_sensitive_header("Authorization"));
        assert!(is_sensitive_header("X-Vault-Token"));
        assert!(is_sensitive_header("CSRFPreventionToken"));
        assert!(!is_sensitive_header("Accept"));
    }

    #[test]
    fn text_replaces_known_secrets() {
        let t = text(
            "failed with token s3cr3t-value in body",
            &["s3cr3t-value", "ab"],
        );
        assert_eq!(t, "failed with token [redacted] in body");
    }

    #[test]
    fn truncate_counts_chars() {
        assert_eq!(truncate("äöüß", 2), "äö…");
        assert_eq!(truncate("abc", 3), "abc");
    }
}
