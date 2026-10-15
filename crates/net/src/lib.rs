//! HTTP foundation of Scry's integrations.
//!
//! [`Http`] binds a `reqwest` client to one system: its base URL, how its certificate is trusted
//! ([`tls`]), timeouts, retries of idempotent requests and the classification of failures into
//! [`NetError`]s that the launcher can explain.

pub mod client;
pub mod error;
pub mod tls;

pub use client::{Http, HttpOptions, RetryPolicy};
pub use error::{ErrorKind, NetError};
pub use reqwest::{Method, RequestBuilder, Response, StatusCode, header};
pub use tls::{CertificateInfo, format_fingerprint, inspect};
