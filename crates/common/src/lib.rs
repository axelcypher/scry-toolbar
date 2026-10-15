//! Shared helpers of Scry: well-known directories, logging set-up and redaction of sensitive
//! values before they reach logs or the user interface.

pub mod logging;
pub mod paths;
pub mod redact;

pub use paths::Paths;

/// Product name used for directories, pipe names and the Credential Manager prefix.
pub const PRODUCT: &str = "Scry";
