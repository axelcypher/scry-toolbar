//! The search engine: routes a query to providers, collects and ranks their results as they
//! arrive, and runs the actions the user picks.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use parking_lot::{Mutex, RwLock};
use scry_config::{AccessMode, ConfirmPolicy, ProviderSettings};
use serde::Serialize;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::history::{AuditEntry, AuditOutcome, History, now_unix};
use crate::model::{Action, ActionKind, Icon, Item, Preview, Risk};
use crate::platform::{Platform, PlatformError};
use crate::provider::{ActionOutcome, Provider, ProviderError, ProviderErrorKind, ProviderInfo};
use crate::query::{Query, split_keyword};
use crate::rank::{QueryMatcher, combine};

/// Results kept per provider for one query unless configured otherwise.
pub const DEFAULT_PROVIDER_RESULTS: u16 = 30;
/// Time an `Invoke` action may take.
pub const ACTION_TIMEOUT: Duration = Duration::from_secs(60);
/// Results shown for an empty launcher.
const RECENT_RESULTS: usize = 12;
/// Generations whose items stay executable (the visible one and the ones just before it).
const KEEP_GENERATIONS: u64 = 3;

/// Engine settings, derived from the configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineConfig {
    pub timeout: Duration,
    pub remote_debounce: Duration,
    pub max_results: usize,
    pub frecency: bool,
    pub confirm: ConfirmPolicy,
    pub audit: bool,
    pub audit_retention: Duration,
    pub frecency_half_life: Duration,
    /// How long a confirmation token stays valid.
    pub confirmation_ttl: Duration,
    /// Keyword of the providers asked when nothing else matched; empty disables it.
    pub fallback: String,
    /// The empty launcher lists recently used results.
    pub recent: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self::from(&scry_config::Config::default())
    }
}

impl From<&scry_config::Config> for EngineConfig {
    fn from(c: &scry_config::Config) -> Self {
        Self {
            timeout: c.search.timeout.get(),
            remote_debounce: c.search.remote_debounce.get(),
            max_results: usize::from(c.search.max_results),
            frecency: c.search.frecency,
            confirm: c.actions.confirm,
            audit: c.actions.audit_log,
            audit_retention: c.actions.audit_retention.get(),
            frecency_half_life: c.search.frecency_half_life.get(),
            confirmation_ttl: CONFIRMATION_TTL,
            fallback: c.search.fallback.to_lowercase(),
            recent: c.search.recent,
        }
    }
}

/// A provider with the user's overrides applied.
struct Registered {
    provider: Arc<dyn Provider>,
    info: ProviderInfo,
    enabled: bool,
    global: bool,
    keyword: Option<String>,
    weight: f32,
    max_results: usize,
}

/// Effective settings of a provider, for the settings window.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProviderSummary {
    pub info: ProviderInfo,
    pub enabled: bool,
    pub global: bool,
    pub keyword: Option<String>,
    pub weight: f32,
    pub max_results: usize,
}

/// State of one provider for the current query.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum ProviderState {
    Pending,
    Done { results: usize, ms: u64 },
    Failed { error: ProviderError, ms: u64 },
    TimedOut,
}

/// A provider taking part in the current query.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProviderProgress {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub state: ProviderState,
}

/// A ranked result as the user interface receives it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ranked {
    /// The item; its id is the global id `<provider>:<native id>`.
    pub item: Item,
    pub provider: String,
    pub provider_name: String,
    pub score: f32,
    /// Whether the default action asks for confirmation under the current policy.
    pub confirm_default: bool,
}

/// One update of a running search. Every update carries the complete current list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchUpdate {
    pub generation: u64,
    pub query: Query,
    pub items: Vec<Ranked>,
    pub providers: Vec<ProviderProgress>,
    /// Display names of the providers a keyword limited the search to.
    pub scope: Vec<String>,
    /// The results come from the fallback (nothing else matched).
    pub fallback: bool,
    /// No more updates follow for this generation.
    pub done: bool,
}

/// Why an action did not run.
///
/// Serialises as a flat object for the user interface:
/// `{ "error": "<code>", "message": "<text>" }` plus `risk`, `prompt` and `token` for
/// `confirmation-required`, `provider` for `read-only` and `kind`/`code` for `provider`.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ExecError {
    #[error("the result is no longer available; search again")]
    UnknownItem,
    #[error("the result has no action {0:?}")]
    UnknownAction(String),
    #[error("{prompt}")]
    ConfirmationRequired {
        risk: Risk,
        prompt: String,
        /// Pass this to `execute` to confirm; valid once, for this item and action only.
        token: String,
    },
    #[error("{provider} is read-only; actions that change something are disabled")]
    ReadOnly { provider: String },
    #[error("{0}")]
    Provider(ProviderError),
    #[error("{0}")]
    Platform(PlatformError),
    #[error("{0}")]
    NotAllowed(String),
    #[error("the audit log cannot be written, so the action was not run: {0}")]
    AuditUnavailable(String),
}

impl ExecError {
    /// Stable code of the error.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownItem => "unknown-item",
            Self::UnknownAction(_) => "unknown-action",
            Self::ConfirmationRequired { .. } => "confirmation-required",
            Self::ReadOnly { .. } => "read-only",
            Self::Provider(_) => "provider",
            Self::Platform(_) => "platform",
            Self::NotAllowed(_) => "not-allowed",
            Self::AuditUnavailable(_) => "audit-unavailable",
        }
    }
}

impl Serialize for ExecError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("error", self.code())?;
        map.serialize_entry("message", &self.to_string())?;
        match self {
            Self::ConfirmationRequired {
                risk,
                prompt,
                token,
            } => {
                map.serialize_entry("risk", risk)?;
                map.serialize_entry("prompt", prompt)?;
                map.serialize_entry("token", token)?;
            }
            Self::ReadOnly { provider } => map.serialize_entry("provider", provider)?,
            Self::Platform(e) => {
                map.serialize_entry("code", &e.kind)?;
                if let Some(t) = &e.target {
                    map.serialize_entry("target", t)?;
                }
                if let Some(d) = &e.detail {
                    map.serialize_entry("detail", d)?;
                }
            }
            Self::Provider(e) => {
                map.serialize_entry("kind", &e.kind)?;
                if let Some(code) = &e.code {
                    map.serialize_entry("code", code)?;
                }
            }
            _ => {}
        }
        map.end()
    }
}

/// Result of a successful action.
pub type ExecResult = ActionOutcome;

#[derive(Debug, Clone)]
struct Cached {
    generation: u64,
    item: Item,
    provider: String,
}

/// The search engine. Cheap to clone; clones share all state.
#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("generation", &self.inner.generation.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

struct Inner {
    /// Where searches run when the caller is outside a Tokio runtime: the runtime current at
    /// [`Engine::new`], or the one given with [`Engine::set_runtime`].
    runtime: Mutex<Option<tokio::runtime::Handle>>,
    providers: RwLock<Vec<Arc<Registered>>>,
    history: Option<Arc<History>>,
    config: RwLock<EngineConfig>,
    platform: Arc<dyn Platform>,
    generation: AtomicU64,
    current: Mutex<Option<CancellationToken>>,
    cache: Mutex<HashMap<String, Cached>>,
    confirmations: Mutex<HashMap<String, Confirmation>>,
}

impl Engine {
    pub fn new(
        platform: Arc<dyn Platform>,
        history: Option<Arc<History>>,
        config: EngineConfig,
    ) -> Self {
        if let Some(h) = &history {
            h.set_half_life(config.frecency_half_life);
        }
        Self {
            inner: Arc::new(Inner {
                runtime: Mutex::new(tokio::runtime::Handle::try_current().ok()),
                providers: RwLock::new(Vec::new()),
                history,
                config: RwLock::new(config),
                platform,
                generation: AtomicU64::new(0),
                current: Mutex::new(None),
                cache: Mutex::new(HashMap::new()),
                confirmations: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// The runtime searches run on when [`Engine::search`] is called outside one (a synchronous
    /// command on the main thread of a window toolkit).
    pub fn set_runtime(&self, handle: tokio::runtime::Handle) {
        *self.inner.runtime.lock() = Some(handle);
    }

    pub fn set_config(&self, config: EngineConfig) {
        if let Some(h) = &self.inner.history {
            h.set_half_life(config.frecency_half_life);
        }
        *self.inner.config.write() = config;
    }

    pub fn history(&self) -> Option<&Arc<History>> {
        self.inner.history.as_ref()
    }

    /// Replaces the providers. Overrides come from `[providers.<id>]`. Providers with an id
    /// containing ':' (reserved as separator) or a duplicate id are ignored with a warning.
    pub fn set_providers(
        &self,
        providers: Vec<Arc<dyn Provider>>,
        overrides: &IndexMap<String, ProviderSettings>,
    ) {
        let mut out: Vec<Arc<Registered>> = Vec::with_capacity(providers.len());
        for provider in providers {
            let info = provider.info();
            if info.id.is_empty()
                || info.id.contains(':')
                || out.iter().any(|r| r.info.id == info.id)
            {
                tracing::warn!(id = %info.id, "provider ignored: empty, duplicate or containing ':'");
                continue;
            }
            let o = overrides.get(&info.id).cloned().unwrap_or_default();
            let weight = o.weight.unwrap_or(info.weight);
            // The configuration can force read-only, never lift it.
            let mut info = info;
            if o.mode == Some(AccessMode::ReadOnly) {
                info.mode = AccessMode::ReadOnly;
            }
            out.push(Arc::new(Registered {
                enabled: o.enabled.unwrap_or(true),
                global: o.global.unwrap_or(info.global),
                keyword: o
                    .keyword
                    .clone()
                    .or_else(|| info.keyword.clone())
                    .map(|k| k.to_lowercase()),
                weight: if weight.is_finite() {
                    weight.clamp(0.1, 3.0)
                } else {
                    1.0
                },
                max_results: usize::from(
                    o.max_results
                        .unwrap_or(DEFAULT_PROVIDER_RESULTS)
                        .clamp(1, 200),
                ),
                provider,
                info,
            }));
        }
        // Results already on screen stay executable, but are checked against the new provider
        // settings (access mode, action policy) when the user picks them.
        *self.inner.providers.write() = out;
    }

    /// The registered providers with their effective settings.
    pub fn providers(&self) -> Vec<ProviderSummary> {
        self.inner
            .providers
            .read()
            .iter()
            .map(|r| ProviderSummary {
                info: r.info.clone(),
                enabled: r.enabled,
                global: r.global,
                keyword: r.keyword.clone(),
                weight: r.weight,
                max_results: r.max_results,
            })
            .collect()
    }

    /// Cancels the running search (the launcher was hidden).
    pub fn cancel(&self) {
        if let Some(token) = self.inner.current.lock().take() {
            token.cancel();
        }
    }

    /// Starts a search and returns its updates. A newer search cancels this one; its receiver
    /// then simply ends. It runs on the caller's Tokio runtime, else on the engine's own
    /// ([`Engine::set_runtime`]); without either the receiver ends at once (logged as an error).
    pub fn search(&self, raw: &str) -> mpsc::UnboundedReceiver<SearchUpdate> {
        let token = CancellationToken::new();
        // Number and token are assigned under one lock: of two concurrent calls, the one with
        // the higher generation is always the one whose token stays current.
        let generation = {
            let mut current = self.inner.current.lock();
            let generation = self.inner.generation.fetch_add(1, Ordering::SeqCst) + 1;
            if let Some(old) = current.replace(token.clone()) {
                old.cancel();
            }
            generation
        };
        let (tx, rx) = mpsc::unbounded_channel();
        let inner = self.inner.clone();
        let raw = raw.to_owned();
        let runtime = tokio::runtime::Handle::try_current()
            .ok()
            .or_else(|| self.inner.runtime.lock().clone());
        match runtime {
            Some(rt) => {
                rt.spawn(async move {
                    run_search(inner, raw, generation, token, tx).await;
                });
            }
            None => tracing::error!("search called outside a Tokio runtime; no results"),
        }
        rx
    }

    /// Runs an action of a result from the current (or a recent) result list.
    ///
    /// Actions that need confirmation under the policy run in two steps: the first call returns
    /// [`ExecError::ConfirmationRequired`] with a token, and nothing happens; the second call
    /// passes that token. A token is bound to the item and the action, can be used once and
    /// expires after `EngineConfig::confirmation_ttl` ([`CONFIRMATION_TTL`] by default). `query` is the text the user typed, for frecency.
    pub async fn execute(
        &self,
        item_id: &str,
        action_id: &str,
        confirmation: Option<&str>,
        query: &str,
    ) -> Result<ExecResult, ExecError> {
        let (item, provider_id) = self.lookup(item_id).ok_or(ExecError::UnknownItem)?;
        let action = item
            .find_action(action_id)
            .cloned()
            .ok_or_else(|| ExecError::UnknownAction(action_id.to_owned()))?;
        // A result whose provider has been removed or reconfigured is not executed at all: its
        // access mode and action policy can no longer be checked.
        let registered = self
            .inner
            .providers
            .read()
            .iter()
            .find(|r| r.info.id == provider_id && r.enabled)
            .cloned()
            .ok_or(ExecError::UnknownItem)?;

        if action.risk != Risk::Safe && registered.info.mode == AccessMode::ReadOnly {
            self.audit_once(
                &provider_id,
                &item,
                &action,
                AuditOutcome::Refused,
                Some("read-only".to_owned()),
            );
            return Err(ExecError::ReadOnly {
                provider: registered.info.name.clone(),
            });
        }
        if let Err(reason) = action_allowed(&registered.info, &action) {
            self.audit_once(
                &provider_id,
                &item,
                &action,
                AuditOutcome::Refused,
                Some(reason.clone()),
            );
            return Err(ExecError::NotAllowed(reason));
        }
        let policy = self.inner.config.read().confirm;
        if needs_confirmation(action.risk, policy)
            && !self.take_confirmation(confirmation, &item.id, &action.id)
        {
            let token = self.issue_confirmation(&item.id, &action.id);
            return Err(ExecError::ConfirmationRequired {
                risk: action.risk,
                prompt: format!("{} \u{201c}{}\u{201d}?", action.title, item.title),
                token,
            });
        }

        // Everything that changes a system is logged before it runs, so a crash in the middle
        // still leaves a trace; if the log cannot be written, the action does not run.
        let audited = registered.info.audit
            && (action.risk != Risk::Safe || matches!(action.kind, ActionKind::Invoke { .. }));
        let audit_id = if audited {
            match self.audit_start(&provider_id, &item, &action) {
                Ok(id) => id,
                Err(e) => return Err(ExecError::AuditUnavailable(e)),
            }
        } else {
            None
        };

        let result = self.run(&item, &action, &provider_id, &registered).await;
        if let Some(id) = audit_id {
            let (outcome, message) = match &result {
                Ok(o) => (AuditOutcome::Ok, o.message.clone()),
                Err(e) => (AuditOutcome::Failed, Some(e.to_string())),
            };
            self.audit_finish(id, outcome, message);
        }
        if result.is_ok()
            && !registered.info.transient
            && let Some(h) = &self.inner.history
            && let Err(e) = h.record(&item, query)
        {
            tracing::warn!(error = %e, "cannot record history");
        }
        result
    }

    fn issue_confirmation(&self, item_id: &str, action_id: &str) -> String {
        let mut pending = self.inner.confirmations.lock();
        let ttl = self.inner.config.read().confirmation_ttl;
        pending.retain(|_, c| c.issued.elapsed() < ttl);
        let token = new_token();
        pending.insert(
            token.clone(),
            Confirmation {
                item_id: item_id.to_owned(),
                action_id: action_id.to_owned(),
                issued: Instant::now(),
            },
        );
        token
    }

    /// Consumes a confirmation token if it was issued for this item and action and is fresh.
    fn take_confirmation(&self, token: Option<&str>, item_id: &str, action_id: &str) -> bool {
        let Some(token) = token else { return false };
        let mut pending = self.inner.confirmations.lock();
        match pending.remove(token) {
            Some(c) => {
                c.item_id == item_id
                    && c.action_id == action_id
                    && c.issued.elapsed() < self.inner.config.read().confirmation_ttl
            }
            None => false,
        }
    }
    /// Forgets a result in the history (it no longer shows up as recent or ranks higher).
    pub fn forget(&self, item_id: &str) {
        if let Some(h) = &self.inner.history
            && let Err(e) = h.forget(item_id)
        {
            tracing::warn!(error = %e, "cannot update history");
        }
    }

    fn lookup(&self, item_id: &str) -> Option<(Item, String)> {
        if let Some(c) = self.inner.cache.lock().get(item_id) {
            return Some((c.item.clone(), c.provider.clone()));
        }
        None
    }

    async fn run(
        &self,
        item: &Item,
        action: &Action,
        provider_id: &str,
        registered: &Registered,
    ) -> Result<ExecResult, ExecError> {
        let platform = &self.inner.platform;
        match &action.kind {
            ActionKind::Open { target } => platform
                .open(&open_target(&registered.info, target))
                .map(|()| ActionOutcome::closed())
                .map_err(ExecError::Platform),
            ActionKind::Launch {
                program,
                args,
                cwd,
                elevated,
            } => platform
                .launch(program, args, cwd.as_deref(), *elevated)
                .map(|()| ActionOutcome::closed())
                .map_err(ExecError::Platform),
            ActionKind::Copy { text } => platform
                .copy(text)
                .map(|()| ActionOutcome {
                    close: true,
                    message: Some("Copied".to_owned()),
                    code: Some("copied".to_owned()),
                    ..ActionOutcome::default()
                })
                .map_err(ExecError::Platform),
            ActionKind::Reveal { path } => platform
                .reveal(path)
                .map(|()| ActionOutcome::closed())
                .map_err(ExecError::Platform),
            ActionKind::SetQuery { text } => Ok(ActionOutcome {
                set_query: Some(text.clone()),
                ..ActionOutcome::default()
            }),
            ActionKind::Invoke { command, args } => {
                let native = item
                    .id
                    .strip_prefix(provider_id)
                    .and_then(|s| s.strip_prefix(':'))
                    .unwrap_or(&item.id);
                match tokio::time::timeout(
                    ACTION_TIMEOUT,
                    registered.provider.execute(native, command, args),
                )
                .await
                {
                    Ok(Ok(outcome)) => Ok(outcome),
                    Ok(Err(e)) => Err(ExecError::Provider(e)),
                    Err(_) => Err(ExecError::Provider(ProviderError::new(
                        ProviderErrorKind::Unavailable,
                        format!(
                            "{} did not finish the action within {}s",
                            registered.info.name,
                            ACTION_TIMEOUT.as_secs()
                        ),
                    ))),
                }
            }
        }
    }

    fn audit_entry(
        &self,
        provider: &str,
        item: &Item,
        action: &Action,
        outcome: AuditOutcome,
        message: Option<String>,
    ) -> AuditEntry {
        AuditEntry {
            at: now_unix(),
            provider: provider.to_owned(),
            item_id: item.id.clone(),
            item_title: item.title.clone(),
            action_id: action.id.clone(),
            action_title: action.title.clone(),
            risk: action.risk,
            outcome,
            message,
        }
    }

    /// Records the start of an action. `Ok(None)` when auditing is off or there is no history
    /// database; `Err` when the entry cannot be written.
    fn audit_start(
        &self,
        provider: &str,
        item: &Item,
        action: &Action,
    ) -> Result<Option<i64>, String> {
        if !self.inner.config.read().audit {
            return Ok(None);
        }
        let Some(h) = &self.inner.history else {
            return Err("the audit log is enabled but no history database is available".to_owned());
        };
        let entry = self.audit_entry(provider, item, action, AuditOutcome::Started, None);
        h.audit(&entry).map(Some).map_err(|e| e.to_string())
    }

    fn audit_finish(&self, id: i64, outcome: AuditOutcome, message: Option<String>) {
        if let Some(h) = &self.inner.history
            && let Err(e) = h.audit_finish(id, outcome, message.as_deref())
        {
            tracing::warn!(error = %e, "cannot complete the audit log entry");
        }
    }

    /// Records an action that did not run (refused).
    fn audit_once(
        &self,
        provider: &str,
        item: &Item,
        action: &Action,
        outcome: AuditOutcome,
        message: Option<String>,
    ) {
        if !self.inner.config.read().audit {
            return;
        }
        let Some(h) = &self.inner.history else { return };
        if let Err(e) = h.audit(&self.audit_entry(provider, item, action, outcome, message)) {
            tracing::warn!(error = %e, "cannot write the audit log");
        }
    }

    /// Periodic maintenance: drops old usage and audit entries. Call at start-up and daily.
    pub fn maintain(&self) {
        let retention = self.inner.config.read().audit_retention;
        if let Some(h) = &self.inner.history
            && let Err(e) = h.prune(retention)
        {
            tracing::warn!(error = %e, "cannot prune the history");
        }
    }
}

/// Lifetime of a confirmation token.
pub const CONFIRMATION_TTL: Duration = Duration::from_secs(120);

#[derive(Debug, Clone)]
struct Confirmation {
    item_id: String,
    action_id: String,
    issued: Instant,
}

/// A token nobody can guess from outside the process: time, a counter and the address of a
/// fresh allocation, mixed with SipHash (randomly keyed per process by `RandomState`).
fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let state = std::collections::hash_map::RandomState::new();
    let mut h = state.build_hasher();
    h.write_u64(COUNTER.fetch_add(1, Ordering::SeqCst));
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    let marker = Box::new(0u8);
    h.write_usize(std::ptr::from_ref::<u8>(&marker) as usize);
    let a = h.finish();
    let mut h2 = std::collections::hash_map::RandomState::new().build_hasher();
    h2.write_u64(a);
    format!("{a:016x}{:016x}", h2.finish())
}

/// The address handed to the shell: for remote providers the normalised, percent-encoded URL
/// that [`action_allowed`] checked (no surrounding whitespace, quotes or control characters that
/// a URL handler could take as extra arguments); for local providers the target unchanged.
fn open_target(info: &ProviderInfo, target: &str) -> String {
    if info.remote
        && let Ok(u) = url::Url::parse(target)
    {
        return u.into();
    }
    target.to_owned()
}

/// Which actions a provider may offer. Results of remote providers come from data of other
/// machines (router names, entity attributes, repository links), so they may only open web
/// addresses; starting programs or showing local files is reserved for local providers.
pub fn action_allowed(info: &ProviderInfo, action: &Action) -> Result<(), String> {
    if !info.remote {
        return Ok(());
    }
    match &action.kind {
        ActionKind::Open { target } => match url::Url::parse(target) {
            Ok(u) if matches!(u.scheme(), "http" | "https") => Ok(()),
            _ => Err(format!(
                "{} may only open http(s) addresses, not {:?}",
                info.name,
                scry_common::redact::truncate(target, 80)
            )),
        },
        ActionKind::Launch { .. } | ActionKind::Reveal { .. } => Err(format!(
            "{} is a remote system and may not start programs or show local files",
            info.name
        )),
        ActionKind::Copy { .. } | ActionKind::SetQuery { .. } | ActionKind::Invoke { .. } => Ok(()),
    }
}
/// Whether an action of this risk asks for confirmation under the policy.
pub fn needs_confirmation(risk: Risk, policy: ConfirmPolicy) -> bool {
    match (risk, policy) {
        (Risk::Safe, _) | (_, ConfirmPolicy::Never) => false,
        (Risk::Dangerous, _) => true,
        (Risk::Change, ConfirmPolicy::Changes) => true,
        (Risk::Change, ConfirmPolicy::Dangerous) => false,
    }
}

/// Selects the providers for a raw input. Returns the query and the providers.
fn route(
    raw: &str,
    generation: u64,
    providers: &[Arc<Registered>],
) -> (Query, Vec<Arc<Registered>>, bool) {
    let enabled: Vec<&Arc<Registered>> = providers.iter().filter(|r| r.enabled).collect();
    let keywords = enabled.iter().filter_map(|r| r.keyword.as_deref());
    if let Some((keyword, text)) = split_keyword(raw, keywords) {
        let scoped: Vec<Arc<Registered>> = enabled
            .iter()
            .filter(|r| r.keyword.as_deref() == Some(keyword.as_str()))
            .map(|r| Arc::clone(r))
            .collect();
        let query = Query {
            raw: raw.to_owned(),
            text,
            keyword: Some(keyword),
            generation,
        };
        return (query, scoped, true);
    }
    let query = Query::new(raw, generation);
    let global = enabled
        .iter()
        .filter(|r| r.global)
        .map(|r| Arc::clone(r))
        .collect();
    (query, global, false)
}

struct Outcome {
    result: Result<Vec<Item>, ProviderError>,
    timed_out: bool,
    ms: u64,
}

async fn run_search(
    inner: Arc<Inner>,
    raw: String,
    generation: u64,
    token: CancellationToken,
    tx: mpsc::UnboundedSender<SearchUpdate>,
) {
    let config = inner.config.read().clone();
    let providers = inner.providers.read().clone();
    let (query, selected, scoped) = route(&raw, generation, &providers);
    let scope = if scoped {
        selected.iter().map(|r| r.info.name.clone()).collect()
    } else {
        Vec::new()
    };

    // An empty launcher shows recently used results (unless they are switched off).
    if raw.trim().is_empty() {
        let items = if config.recent {
            recent_items(&inner, generation, &providers)
        } else {
            Vec::new()
        };
        let _ = tx.send(SearchUpdate {
            generation,
            query,
            items,
            providers: Vec::new(),
            scope,
            fallback: false,
            done: true,
        });
        return;
    }

    let mut collector = Collector::new(&inner, &config, query.clone(), scope, generation);
    collector.start(&selected);
    let results = fan_out(&selected, &query, &config, &token);
    collector.consume(results, &tx, &token).await;
    if token.is_cancelled() {
        return;
    }

    // Nothing matched: ask the fallback providers with the whole input.
    let fallback_providers: Vec<Arc<Registered>> =
        if collector.items.is_empty() && !config.fallback.is_empty() && !query.text.is_empty() {
            providers
                .iter()
                .filter(|r| r.enabled && r.keyword.as_deref() == Some(config.fallback.as_str()))
                .filter(|r| !selected.iter().any(|s| s.info.id == r.info.id))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
    if fallback_providers.is_empty() {
        collector.finish(&tx);
        return;
    }
    let fallback_query = Query {
        raw: raw.clone(),
        text: raw.trim().to_owned(),
        keyword: None,
        generation,
    };
    collector.fallback = true;
    collector.query = fallback_query.clone();
    collector.start(&fallback_providers);
    let results = fan_out(&fallback_providers, &fallback_query, &config, &token);
    collector.consume(results, &tx, &token).await;
    if !token.is_cancelled() {
        collector.finish(&tx);
    }
}

/// Starts every provider and returns the channel of their outcomes, in completion order.
fn fan_out(
    selected: &[Arc<Registered>],
    query: &Query,
    config: &EngineConfig,
    token: &CancellationToken,
) -> (usize, mpsc::UnboundedReceiver<(usize, Outcome)>) {
    let (otx, orx) = mpsc::unbounded_channel();
    for (index, registered) in selected.iter().enumerate() {
        let registered = Arc::clone(registered);
        let query = query.clone();
        let token = token.clone();
        let otx = otx.clone();
        let timeout = config.timeout;
        let debounce = if registered.info.remote {
            config.remote_debounce
        } else {
            Duration::ZERO
        };
        tokio::spawn(async move {
            if !debounce.is_zero() {
                tokio::select! {
                    () = token.cancelled() => return,
                    () = tokio::time::sleep(debounce) => {}
                }
            }
            let started = Instant::now();
            // The provider runs in its own task: a panic inside it ends only that task and is
            // reported as a failure instead of leaving the provider pending forever.
            let name = registered.info.name.clone();
            let mut call = tokio::spawn(async move { registered.provider.search(&query).await });
            let joined = tokio::select! {
                () = token.cancelled() => {
                    call.abort();
                    return;
                }
                r = tokio::time::timeout(timeout, &mut call) => r,
            };
            let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let outcome = match joined {
                Ok(Ok(result)) => Outcome {
                    result,
                    timed_out: false,
                    ms,
                },
                Ok(Err(join_error)) => {
                    tracing::error!(provider = %name, error = %join_error, "provider crashed");
                    Outcome {
                        result: Err(ProviderError::failed(format!(
                            "{name} crashed while searching"
                        ))
                        .with_code("crashed")),
                        timed_out: false,
                        ms,
                    }
                }
                Err(_) => {
                    call.abort();
                    Outcome {
                        result: Ok(Vec::new()),
                        timed_out: true,
                        ms,
                    }
                }
            };
            let _ = otx.send((index, outcome));
        });
    }
    (selected.len(), orx)
}

/// Collects provider results into the ranked list of one generation.
struct Collector<'a> {
    inner: &'a Inner,
    config: &'a EngineConfig,
    query: Query,
    scope: Vec<String>,
    generation: u64,
    fallback: bool,
    items: Vec<Ranked>,
    progress: Vec<ProviderProgress>,
    /// Registered providers of the current round, by index.
    round: Vec<Arc<Registered>>,
    round_offset: usize,
}

impl<'a> Collector<'a> {
    fn new(
        inner: &'a Inner,
        config: &'a EngineConfig,
        query: Query,
        scope: Vec<String>,
        generation: u64,
    ) -> Self {
        Self {
            inner,
            config,
            query,
            scope,
            generation,
            fallback: false,
            items: Vec::new(),
            progress: Vec::new(),
            round: Vec::new(),
            round_offset: 0,
        }
    }

    fn start(&mut self, providers: &[Arc<Registered>]) {
        self.round_offset = self.progress.len();
        self.round = providers.to_vec();
        for r in providers {
            self.progress.push(ProviderProgress {
                id: r.info.id.clone(),
                name: r.info.name.clone(),
                state: ProviderState::Pending,
            });
        }
    }

    async fn consume(
        &mut self,
        (count, mut rx): (usize, mpsc::UnboundedReceiver<(usize, Outcome)>),
        tx: &mpsc::UnboundedSender<SearchUpdate>,
        token: &CancellationToken,
    ) {
        let mut remaining = count;
        while remaining > 0 {
            let next = tokio::select! {
                () = token.cancelled() => return,
                n = rx.recv() => n,
            };
            let Some((index, outcome)) = next else { return };
            remaining -= 1;
            self.apply(index, outcome);
            if remaining > 0 {
                self.send(tx, false);
            }
        }
    }

    fn apply(&mut self, index: usize, outcome: Outcome) {
        let Some(registered) = self.round.get(index).cloned() else {
            return;
        };
        let slot = self.round_offset + index;
        let state = if outcome.timed_out {
            ProviderState::TimedOut
        } else {
            match outcome.result {
                Ok(items) => {
                    let ranked =
                        rank_batch(self.inner, self.config, &self.query, &registered, items);
                    let n = ranked.len();
                    self.items.extend(ranked);
                    ProviderState::Done {
                        results: n,
                        ms: outcome.ms,
                    }
                }
                Err(error) => {
                    tracing::debug!(provider = %registered.info.id, %error, "provider failed");
                    ProviderState::Failed {
                        error,
                        ms: outcome.ms,
                    }
                }
            }
        };
        if let Some(p) = self.progress.get_mut(slot) {
            p.state = state;
        }
        sort_ranked(&mut self.items);
        self.items.truncate(self.config.max_results);
    }

    fn send(&self, tx: &mpsc::UnboundedSender<SearchUpdate>, done: bool) {
        cache_items(self.inner, self.generation, &self.items);
        let _ = tx.send(SearchUpdate {
            generation: self.generation,
            query: self.query.clone(),
            items: self.items.clone(),
            providers: self.progress.clone(),
            scope: self.scope.clone(),
            fallback: self.fallback,
            done,
        });
    }

    fn finish(&mut self, tx: &mpsc::UnboundedSender<SearchUpdate>) {
        // The final update never shows a provider as still running.
        for p in &mut self.progress {
            if p.state == ProviderState::Pending {
                p.state = ProviderState::Failed {
                    error: ProviderError::failed(format!("{} did not report a result", p.name))
                        .with_code("no-result"),
                    ms: 0,
                };
            }
        }
        self.send(tx, true);
    }
}

/// Whether an icon or preview points into the local file system (or a network share).
fn is_local_reference(icon: &Icon) -> bool {
    matches!(icon, Icon::File(_))
}

/// Results of remote systems must not make Scry read local files or network shares for icons
/// or previews: a path like `\\host\share\x.exe` from another machine would make Windows
/// connect to that host with the user's credentials.
fn strip_local_references(item: &mut Item) {
    if item.icon.as_ref().is_some_and(is_local_reference) {
        item.icon = None;
    }
    for a in &mut item.actions {
        if a.icon.as_ref().is_some_and(is_local_reference) {
            a.icon = None;
        }
    }
    if matches!(item.preview, Some(Preview::Image(_))) {
        item.preview = None;
    }
}

/// Ranks one provider's results: filter, score, apply the access mode, prefix ids.
/// What every result of a provider goes through before the launcher sees it, from a search or
/// refreshed for the recent list: actions it may not offer are dropped (results of remote
/// systems only open web addresses, a read-only provider shows no changes), and results of
/// remote systems lose references to local files. `false`: no action is left.
fn sanitize(registered: &Registered, item: &mut Item) -> bool {
    let read_only = registered.info.mode == AccessMode::ReadOnly;
    item.actions.retain(|a| {
        let allowed = action_allowed(&registered.info, a);
        if let Err(reason) = &allowed {
            tracing::debug!(provider = %registered.info.id, %reason, "action dropped");
        }
        allowed.is_ok() && (!read_only || a.risk == Risk::Safe)
    });
    if item.actions.is_empty() {
        return false;
    }
    if registered.info.remote {
        strip_local_references(item);
    }
    true
}

fn rank_batch(
    inner: &Inner,
    config: &EngineConfig,
    query: &Query,
    registered: &Registered,
    items: Vec<Item>,
) -> Vec<Ranked> {
    let mut matcher = QueryMatcher::new(&query.text);
    let history = if config.frecency {
        inner.history.as_deref()
    } else {
        None
    };
    let mut out: Vec<Ranked> = Vec::with_capacity(items.len().min(registered.max_results));
    let mut seen = std::collections::HashSet::new();
    for mut item in items {
        if item.actions.is_empty() || !seen.insert(item.id.clone()) {
            continue;
        }
        let Some(m) = matcher.match_quality(&item) else {
            continue;
        };
        if !sanitize(registered, &mut item) {
            continue;
        }
        item.id = format!("{}:{}", registered.info.id, item.id);
        let f = history.map_or(0.0, |h| h.frecency(&item.id, &query.text));
        let score = combine(m, f, registered.weight);
        let confirm_default = item
            .actions
            .first()
            .is_some_and(|a| needs_confirmation(a.risk, config.confirm));
        out.push(Ranked {
            item,
            provider: registered.info.id.clone(),
            provider_name: registered.info.name.clone(),
            score,
            confirm_default,
        });
    }
    sort_ranked(&mut out);
    out.truncate(registered.max_results);
    out
}

fn sort_ranked(items: &mut [Ranked]) {
    items.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.provider.cmp(&b.provider))
            .then_with(|| {
                a.item
                    .title
                    .to_lowercase()
                    .cmp(&b.item.title.to_lowercase())
            })
            .then_with(|| a.item.id.cmp(&b.item.id))
    });
}

fn cache_items(inner: &Inner, generation: u64, items: &[Ranked]) {
    let mut cache = inner.cache.lock();
    cache.retain(|_, c| c.generation + KEEP_GENERATIONS > generation);
    for r in items {
        cache.insert(
            r.item.id.clone(),
            Cached {
                generation,
                item: r.item.clone(),
                provider: r.provider.clone(),
            },
        );
    }
}

/// Recently used results whose provider still exists and is enabled.
fn recent_items(inner: &Inner, generation: u64, providers: &[Arc<Registered>]) -> Vec<Ranked> {
    let Some(h) = &inner.history else {
        return Vec::new();
    };
    let recent = match h.recent(RECENT_RESULTS * 2) {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "cannot read recent results");
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for item in recent {
        let Some((provider_id, _)) = item.id.split_once(':') else {
            continue;
        };
        let Some(r) = providers
            .iter()
            .find(|r| r.info.id == provider_id && r.enabled)
        else {
            continue;
        };
        // As the provider would offer it now: under the id it was kept as (a provider cannot move
        // it elsewhere), through the same checks as a search result, and like the copy itself
        // only with safe actions and only if Enter is safe (the recent list runs nothing else).
        // A result its provider fails to refresh is left out: its copy may no longer be right.
        let id = item.id.clone();
        let native = id[provider_id.len() + 1..].to_owned();
        let provider = Arc::clone(&r.provider);
        let Ok(mut item) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            provider.refresh(&native, item)
        })) else {
            tracing::warn!(provider = %r.info.id, "refreshing a recent result failed");
            continue;
        };
        item.id = id;
        if !sanitize(r, &mut item) || item.actions.first().is_none_or(|a| a.risk != Risk::Safe) {
            continue;
        }
        item.actions.retain(|a| a.risk == Risk::Safe);
        out.push(Ranked {
            provider: r.info.id.clone(),
            provider_name: r.info.name.clone(),
            score: 0.0,
            confirm_default: false,
            item,
        });
        if out.len() == RECENT_RESULTS {
            break;
        }
    }
    cache_items(inner, generation, &out);
    out
}
