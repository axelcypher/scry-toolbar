//! The provider interface every result source implements.

use async_trait::async_trait;
use scry_config::AccessMode;
use serde::Serialize;

use crate::model::{Icon, Item};
use crate::query::Query;

/// Static description of a provider.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProviderInfo {
    /// Unique id: `files`, `apps`, or `<type>.<instance>` for integrations (`proxmox.cluster`).
    pub id: String,
    /// Display name ("Files", "Proxmox cluster").
    pub name: String,
    /// Keyword that scopes a search to this provider ("f", "px"); may be overridden by the user.
    pub keyword: Option<String>,
    /// Takes part in searches without a keyword unless the user switches it off.
    pub global: bool,
    /// Talks to another machine; queried after the remote debounce and shown with a spinner.
    pub remote: bool,
    /// What the user allows ("read-only" hides every action that changes something).
    pub mode: AccessMode,
    /// Ranking weight before user overrides.
    pub weight: f32,
    pub icon: Option<Icon>,
    /// Actions are recorded in the audit log. Off only for Scry's own commands (settings,
    /// reload, quit), which change no system.
    pub audit: bool,
    /// Results describe a moment (open windows, a calculation, a web search for the typed
    /// text): using one is not remembered, so it neither shows up as recent nor ranks higher.
    pub transient: bool,
    /// Has actions that change something (a risk above "safe": stop a VM, close a window, quit
    /// Scry). Only for such a provider does the read-only mode hide anything.
    pub changes: bool,
}

impl ProviderInfo {
    pub fn local(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            keyword: None,
            global: true,
            remote: false,
            mode: AccessMode::Full,
            weight: 1.0,
            icon: None,
            audit: true,
            transient: false,
            changes: false,
        }
    }

    pub fn remote(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            remote: true,
            ..Self::local(id, name)
        }
    }

    pub fn keyword(mut self, k: impl Into<String>) -> Self {
        self.keyword = Some(k.into());
        self
    }

    pub fn global(mut self, global: bool) -> Self {
        self.global = global;
        self
    }

    pub fn mode(mut self, mode: AccessMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn weight(mut self, weight: f32) -> Self {
        self.weight = weight;
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Leaves the provider's actions out of the audit log (see [`ProviderInfo::audit`]).
    pub fn unaudited(mut self) -> Self {
        self.audit = false;
        self
    }

    /// Marks the provider as one with actions that change something (see
    /// [`ProviderInfo::changes`]).
    pub fn changes(mut self, changes: bool) -> Self {
        self.changes = changes;
        self
    }

    /// Marks results as momentary (see [`ProviderInfo::transient`]).
    pub fn transient(mut self) -> Self {
        self.transient = true;
        self
    }
}

/// Category of a provider failure, stable for the user interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderErrorKind {
    /// The configuration of the provider is incomplete or wrong.
    Config,
    /// The system could not be reached or did not answer in time.
    Unavailable,
    /// Credentials are missing, rejected or lack permissions.
    Unauthorized,
    /// The operation is not supported by this provider.
    Unsupported,
    /// The provider was asked for an action of a different item or with bad arguments.
    InvalidRequest,
    /// Anything else.
    Failed,
}

/// Failure of a search or an action, with a message for the user (never containing secrets).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[error("{message}")]
pub struct ProviderError {
    pub kind: ProviderErrorKind,
    pub message: String,
    /// Fine-grained code (`tls`, `vault-sealed`, …) for hints in the user interface.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

impl ProviderError {
    pub fn new(kind: ProviderErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            code: None,
        }
    }

    pub fn config(message: impl Into<String>) -> Self {
        Self::new(ProviderErrorKind::Config, message)
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ProviderErrorKind::Unsupported, message)
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ProviderErrorKind::InvalidRequest, message)
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(ProviderErrorKind::Failed, message)
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }
}

impl From<scry_net::NetError> for ProviderError {
    fn from(e: scry_net::NetError) -> Self {
        use scry_net::ErrorKind as K;
        let kind = match e.kind() {
            K::Config => ProviderErrorKind::Config,
            K::Unauthorized | K::Forbidden => ProviderErrorKind::Unauthorized,
            K::Unreachable | K::Timeout | K::Tls | K::RateLimited | K::Server => {
                ProviderErrorKind::Unavailable
            }
            K::NotFound | K::Client | K::Decode => ProviderErrorKind::Failed,
        };
        let code = serde_json::to_value(e.kind())
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned));
        Self {
            kind,
            message: e.to_string(),
            code,
        }
    }
}

impl From<scry_secrets::SecretError> for ProviderError {
    fn from(e: scry_secrets::SecretError) -> Self {
        let kind = if e.is_transient() {
            ProviderErrorKind::Unavailable
        } else {
            ProviderErrorKind::Unauthorized
        };
        Self {
            kind,
            message: e.to_string(),
            code: Some(e.code().to_owned()),
        }
    }
}

/// What happened after an action.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ActionOutcome {
    /// Confirmation shown as a toast ("VM 100 is starting").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Hide the launcher.
    pub close: bool,
    /// Run the current query again (e.g. to show a new state).
    pub refresh: bool,
    /// Replace the query.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set_query: Option<String>,
    /// Code of a standard message (`copied`) the user interface shows in its own language
    /// instead of `message`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

impl ActionOutcome {
    pub fn closed() -> Self {
        Self {
            close: true,
            ..Self::default()
        }
    }

    pub fn message(message: impl Into<String>) -> Self {
        Self {
            message: Some(message.into()),
            ..Self::default()
        }
    }

    pub fn refreshed(mut self) -> Self {
        self.refresh = true;
        self
    }
}

/// A source of results.
///
/// Implementations must be cheap to call concurrently: the engine runs every provider of a query
/// in parallel and drops calls that exceed the search timeout or belong to an outdated query.
#[async_trait]
pub trait Provider: Send + Sync {
    fn info(&self) -> ProviderInfo;

    /// Results for a query. `query.text` is the input without the keyword. Item ids only need
    /// to be unique within the provider.
    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError>;

    /// Runs an `Invoke` action of one of this provider's items. `item_id` is the provider's own
    /// id (without the provider prefix).
    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &serde_json::Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let _ = (item_id, args);
        Err(ProviderError::unsupported(format!(
            "{} has no action {command:?}",
            self.info().name
        )))
    }

    /// A result of this provider kept for the "recent" list, brought up to date before it is
    /// shown again. The history keeps a copy of the result as it was used; a provider whose
    /// actions depend on settings (what Enter does) returns them as it would offer them now.
    /// `item_id` is the provider's own id. The default keeps the copy as it is.
    ///
    /// Runs in the search, for every recent result of the provider: it must be quick and must
    /// not wait for the network or the disk. The engine keeps the id, checks the actions as for
    /// a search result and keeps only safe ones; after a panic the result is left out.
    fn refresh(&self, item_id: &str, item: Item) -> Item {
        let _ = item_id;
        item
    }
}
