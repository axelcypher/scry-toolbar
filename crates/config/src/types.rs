//! Small validated value types used across the configuration.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use url::Url;

/// An absolute `http` or `https` URL without user info.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HttpUrl(Url);

impl HttpUrl {
    pub fn as_url(&self) -> &Url {
        &self.0
    }

    pub fn into_url(self) -> Url {
        self.0
    }

    /// Joins a relative API path, keeping the base path (`https://h/sub` + `api` = `https://h/sub/api`).
    pub fn join(&self, path: &str) -> Result<Url, url::ParseError> {
        let mut base = self.0.clone();
        if !base.path().ends_with('/') {
            let p = format!("{}/", base.path());
            base.set_path(&p);
        }
        base.join(path.trim_start_matches('/'))
    }
}

/// Error for an invalid URL.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HttpUrlError {
    #[error("not a valid URL: {0}")]
    Parse(String),
    #[error("only http:// and https:// URLs are supported")]
    Scheme,
    #[error("the URL must not contain a user name or password; use the credential fields")]
    UserInfo,
    #[error("the URL needs a host name")]
    NoHost,
}

impl FromStr for HttpUrl {
    type Err = HttpUrlError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let url = Url::parse(s.trim()).map_err(|e| HttpUrlError::Parse(e.to_string()))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(HttpUrlError::Scheme);
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(HttpUrlError::UserInfo);
        }
        if url.host_str().is_none_or(str::is_empty) {
            return Err(HttpUrlError::NoHost);
        }
        Ok(Self(url))
    }
}

impl fmt::Display for HttpUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_str())
    }
}

impl Serialize for HttpUrl {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for HttpUrl {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for HttpUrl {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "HttpUrl".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "format": "uri",
            "pattern": "^https?://",
            "description": "An http:// or https:// URL without credentials.",
        })
    }
}

/// A colour written as `#rgb`, `#rrggbb` or `#rrggbbaa`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// Error for an invalid colour.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid colour {0:?}: use #rgb, #rrggbb or #rrggbbaa")]
pub struct ColorError(String);

impl FromStr for Color {
    type Err = ColorError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ColorError(s.to_owned());
        let hex = s.trim().strip_prefix('#').ok_or_else(err)?;
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(err());
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| err());
        let nibble = |i: usize| {
            u8::from_str_radix(&hex[i..=i], 16)
                .map(|v| v * 17)
                .map_err(|_| err())
        };
        match hex.len() {
            3 => Ok(Self {
                r: nibble(0)?,
                g: nibble(1)?,
                b: nibble(2)?,
                a: 255,
            }),
            6 => Ok(Self {
                r: byte(0)?,
                g: byte(2)?,
                b: byte(4)?,
                a: 255,
            }),
            8 => Ok(Self {
                r: byte(0)?,
                g: byte(2)?,
                b: byte(4)?,
                a: byte(6)?,
            }),
            _ => Err(err()),
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)?;
        if self.a != 255 {
            write!(f, "{:02x}", self.a)?;
        }
        Ok(())
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for Color {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Color".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": "^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$",
            "description": "A colour: #rgb, #rrggbb or #rrggbbaa.",
        })
    }
}

/// TLS options of a connection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tls {
    /// PEM file with additional trusted CA certificates (e.g. an internal CA). The Windows
    /// certificate store is always trusted as well.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca_file: Option<PathBuf>,
    /// SHA-256 fingerprint of the server certificate (hex, colons optional). When set, exactly
    /// this certificate is accepted, also when it is self-signed (typical for Proxmox and
    /// OPNsense on their IP address).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint_sha256: Option<String>,
    /// Accept any certificate. Insecure: anyone in the network path can read the credentials.
    /// Prefer `fingerprint_sha256`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub insecure_skip_verify: bool,
}

impl Tls {
    /// The fingerprint as 32 bytes, if set and valid.
    pub fn fingerprint_bytes(&self) -> Option<Result<[u8; 32], String>> {
        self.fingerprint_sha256.as_deref().map(parse_fingerprint)
    }
}

/// Parses a SHA-256 fingerprint in hex, with or without `:` separators.
pub fn parse_fingerprint(s: &str) -> Result<[u8; 32], String> {
    let hex: String = s
        .chars()
        .filter(|c| !matches!(c, ':' | ' ' | '-'))
        .collect();
    if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "{s:?} is not a SHA-256 fingerprint (64 hex digits)"
        ));
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)
            .map_err(|_| format!("{s:?} is not a SHA-256 fingerprint"))?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_url_validation() {
        assert!(
            "https://pve.example.internal:8006"
                .parse::<HttpUrl>()
                .is_ok()
        );
        assert_eq!("ftp://x".parse::<HttpUrl>(), Err(HttpUrlError::Scheme));
        assert_eq!(
            "https://u:p@x".parse::<HttpUrl>(),
            Err(HttpUrlError::UserInfo)
        );
        assert!(matches!(
            "nope".parse::<HttpUrl>(),
            Err(HttpUrlError::Parse(_))
        ));
    }

    #[test]
    fn http_url_join_keeps_base_path() {
        let u: HttpUrl = "https://h.example/sub".parse().unwrap();
        assert_eq!(
            u.join("/api/x").unwrap().as_str(),
            "https://h.example/sub/api/x"
        );
        let u: HttpUrl = "https://h.example".parse().unwrap();
        assert_eq!(
            u.join("api2/json").unwrap().as_str(),
            "https://h.example/api2/json"
        );
    }

    #[test]
    fn colors() {
        assert_eq!(
            "#fff".parse::<Color>().unwrap(),
            Color {
                r: 255,
                g: 255,
                b: 255,
                a: 255
            }
        );
        assert_eq!("#7aa2f7".parse::<Color>().unwrap().to_string(), "#7aa2f7");
        assert_eq!(
            "#11223344".parse::<Color>().unwrap().to_string(),
            "#11223344"
        );
        for bad in ["fff", "#ff", "#ggg", "#12345", "#ä12"] {
            assert!(bad.parse::<Color>().is_err(), "{bad}");
        }
    }

    #[test]
    fn fingerprints() {
        let colon = (0..32)
            .map(|i| format!("{i:02X}"))
            .collect::<Vec<_>>()
            .join(":");
        let bytes = parse_fingerprint(&colon).unwrap();
        assert_eq!(bytes[31], 31);
        assert!(parse_fingerprint("abcd").is_err());
    }
}
