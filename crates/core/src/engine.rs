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
use crate::model::{Action, ActionKind, Item, Risk};
use crate::platform::Platform;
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
    /// Keyword of the providers asked when nothing else matched; empty disables it.
    pub fallback: String,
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
            fallback: c.search.fallback.to_lowercase(),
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
#[derive(Debug, Clone, PartialEq, thiserror::Error, Serialize)]
#[serde(tag = "error", rename_all = "kebab-case")]
pub enum ExecError {
    #[error("the result is no longer available; search again")]
    UnknownItem,
    #[error("the result has no action {0:?}")]
    UnknownAction(String),
    #[error("{prompt}")]
    ConfirmationRequired { risk: Risk, prompt: String },
    #[error("{provider} is read-only; actions that change something are disabled")]
    ReadOnly { provider: String },
    #[error("{0}")]
    Provider(ProviderError),
    #[error("{0}")]
    Platform(String),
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
    providers: RwLock<Vec<Arc<Registered>>>,
    history: Option<Arc<History>>,
    config: RwLock<EngineConfig>,
    platform: Arc<dyn Platform>,
    generation: AtomicU64,
    current: Mutex<Option<CancellationToken>>,
    cache: Mutex<HashMap<String, Cached>>,
}

impl Engine {
    pub fn new(
        platform: Arc<dyn Platform>,
        history: Option<Arc<History>>,
        config: EngineConfig,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                providers: RwLock::new(Vec::new()),
                history,
                config: RwLock::new(config),
                platform,
                generation: AtomicU64::new(0),
                current: Mutex::new(None),
                cache: Mutex::new(HashMap::new()),
            }),
        }
    }

    pub fn set_config(&self, config: EngineConfig) {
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
        *self.inner.providers.write() = out;
        self.inner.cache.lock().clear();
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
    /// then simply ends. Must be called within a Tokio runtime.
    pub fn search(&self, raw: &str) -> mpsc::UnboundedReceiver<SearchUpdate> {
        let generation = self.inner.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let token = CancellationToken::new();
        if let Some(old) = self.inner.current.lock().replace(token.clone()) {
            old.cancel();
        }
        let (tx, rx) = mpsc::unbounded_channel();
        let inner = self.inner.clone();
        let raw = raw.to_owned();
        tokio::spawn(async move {
            run_search(inner, raw, generation, token, tx).await;
        });
        rx
    }

    /// Runs an action of a result from the current (or a recent) result list.
    ///
    /// `confirmed` must be `true` for actions that need confirmation under the policy; without it
    /// the call returns [`ExecError::ConfirmationRequired`] and nothing happens. `query` is the
    /// text the user typed, for frecency.
    pub async fn execute(
        &self,
        item_id: &str,
        action_id: &str,
        confirmed: bool,
        query: &str,
    ) -> Result<ExecResult, ExecError> {
        let (item, provider_id) = self.lookup(item_id).ok_or(ExecError::UnknownItem)?;
        let action = item
            .find_action(action_id)
            .cloned()
            .ok_or_else(|| ExecError::UnknownAction(action_id.to_owned()))?;
        let registered = self
            .inner
            .providers
            .read()
            .iter()
            .find(|r| r.info.id == provider_id)
            .cloned();
        let provider_name = registered
            .as_ref()
            .map_or_else(|| provider_id.clone(), |r| r.info.name.clone());

        if action.risk != Risk::Safe
            && registered
                .as_ref()
                .is_some_and(|r| r.info.mode == AccessMode::ReadOnly)
        {
            self.audit(
                &provider_id,
                &item,
                &action,
                AuditOutcome::Refused,
                Some("read-only".to_owned()),
            );
            return Err(ExecError::ReadOnly {
                provider: provider_name,
            });
        }
        let policy = self.inner.config.read().confirm;
        if needs_confirmation(action.risk, policy) && !confirmed {
            return Err(ExecError::ConfirmationRequired {
                risk: action.risk,
                prompt: format!("{} \u{201c}{}\u{201d}?", action.title, item.title),
            });
        }

        let result = self
            .run(&item, &action, &provider_id, registered.as_deref())
            .await;
        let audited = action.risk != Risk::Safe || matches!(action.kind, ActionKind::Invoke { .. });
        if audited {
            let (outcome, message) = match &result {
                Ok(o) => (AuditOutcome::Ok, o.message.clone()),
                Err(e) => (AuditOutcome::Failed, Some(e.to_string())),
            };
            self.audit(&provider_id, &item, &action, outcome, message);
        }
        if result.is_ok()
            && let Some(h) = &self.inner.history
            && let Err(e) = h.record(&item, query)
        {
            tracing::warn!(error = %e, "cannot record history");
        }
        result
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
        registered: Option<&Registered>,
    ) -> Result<ExecResult, ExecError> {
        let platform = &self.inner.platform;
        match &action.kind {
            ActionKind::Open { target } => platform
                .open(target)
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
                let registered = registered.ok_or(ExecError::UnknownItem)?;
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

    fn audit(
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
        let entry = AuditEntry {
            at: now_unix(),
            provider: provider.to_owned(),
            item_id: item.id.clone(),
            item_title: item.title.clone(),
            action_id: action.id.clone(),
            action_title: action.title.clone(),
            risk: action.risk,
            outcome,
            message,
        };
        if let Err(e) = h.audit(&entry) {
            tracing::warn!(error = %e, "cannot write the audit log");
        }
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

    // An empty launcher shows recently used results.
    if raw.trim().is_empty() {
        let items = recent_items(&inner, generation, &providers);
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
            let call = tokio::time::timeout(timeout, registered.provider.search(&query));
            let outcome = tokio::select! {
                () = token.cancelled() => return,
                r = call => r,
            };
            let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let outcome = match outcome {
                Ok(result) => Outcome {
                    result,
                    timed_out: false,
                    ms,
                },
                Err(_) => Outcome {
                    result: Ok(Vec::new()),
                    timed_out: true,
                    ms,
                },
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

    fn finish(&self, tx: &mpsc::UnboundedSender<SearchUpdate>) {
        self.send(tx, true);
    }
}

/// Ranks one provider's results: filter, score, apply the access mode, prefix ids.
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
        if registered.info.mode == AccessMode::ReadOnly {
            item.actions.retain(|a| a.risk == Risk::Safe);
            if item.actions.is_empty() {
                continue;
            }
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
