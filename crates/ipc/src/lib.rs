//! # scry-ipc
//!
//! The protocol between the resident `scry.exe` and its clients (`scryctl`, and through it the
//! Tessera bar), and its transport.
//!
//! * Transport: a Windows named pipe per user and session,
//!   `\\.\pipe\scry-<session>-<user SID>` ([`pipe_name`]). Its DACL admits only the current user
//!   and `SYSTEM`, a medium integrity label keeps sandboxed processes out, remote clients are
//!   rejected, and the server creates the first instance only (a process that created the name
//!   before Scry makes Scry's server fail instead of sharing it). Clients connect with
//!   `SECURITY_IDENTIFICATION` (the server cannot impersonate them) and check that the server
//!   runs as the same user at medium integrity or above before they send anything.
//! * Framing: one JSON document per line, a request at most [`MAX_REQUEST`] bytes, a response at
//!   most [`MAX_RESPONSE`]. One request per connection, answered by exactly one response.
//! * The conventions of `tessera-ipc` (a per-user pipe, its DACL, JSON lines); unlike Tessera,
//!   a client does not fall back to the pipe's owner when the server's token cannot be read, so
//!   an unelevated client does not reach an elevated Scry.

use std::io;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};

#[cfg(windows)]
mod pipe;
#[cfg(windows)]
mod security;

#[cfg(windows)]
pub use pipe::{Handler, pipe_name, request, request_at, serve, serve_at};

/// Protocol version; bumped on incompatible changes.
pub const PROTOCOL_VERSION: u32 = 1;

/// Upper bound of a request (a query is a few hundred bytes).
pub const MAX_REQUEST: usize = 64 * 1024;

/// Upper bound of a response.
pub const MAX_RESPONSE: usize = 1024 * 1024;

/// What a client asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Request {
    /// Is Scry running, and which version?
    Ping,
    /// The health of the homelab as the launcher's status line shows it.
    Status,
    /// Show the launcher, optionally with a query typed in.
    Show {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
    },
    /// Open the settings window, optionally at a section (`integrations`, `secrets`, …).
    Settings {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        section: Option<String>,
    },
    /// Read the configuration file again.
    Reload,
    /// A credential changed outside Scry (`scryctl secrets set`): forget values read from Vault
    /// with the old one.
    SecretsChanged,
}

impl Request {
    /// The kind of request, for logs (a query typed into `show` may be private).
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Ping => "ping",
            Self::Status => "status",
            Self::Show { .. } => "show",
            Self::Settings { .. } => "settings",
            Self::Reload => "reload",
            Self::SecretsChanged => "secrets-changed",
        }
    }
}

/// The answer to a request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Response {
    Pong {
        /// Scry's SemVer version (`0.2.0`, `0.2.0-rc.1`), without the build number.
        version: String,
        protocol: u32,
        /// The build number of the running Scry; absent for a local build (and from a Scry
        /// before it was added).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        build: Option<u32>,
    },
    Status(StatusReport),
    /// Done; `message` says what happened where that is not obvious (a reload's notes).
    Ok {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    Error {
        /// Stable code (`bad-request`, `too-large`, `failed`, …).
        code: String,
        message: String,
    },
}

impl Response {
    pub fn error(code: &str, message: impl Into<String>) -> Self {
        Self::Error {
            code: code.to_owned(),
            message: message.into(),
        }
    }
}

/// Health of a system or of the whole homelab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Health {
    Ok,
    Unknown,
    Degraded,
    Down,
}

/// A problem of one system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// The configured name of the system.
    pub source: String,
    pub title: String,
    pub health: Health,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// The health of the homelab, as the launcher's status line shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusReport {
    /// No system with a status is configured.
    pub empty: bool,
    /// The worst health of all checks; `None` when nothing is configured.
    pub worst: Option<Health>,
    pub ok: usize,
    pub degraded: usize,
    pub down: usize,
    pub unknown: usize,
    /// The worst problems first (at most a few).
    pub problems: Vec<Problem>,
    /// The line of the tray tooltip ("Scry – 2 Störungen"), in Scry's language.
    pub text: String,
    /// The short form for a status bar ("2 Störungen", "OK"), in Scry's language.
    pub short: String,
}

/// Errors of a client.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// Nobody serves the pipe: Scry does not run (in this session, for this user).
    #[error("Scry is not running")]
    NotRunning,
    /// The pipe is served by another user or a sandboxed process.
    #[error("{0}")]
    Refused(String),
    #[error("Scry did not answer in time")]
    Timeout,
    /// The answer was no valid response.
    #[error("unexpected answer from Scry: {0}")]
    Protocol(String),
    #[error("{0}")]
    Io(#[from] io::Error),
}

/// Reads one line of at most `max` bytes (without the line end). `Ok(None)` at the end of the
/// stream before any byte; a longer line is an `InvalidData` error.
pub async fn read_frame<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max: usize,
) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return if line.is_empty() {
                Ok(None)
            } else {
                Ok(Some(line))
            };
        }
        let (chunk, done) = match available.iter().position(|b| *b == b'\n') {
            Some(i) => (&available[..i], Some(i + 1)),
            None => (available, None),
        };
        if line.len() + chunk.len() > max {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "message too large",
            ));
        }
        line.extend_from_slice(chunk);
        let used = done.unwrap_or(available.len());
        reader.consume(used);
        if done.is_some() {
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Ok(Some(line));
        }
    }
}

/// Writes `value` as one JSON line and flushes.
pub async fn write_frame<W: AsyncWrite + Unpin, T: Serialize>(
    writer: &mut W,
    value: &T,
) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    bytes.push(b'\n');
    writer.write_all(&bytes).await?;
    writer.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::BufReader;

    #[test]
    fn requests_and_responses_have_a_stable_form() {
        let show = Request::Show {
            query: Some("px web".into()),
        };
        assert_eq!(
            serde_json::to_string(&show).unwrap(),
            r#"{"type":"show","query":"px web"}"#
        );
        assert_eq!(
            serde_json::to_string(&Request::Ping).unwrap(),
            r#"{"type":"ping"}"#
        );
        let parsed: Request = serde_json::from_str(r#"{"type":"settings"}"#).unwrap();
        assert_eq!(parsed, Request::Settings { section: None });
        let err = Response::error("bad-request", "x");
        assert_eq!(
            serde_json::to_string(&err).unwrap(),
            r#"{"type":"error","code":"bad-request","message":"x"}"#
        );
        assert!(serde_json::from_str::<Request>(r#"{"type":"exec","command":"x"}"#).is_err());
    }

    #[tokio::test]
    async fn frames_are_lines_with_a_limit() {
        let mut r = BufReader::new(&b"{\"a\":1}\r\n{\"b\":2}\nrest"[..]);
        assert_eq!(
            read_frame(&mut r, 100).await.unwrap().unwrap(),
            b"{\"a\":1}"
        );
        assert_eq!(
            read_frame(&mut r, 100).await.unwrap().unwrap(),
            b"{\"b\":2}"
        );
        assert_eq!(read_frame(&mut r, 100).await.unwrap().unwrap(), b"rest");
        assert!(read_frame(&mut r, 100).await.unwrap().is_none());

        let long = [b'x'; 200];
        let mut r = BufReader::with_capacity(16, &long[..]);
        let e = read_frame(&mut r, 100).await.unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
    }

    #[tokio::test]
    async fn written_frames_read_back() {
        let mut buf = Vec::new();
        write_frame(&mut buf, &Request::Reload).await.unwrap();
        assert_eq!(buf, b"{\"type\":\"reload\"}\n");
        let mut r = BufReader::new(&buf[..]);
        let line = read_frame(&mut r, MAX_REQUEST).await.unwrap().unwrap();
        assert_eq!(
            serde_json::from_slice::<Request>(&line).unwrap(),
            Request::Reload
        );
    }
}
