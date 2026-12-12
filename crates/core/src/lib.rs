//! The search engine of Scry.
//!
//! Providers ([`Provider`]) deliver [`Item`]s for a [`Query`]; the [`Engine`] routes the query by
//! keyword, calls the providers concurrently with a deadline, ranks their results as they arrive
//! ([`rank`]), and runs the [`Action`]s the user picks, asking for confirmation where the policy
//! requires it and writing the [audit log](history).

pub mod engine;
pub mod history;
pub mod model;
pub mod platform;
pub mod provider;
pub mod query;
pub mod rank;

pub use engine::{
    Engine, EngineConfig, ExecError, ExecResult, ProviderProgress, ProviderState, ProviderSummary,
    Ranked, SearchUpdate, needs_confirmation,
};
pub use history::{AuditEntry, AuditOutcome, History, HistoryError};
pub use model::{Action, ActionKind, Badge, Gestures, Icon, Item, ItemId, Preview, Risk, Tone};
pub use platform::{Platform, PlatformCall, PlatformError, PlatformErrorKind, RecordingPlatform};
pub use provider::{ActionOutcome, Provider, ProviderError, ProviderErrorKind, ProviderInfo};
pub use query::Query;

/// Re-exported for provider implementations.
pub use async_trait::async_trait;
