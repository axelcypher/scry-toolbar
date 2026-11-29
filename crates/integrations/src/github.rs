//! GitHub and GitHub Enterprise Server: repositories and the state of their workflows, through
//! the REST API.
//!
//! Every request carries the token (`Authorization: Bearer <token>`) and the API version
//! (`X-GitHub-Api-Version: 2022-11-28`). Without `owners` the repositories are those the token
//! may access (`/user/repos`); with them, the repositories of each organisation
//! (`/orgs/<owner>/repos`), else of the user (`/user/repos?affiliation=owner` for the token's
//! own account, `/users/<owner>/repos` with the public ones for others), 100 per page and at
//! most 10 pages. Results open the repository, its Actions, issues and pull requests, and copy
//! the clone addresses and the name. Nothing on GitHub is changed.
//!
//! Status: the runs on the default branch of the ten most recently pushed repositories (not
//! archived, no fork), the newest 20 each, asked one after the other. A repository whose newest
//! decisive run of a workflow failed is degraded (see [`forge::Verdict`]); one without runs is
//! left alone for an hour.
//!
//! Rate limits: every answer is asked for again with its `ETag` (`If-None-Match`); an unchanged
//! answer (304) does not count against the limit. The answers kept for that are bounded (at most
//! 128, 4 MiB in all; the oldest go first). When the limit is used up
//! (`x-ratelimit-remaining: 0`, a 403/429 that says so with its headers, or a 403 whose message
//! names a rate limit, as GitHub's secondary limit may come without headers), Scry sends
//! nothing until it is renewed (`x-ratelimit-reset`, `Retry-After`, else a minute): the search
//! shows the last answer, the status the last checks and one degraded check "rate limit".
//!
//! An owner whose repositories cannot be read once keeps them (marked stale in the search) and is
//! a check of its own; a repository whose runs cannot be read once keeps its last check (both
//! for at most ten times the cache time, see [`common::stale_limit`]).
//!
//! A token GitHub rejects (401 "Bad credentials", for example an expired fine-grained token, or
//! a 403 "Maximum number of login attempts exceeded") is not sent again on every search
//! ([`SignInGuard`]): GitHub answers a series of failed sign-ins by refusing even valid ones
//! for a while.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use parking_lot::Mutex;
use scry_config::integrations::GithubConfig;
use scry_config::{CommonFields, HttpUrl, Integration};
use scry_core::{Item, Provider, ProviderError, ProviderErrorKind, ProviderInfo, Query};
use scry_net::{ErrorKind, Http, Method, NetError, RequestBuilder, StatusCode, header};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::time::Instant;
use url::Url;

use crate::common::{self, Cache, Credential, Ctx, Kind, SignInGuard};
use crate::forge::{self, RawRepo, RawRuns, Repo, RunMemory};

pub const KIND: Kind = Kind {
    key: "github",
    label: "GitHub",
    // `gh` is the built-in GitHub web search.
    keyword: "ghub",
    icon: "git",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(300),
    inventory_ttl: Duration::from_secs(120),
    actions: false,
};

const SYSTEM: forge::System = forge::System {
    name: "GitHub",
    icon: "git",
};

/// The API of github.com.
pub const DEFAULT_API: &str = "https://api.github.com/";
/// The API version Scry is written against.
pub const API_VERSION: &str = "2022-11-28";
/// Repositories per page (GitHub's maximum).
pub const PER_PAGE: usize = 100;
/// Most pages read per list (1000 repositories).
pub const MAX_PAGES: usize = 10;
/// Most repositories whose runs one status poll asks for.
pub const MAX_RUN_REPOS: usize = 10;
/// How long Scry waits when GitHub limits the requests without saying for how long.
pub const DEFAULT_PAUSE: Duration = Duration::from_secs(60);
/// Most answers kept for conditional requests.
const MAX_ETAGS: usize = 128;
/// Most bytes of the answers kept for conditional requests, in all.
const MAX_ETAG_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawUser {
    login: Option<String>,
}

/// What an owner of the configuration is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Org,
    /// The token's own account: private repositories too.
    Me,
    /// Another user: the public repositories.
    User,
}

/// Why a request was not answered.
#[derive(Debug)]
enum Failure {
    Net(NetError),
    /// The rate limit is used up; nothing was sent. The time until it is renewed.
    Paused(Duration),
}

impl From<NetError> for Failure {
    fn from(e: NetError) -> Self {
        Self::Net(e)
    }
}

impl Failure {
    fn status(&self) -> Option<u16> {
        match self {
            Self::Net(e) => e.http_status(),
            Self::Paused(_) => Some(429),
        }
    }
}

/// "in 12 min" / "in 12 Min.".
fn minutes(wait: Duration, german: bool) -> String {
    let m = wait.as_secs().div_ceil(60).max(1);
    if german {
        format!("in {m} Min.")
    } else {
        format!("in {m} min")
    }
}

/// An answer kept with its `ETag`.
type Tagged = (String, Arc<Vec<u8>>);

/// The answers kept for conditional requests, by address: at most [`MAX_ETAGS`] and
/// [`MAX_ETAG_BYTES`] in all; the oldest are dropped first.
#[derive(Debug, Default)]
struct Etags {
    /// Address → answer and the order it was stored in.
    map: HashMap<String, (Tagged, u64)>,
    bytes: usize,
    next: u64,
}

impl Etags {
    fn get(&self, key: &str) -> Option<Tagged> {
        self.map.get(key).map(|(t, _)| t.clone())
    }

    fn insert(&mut self, key: String, tagged: Tagged) {
        let size = tagged.1.len();
        if let Some(((_, old), _)) = self.map.remove(&key) {
            self.bytes -= old.len();
        }
        // An answer of more than a quarter of the room is not kept at all.
        if size > MAX_ETAG_BYTES / 4 {
            return;
        }
        while !self.map.is_empty()
            && (self.map.len() >= MAX_ETAGS || self.bytes + size > MAX_ETAG_BYTES)
        {
            let oldest = self
                .map
                .iter()
                .min_by_key(|(_, (_, order))| *order)
                .map(|(k, _)| k.clone());
            match oldest.and_then(|k| self.map.remove(&k)) {
                Some(((_, body), _)) => self.bytes -= body.len(),
                None => break,
            }
        }
        self.next += 1;
        self.bytes += size;
        self.map.insert(key, (tagged, self.next));
    }
}

pub use crate::forge::Inventory;

/// A GitHub account or GitHub Enterprise Server: search provider and status source.
pub struct Github {
    cfg: GithubConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Inventory>,
    /// Answers by address, with their `ETag`.
    etags: Mutex<Etags>,
    /// No request before this time (the rate limit is used up).
    paused_until: Mutex<Option<Instant>>,
    owners_seen: Mutex<HashMap<String, Owner>>,
    login: Mutex<Option<String>>,
    memory: Mutex<RunMemory>,
    /// A token GitHub rejected: not sent again on every search and poll.
    guard: SignInGuard,
}

/// Whether GitHub rejected the token: 401, or the 403 of its failed-login limit. Other 403s are
/// a missing permission or a rate limit.
fn rejects_token(e: &NetError) -> bool {
    match e {
        NetError::Unauthorized { .. } => true,
        NetError::Forbidden { detail, .. } => {
            detail.to_ascii_lowercase().contains("login attempts")
        }
        _ => false,
    }
}

impl std::fmt::Debug for Github {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Github")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Github {
    pub fn new(cfg: GithubConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let url = match &cfg.url {
            Some(u) => u.clone(),
            None => DEFAULT_API
                .parse::<HttpUrl>()
                .map_err(|e| ProviderError::config(e.to_string()))?,
        };
        let (http, check) = common::clients(&KIND, &cfg.common(), &url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            etags: Mutex::new(Etags::default()),
            paused_until: Mutex::new(None),
            owners_seen: Mutex::new(HashMap::new()),
            login: Mutex::new(None),
            memory: Mutex::new(RunMemory::default()),
            guard: SignInGuard::new(Credential::Token).rejecting(rejects_token),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// The configured owners, trimmed, without empty names and repetitions.
    fn owners(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for o in &self.cfg.owners {
            let o = o.trim();
            if !o.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(o)) {
                out.push(o.to_owned());
            }
        }
        out
    }

    /// The token; `Err` with the remembered rejection while GitHub's last refusal of it is
    /// recent (see [`SignInGuard`]).
    async fn token(&self) -> Result<SecretString, ProviderError> {
        let token = self
            .ctx
            .credential(&self.cfg, "token", self.cfg.token.as_ref())
            .await?;
        // The bare token as well: an error message may echo it without the scheme.
        self.http.set_secret("github-token", token.expose());
        self.guard.check(&token, &self.ctx)?;
        Ok(token)
    }

    /// How long requests still wait for the rate limit, if they do.
    fn paused(&self) -> Option<Duration> {
        let mut until = self.paused_until.lock();
        match *until {
            Some(t) if t > Instant::now() => Some(t - Instant::now()),
            Some(_) => {
                *until = None;
                None
            }
            None => None,
        }
    }

    fn pause(&self, wait: Duration) {
        let until = Instant::now() + wait;
        let mut current = self.paused_until.lock();
        if current.is_none_or(|t| t < until) {
            *current = Some(until);
        }
        tracing::debug!(
            seconds = wait.as_secs(),
            "GitHub rate limit used up; pausing"
        );
    }

    /// Reads the rate limit of an answer: when nothing is left, requests pause until reset.
    fn note_limit(&self, headers: &header::HeaderMap) {
        let value = |name: &str| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<u64>().ok())
        };
        if value("x-ratelimit-remaining") == Some(0) {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let wait = value("x-ratelimit-reset").map_or(DEFAULT_PAUSE, |at| {
                Duration::from_secs(at.saturating_sub(now))
            });
            self.pause(wait);
        }
    }

    /// The error of a paused request, for the user.
    fn paused_error(&self, wait: Duration) -> ProviderError {
        let name = self.title();
        let message = if self.ctx.german {
            format!(
                "{name}: Ratenlimit erreicht; Anfragen wieder {}",
                minutes(wait, true)
            )
        } else {
            format!(
                "{name}: rate limit reached; requests resume {}",
                minutes(wait, false)
            )
        };
        ProviderError::new(ProviderErrorKind::Unavailable, message).with_code("rate-limited")
    }

    fn failure(&self, f: Failure) -> ProviderError {
        match f {
            Failure::Net(e) => e.into(),
            Failure::Paused(wait) => self.paused_error(wait),
        }
    }

    /// Adds token, media type and API version.
    fn auth(
        &self,
        http: &Http,
        builder: RequestBuilder,
        token: &SecretString,
    ) -> Result<RequestBuilder, NetError> {
        let value = SecretString::new(format!("Bearer {}", token.expose()));
        http.secret_header(
            builder
                .header(header::ACCEPT, "application/vnd.github+json")
                .header("X-GitHub-Api-Version", API_VERSION),
            "Authorization",
            value.expose(),
        )
    }

    /// `<api>/<segments…>?<query>`, each segment percent-encoded.
    fn api_url(
        &self,
        http: &Http,
        segments: &[&str],
        query: &[(&str, String)],
    ) -> Result<Url, NetError> {
        let mut url = http.base().as_url().clone();
        url.set_query(None);
        url.set_fragment(None);
        url.path_segments_mut()
            .map_err(|()| NetError::Config("the GitHub address cannot take a path".to_owned()))?
            .pop_if_empty()
            .extend(segments);
        if !query.is_empty() {
            let mut q = url.query_pairs_mut();
            for (k, v) in query {
                q.append_pair(k, v);
            }
        }
        Ok(url)
    }

    /// A conditional `GET`: an unchanged answer (304) is the one kept from before.
    async fn get<T: DeserializeOwned>(
        &self,
        http: &Http,
        token: &SecretString,
        url: Url,
    ) -> Result<T, Failure> {
        if let Some(wait) = self.paused() {
            return Err(Failure::Paused(wait));
        }
        let key = url.to_string();
        let known = self.etags.lock().get(&key);
        let mut req = http.request_url(Method::GET, url);
        if let Some((tag, _)) = &known {
            req = req.header(header::IF_NONE_MATCH, tag.as_str());
        }
        let req = self.auth(http, req, token)?;
        let response = match self.guard.note(token, http.send(req).await) {
            Ok(r) => r,
            Err(e) => {
                if let NetError::RateLimited { retry_after, .. } = &e {
                    let wait = retry_after.unwrap_or(DEFAULT_PAUSE);
                    self.pause(wait);
                    return Err(Failure::Paused(wait));
                }
                // GitHub's secondary rate limit may come as a plain 403 without headers; its
                // message says so ("You have exceeded a secondary rate limit").
                if let NetError::Forbidden { detail, .. } = &e
                    && detail.to_ascii_lowercase().contains("rate limit")
                {
                    self.pause(DEFAULT_PAUSE);
                    return Err(Failure::Paused(DEFAULT_PAUSE));
                }
                return Err(e.into());
            }
        };
        self.note_limit(response.headers());
        if response.status() == StatusCode::NOT_MODIFIED
            && let Some((_, body)) = known
        {
            return Ok(http.decode(body.as_slice(), response.url())?);
        }
        let tag = response
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let (bytes, at) = http.read_body(response).await?;
        let value = http.decode(&bytes, &at)?;
        if let Some(tag) = tag {
            self.etags.lock().insert(key, (tag, Arc::new(bytes)));
        }
        Ok(value)
    }

    /// Every page of a repository list (a short page is the last one).
    async fn pages(
        &self,
        http: &Http,
        token: &SecretString,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<Vec<RawRepo>, Failure> {
        let mut out = Vec::new();
        for page in 1..=MAX_PAGES {
            let mut q: Vec<(&str, String)> =
                query.iter().map(|(k, v)| (*k, (*v).to_owned())).collect();
            q.push(("per_page", PER_PAGE.to_string()));
            q.push(("page", page.to_string()));
            let url = self.api_url(http, segments, &q)?;
            let list: Vec<RawRepo> = self.get(http, token, url).await?;
            let n = list.len();
            out.extend(list);
            if n < PER_PAGE {
                break;
            }
        }
        Ok(out)
    }

    /// The login of the token's account (asked once).
    async fn own_login(&self, http: &Http, token: &SecretString) -> Result<String, Failure> {
        if let Some(l) = self.login.lock().clone() {
            return Ok(l);
        }
        let url = self.api_url(http, &["user"], &[])?;
        let user: RawUser = self.get(http, token, url).await?;
        let login = user.login.unwrap_or_default();
        *self.login.lock() = Some(login.clone());
        Ok(login)
    }

    /// The repositories of an organisation, else of a user.
    async fn owner_repos(
        &self,
        http: &Http,
        token: &SecretString,
        owner: &str,
    ) -> Result<Vec<RawRepo>, Failure> {
        let seen = self.owners_seen.lock().get(owner).copied();
        if matches!(seen, None | Some(Owner::Org)) {
            match self
                .pages(
                    http,
                    token,
                    &["orgs", owner, "repos"],
                    &[("type", "all"), ("sort", "pushed")],
                )
                .await
            {
                Ok(list) => {
                    self.owners_seen.lock().insert(owner.to_owned(), Owner::Org);
                    return Ok(list);
                }
                Err(f) if f.status() == Some(404) && seen.is_none() => {}
                Err(f) => return Err(f),
            }
        }
        let me = match seen {
            Some(Owner::Me) => true,
            Some(Owner::User) => false,
            _ => self
                .own_login(http, token)
                .await?
                .eq_ignore_ascii_case(owner),
        };
        let list = if me {
            self.pages(
                http,
                token,
                &["user", "repos"],
                &[("affiliation", "owner"), ("sort", "pushed")],
            )
            .await?
        } else {
            self.pages(
                http,
                token,
                &["users", owner, "repos"],
                &[("type", "owner"), ("sort", "pushed")],
            )
            .await?
        };
        let kind = if me { Owner::Me } else { Owner::User };
        self.owners_seen.lock().insert(owner.to_owned(), kind);
        Ok(list)
    }

    /// The repositories (cached).
    pub async fn inventory(&self) -> Result<Arc<Inventory>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    async fn fetch(&self, http: &Http) -> Result<Inventory, ProviderError> {
        let token = self.token().await?;
        let owners = self.owners();
        let mut inv = Inventory::default();
        let mut raw = Vec::new();
        if owners.is_empty() {
            raw = self
                .pages(http, &token, &["user", "repos"], &[("sort", "pushed")])
                .await
                .map_err(|f| self.failure(f))?;
        } else {
            // One after the other: GitHub asks clients not to send requests at once.
            let mut first_error = None;
            for owner in &owners {
                match self.owner_repos(http, &token, owner).await {
                    Ok(list) => {
                        inv.answered(owner);
                        raw.extend(list);
                    }
                    Err(Failure::Paused(wait)) => return Err(self.paused_error(wait)),
                    // A rejected token is no gap of one owner; the others are not asked.
                    Err(Failure::Net(e)) if self.guard.rejects(&e) => {
                        return Err(common::rejection(&e));
                    }
                    Err(Failure::Net(e)) => {
                        tracing::debug!(owner = %owner, error = %e, "GitHub owner not readable; the last answer is kept");
                        inv.failed.push((owner.clone(), e.to_string()));
                        first_error.get_or_insert(e);
                    }
                }
            }
            if inv.failed.len() == owners.len()
                && let Some(e) = first_error
            {
                return Err(e.into());
            }
        }
        for r in raw.into_iter().filter_map(Repo::from_raw) {
            if !inv.repos.iter().any(|x| x.full_name == r.full_name) {
                inv.repos.push(r);
            }
        }
        if let Some(previous) = self.cache.last() {
            inv.carry_over(&previous, self.cache.max_age());
        }
        Ok(inv)
    }

    /// The newest runs of a repository on its default branch; `None` when it has no Actions.
    async fn runs(
        &self,
        http: &Http,
        token: &SecretString,
        repo: &Repo,
    ) -> Result<Option<Vec<forge::RawRun>>, Failure> {
        let Some((owner, name)) = repo.owner_and_name() else {
            return Ok(None);
        };
        let mut query = vec![
            ("per_page", forge::RUNS_PER_REPO.to_string()),
            ("exclude_pull_requests", "true".to_owned()),
        ];
        if let Some(b) = &repo.default_branch {
            query.push(("branch", b.clone()));
        }
        let url = self.api_url(http, &["repos", owner, name, "actions", "runs"], &query)?;
        match self.get::<RawRuns>(http, token, url).await {
            Ok(r) => Ok(Some(r.workflow_runs)),
            Err(f) if f.status() == Some(404) => Ok(None),
            Err(f) => Err(f),
        }
    }

    fn title(&self) -> String {
        common::display_name(&KIND, &self.cfg.name)
    }

    /// The checks while requests pause: the last ones and the rate limit.
    fn paused_checks(&self, wait: Duration) -> Vec<Check> {
        let ctx = &self.ctx;
        let mut out = self.memory.lock().last_checks();
        let detail = if ctx.german {
            format!(
                "Ratenlimit erreicht; Anfragen wieder {}",
                minutes(wait, true)
            )
        } else {
            format!(
                "rate limit reached; requests resume {}",
                minutes(wait, false)
            )
        };
        out.push(
            Check::new(
                "rate-limit",
                ctx.tr("Ratenlimit", "Rate limit"),
                Health::Degraded,
            )
            .detail(detail),
        );
        out
    }
}

/// The search provider of a GitHub account.
#[derive(Debug, Clone)]
pub struct GithubProvider(pub Arc<Github>);

#[async_trait]
impl Provider for GithubProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let g = &self.0;
        let inv = g.inventory().await?;
        let items = {
            let memory = g.memory.lock();
            inv.repos
                .iter()
                .map(|r| {
                    // Repositories of an owner taken over from an earlier answer are stale.
                    common::mark_stale_one(
                        forge::item(r, &g.ctx, SYSTEM, memory.verdict(&r.full_name)),
                        inv.carried(r),
                        &g.ctx,
                    )
                })
                .collect()
        };
        Ok(common::mark_stale(items, g.cache.stale(), &g.ctx))
    }
}

#[async_trait]
impl StatusSource for Github {
    fn id(&self) -> String {
        common::provider_id(&KIND, &self.cfg.name)
    }

    fn name(&self) -> String {
        self.title()
    }

    fn interval(&self) -> Duration {
        common::poll_interval(&KIND, &self.common())
    }

    async fn poll(&self) -> Result<Vec<Check>, ProviderError> {
        if let Some(wait) = self.paused() {
            return Ok(self.paused_checks(wait));
        }
        // The status asks now (once, without retries; unchanged answers cost nothing).
        let inv = match self.cache.get_fresh(|| self.fetch(&self.check)).await {
            Ok(inv) => inv,
            Err(e) => {
                return match self.paused() {
                    Some(wait) => Ok(self.paused_checks(wait)),
                    None => Err(e),
                };
            }
        };
        let ctx = &self.ctx;
        let mut out: Vec<Check> = inv
            .failed
            .iter()
            .map(|(owner, e)| {
                Check::new(format!("owner/{owner}"), owner.clone(), Health::Unknown)
                    .detail(format!("{}: {e}", ctx.tr("nicht lesbar", "not readable")))
            })
            .collect();
        let token = self.token().await?;
        let now = Instant::now();
        let candidates = self
            .memory
            .lock()
            .candidates(&inv.repos, MAX_RUN_REPOS, now);
        let mut denied = None;
        for repo in candidates {
            match self.runs(&self.check, &token, repo).await {
                Ok(runs) => out.extend(self.memory.lock().record(repo, runs.as_deref(), now, ctx)),
                Err(Failure::Paused(wait)) => {
                    // The rest keep their last checks.
                    let mut checks = self.paused_checks(wait);
                    checks.retain(|c| !out.iter().any(|o| o.id == c.id));
                    out.extend(checks);
                    return Ok(out);
                }
                // A rejected token: the other repositories are not asked with it.
                Err(Failure::Net(e)) if self.guard.rejects(&e) => {
                    return Err(common::rejection(&e));
                }
                Err(Failure::Net(e))
                    if matches!(e.kind(), ErrorKind::Unauthorized | ErrorKind::Forbidden) =>
                {
                    denied.get_or_insert(e.to_string());
                }
                Err(Failure::Net(e)) => {
                    out.push(self.memory.lock().unreadable(
                        repo,
                        &e.to_string(),
                        ctx,
                        self.cache.max_age(),
                    ));
                }
            }
        }
        if let Some(e) = denied {
            out.push(
                Check::new("actions", "Actions", Health::Unknown).detail(format!(
                    "{}: {e}",
                    ctx.tr(
                        "das Token darf die Workflow-Läufe nicht lesen (Actions: read)",
                        "the token may not read workflow runs (Actions: read)"
                    )
                )),
            );
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_core::{ActionKind, Risk};
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{header, header_exists, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const TOKEN: &str = "ghp_test0123456789abcdef";

    /// A repository of the API; `extra` replaces fields (`"fork":true`).
    fn repo_json(owner: &str, name: &str, pushed: &str, extra: &str) -> String {
        let mut v = serde_json::json!({
            "id": 1, "name": name, "full_name": format!("{owner}/{name}"),
            "owner": {"login": owner}, "description": null, "private": false, "fork": false,
            "archived": false, "html_url": format!("https://github.example.internal/{owner}/{name}"),
            "clone_url": format!("https://github.example.internal/{owner}/{name}.git"),
            "ssh_url": format!("git@github.example.internal:{owner}/{name}.git"),
            "default_branch": "main", "stargazers_count": 4, "language": "Rust",
            "pushed_at": pushed, "updated_at": "2020-01-01T00:00:00Z", "has_issues": true,
            "topics": ["homelab"]
        });
        if !extra.is_empty() {
            let more: serde_json::Value = serde_json::from_str(&format!("{{{extra}}}")).unwrap();
            for (k, x) in more.as_object().unwrap() {
                v[k] = x.clone();
            }
        }
        v.to_string()
    }

    async fn instance(german: bool, extra: &str) -> (MockServer, GithubProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/github", &SecretString::new(TOKEN), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        // Generous timeouts: the request counting tests must not fail under load.
        let timeout = if extra.contains("timeout") {
            ""
        } else {
            "timeout = \"30s\"\n"
        };
        let toml = format!(
            "[[integrations.github]]\nname = \"main\"\nurl = \"{}/api/v3\"\ntoken = \"credman:scry/github\"\n{timeout}{extra}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .github
            .remove(0);
        (server, GithubProvider(Github::new(cfg, ctx).unwrap()))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("ghub {text}"),
            text: text.into(),
            keyword: Some("ghub".into()),
            generation: 1,
        }
    }

    fn json(body: String) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_raw(body, "application/json")
    }

    fn limit(remaining: u64) -> Vec<(&'static str, String)> {
        let reset = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 600;
        vec![
            ("x-ratelimit-remaining", remaining.to_string()),
            ("x-ratelimit-reset", reset.to_string()),
        ]
    }

    fn with_headers(
        mut t: ResponseTemplate,
        headers: Vec<(&'static str, String)>,
    ) -> ResponseTemplate {
        for (k, v) in headers {
            t = t.insert_header(k, v.as_str());
        }
        t
    }

    async fn mock_user_repos(server: &MockServer, repos: &[String]) {
        Mock::given(method("GET"))
            .and(path("/api/v3/user/repos"))
            .and(header("Authorization", format!("Bearer {TOKEN}").as_str()))
            .and(header("X-GitHub-Api-Version", API_VERSION))
            .and(header("Accept", "application/vnd.github+json"))
            .and(query_param("per_page", "100"))
            .and(query_param("page", "1"))
            .respond_with(
                with_headers(json(format!("[{}]", repos.join(","))), limit(4999))
                    .insert_header("etag", "\"repos-v1\""),
            )
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn lists_the_repositories_of_the_token() {
        let (server, p) = instance(false, "").await;
        mock_user_repos(
            &server,
            &[
                repo_json("tobias", "scry", "2026-10-02T00:00:00Z", ""),
                repo_json(
                    "tobias",
                    "fork",
                    "2026-10-01T00:00:00Z",
                    r#""fork":true,"private":true"#,
                ),
            ],
        )
        .await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 2);
        let scry = &items[0];
        assert_eq!(scry.id, "repo/tobias/scry");
        assert_eq!(scry.subtitle.as_deref(), Some("Rust · ★ 4"));
        assert_eq!(scry.actions[0].title, "Open in GitHub");
        assert!(matches!(
            &scry.actions[0].kind,
            ActionKind::Open { target } if target == "https://github.example.internal/tobias/scry"
        ));
        assert!(
            scry.actions.iter().all(|a| a.risk == Risk::Safe),
            "read-only"
        );
        assert!(scry.keywords.contains(&"homelab".to_owned()), "topics");
        let badges: Vec<_> = items[1].badges.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(badges, ["private", "Fork"]);
        assert_eq!(p.info().keyword.as_deref(), Some("ghub"));
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[test]
    fn github_com_is_the_default_api() {
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let cfg = scry_config::load_str(
            "[[integrations.github]]\nname = \"gh\"\ntoken = \"env:GITHUB_TOKEN\"\n",
        )
        .config
        .integrations
        .github
        .remove(0);
        let g = Github::new(cfg, ctx).unwrap();
        assert_eq!(g.http.base().to_string(), DEFAULT_API);
        let url = g.api_url(&g.http, &["orgs", "a b", "repos"], &[]).unwrap();
        assert_eq!(url.as_str(), "https://api.github.com/orgs/a%20b/repos");
    }

    #[tokio::test]
    async fn owners_are_organisations_or_users() {
        let (server, p) = instance(
            false,
            "owners = [\"example-org\", \"tobias\", \"someone\"]\n",
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/orgs/example-org/repos"))
            .and(query_param("type", "all"))
            .respond_with(json(format!(
                "[{}]",
                repo_json("example-org", "infra", "2026-10-02T00:00:00Z", "")
            )))
            .expect(2)
            .mount(&server)
            .await;
        for user in ["tobias", "someone"] {
            Mock::given(method("GET"))
                .and(path(format!("/api/v3/orgs/{user}/repos")))
                .respond_with(
                    ResponseTemplate::new(404).set_body_string(r#"{"message":"Not Found"}"#),
                )
                .expect(1)
                .mount(&server)
                .await;
        }
        Mock::given(method("GET"))
            .and(path("/api/v3/user"))
            .respond_with(json(r#"{"login":"Tobias"}"#.to_owned()))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/user/repos"))
            .and(query_param("affiliation", "owner"))
            .respond_with(json(format!(
                "[{}]",
                repo_json(
                    "tobias",
                    "private-notes",
                    "2026-10-01T00:00:00Z",
                    r#""private":true"#
                )
            )))
            .expect(2)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/users/someone/repos"))
            .and(query_param("type", "owner"))
            .respond_with(json(format!(
                "[{}]",
                repo_json("someone", "public", "2026-09-01T00:00:00Z", "")
            )))
            .expect(2)
            .mount(&server)
            .await;
        let ids: Vec<String> = p
            .search(&q(""))
            .await
            .unwrap()
            .into_iter()
            .map(|i| i.id)
            .collect();
        assert_eq!(
            ids,
            [
                "repo/example-org/infra",
                "repo/tobias/private-notes",
                "repo/someone/public"
            ]
        );
        // The kind of each owner is remembered: no second look-up.
        p.0.cache.invalidate();
        assert_eq!(p.search(&q("")).await.unwrap().len(), 3);
    }

    #[tokio::test]
    async fn unchanged_answers_are_asked_conditionally() {
        let (server, p) = instance(false, "").await;
        Mock::given(method("GET"))
            .and(path("/api/v3/user/repos"))
            .and(header("If-None-Match", "\"repos-v1\""))
            .respond_with(with_headers(ResponseTemplate::new(304), limit(4998)))
            .expect(1)
            .mount(&server)
            .await;
        mock_user_repos(
            &server,
            &[repo_json("tobias", "scry", "2026-10-02T00:00:00Z", "")],
        )
        .await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 1);
        p.0.cache.invalidate();
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 1, "the kept answer");
        let reqs = server.received_requests().await.unwrap();
        assert_eq!(reqs.len(), 2);
        assert!(reqs[0].headers.get("if-none-match").is_none());
    }

    #[tokio::test]
    async fn failed_default_branch_runs_degrade_their_repository() {
        let (server, p) = instance(true, "").await;
        mock_user_repos(
            &server,
            &[
                repo_json("tobias", "scry", "2026-10-03T00:00:00Z", ""),
                repo_json(
                    "tobias",
                    "site",
                    "2026-10-02T00:00:00Z",
                    r#""default_branch":"pages""#,
                ),
                repo_json(
                    "tobias",
                    "old",
                    "2026-10-01T00:00:00Z",
                    r#""archived":true"#,
                ),
                repo_json("tobias", "notes", "2026-09-01T00:00:00Z", ""),
            ],
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/repos/tobias/scry/actions/runs"))
            .and(query_param("branch", "main"))
            .and(query_param("per_page", "20"))
            .and(query_param("exclude_pull_requests", "true"))
            .respond_with(json(
                r#"{"total_count":2,"workflow_runs":[
                    {"id":2,"name":"CI","workflow_id":5,"head_branch":"main","status":"completed","conclusion":"timed_out","run_number":9,"html_url":"https://github.example.internal/tobias/scry/actions/runs/2"},
                    {"id":1,"name":"CI","workflow_id":5,"head_branch":"main","status":"completed","conclusion":"success","run_number":8}
                ]}"#
                    .to_owned(),
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/repos/tobias/site/actions/runs"))
            .and(query_param("branch", "pages"))
            .respond_with(json(
                r#"{"total_count":1,"workflow_runs":[{"id":3,"name":"Pages","workflow_id":6,"head_branch":"pages","status":"completed","conclusion":"success","run_number":1}]}"#
                    .to_owned(),
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/repos/tobias/notes/actions/runs"))
            .respond_with(json(r#"{"total_count":0,"workflow_runs":[]}"#.to_owned()))
            .expect(1)
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["repo/tobias/scry", "repo/tobias/site"]);
        assert_eq!(checks[0].health, Health::Degraded);
        assert_eq!(checks[0].detail.as_deref(), Some("CI fehlgeschlagen (#9)"));
        assert_eq!(
            checks[0].url.as_deref(),
            Some("https://github.example.internal/tobias/scry/actions/runs/2")
        );
        assert_eq!(checks[1].detail.as_deref(), Some("1 Workflow ok"));
        let items = p.search(&q("")).await.unwrap();
        assert!(
            items[0]
                .badges
                .iter()
                .any(|b| b.text == "Workflow fehlgeschlagen")
        );
        // Without runs: left alone on the next poll.
        let _ = p.0.poll().await.unwrap();
    }

    #[tokio::test]
    async fn a_used_up_rate_limit_stops_all_requests_until_reset() {
        let (server, p) = instance(false, "").await;
        mock_user_repos(
            &server,
            &[
                repo_json("tobias", "a", "2026-10-03T00:00:00Z", ""),
                repo_json("tobias", "b", "2026-10-02T00:00:00Z", ""),
            ],
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/repos/tobias/a/actions/runs"))
            .respond_with(json(
                r#"{"workflow_runs":[{"id":1,"name":"CI","workflow_id":5,"head_branch":"main","status":"completed","conclusion":"success","run_number":1}]}"#
                    .to_owned(),
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/repos/tobias/b/actions/runs"))
            .respond_with(with_headers(
                ResponseTemplate::new(403).set_body_string(format!(
                    r#"{{"message":"API rate limit exceeded for {TOKEN}"}}"#
                )),
                limit(0),
            ))
            .expect(1)
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["repo/tobias/a", "rate-limit"]);
        assert_eq!(checks[1].health, Health::Degraded);
        assert_eq!(
            checks[1].detail.as_deref(),
            Some("rate limit reached; requests resume in 10 min")
        );
        let asked = server.received_requests().await.unwrap().len();
        // Nothing is sent now: the status keeps its last checks, the search its last list.
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["repo/tobias/a", "rate-limit"]);
        p.0.cache.invalidate();
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.code.as_deref(), Some("rate-limited"));
        assert!(!e.message.contains(TOKEN));
        assert_eq!(server.received_requests().await.unwrap().len(), asked);
        // After the reset it asks again.
        *p.0.paused_until.lock() = Some(Instant::now());
        server.reset().await;
        mock_user_repos(
            &server,
            &[repo_json("tobias", "a", "2026-10-03T00:00:00Z", "")],
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/repos/tobias/a/actions/runs"))
            .respond_with(json(r#"{"workflow_runs":[]}"#.to_owned()))
            .mount(&server)
            .await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 1);
        assert!(
            p.0.poll()
                .await
                .unwrap()
                .iter()
                .all(|c| c.id != "rate-limit")
        );
    }

    #[tokio::test]
    async fn the_last_request_of_the_quota_pauses_as_well() {
        let (server, p) = instance(false, "").await;
        Mock::given(method("GET"))
            .and(path("/api/v3/user/repos"))
            .respond_with(with_headers(
                json(format!(
                    "[{}]",
                    repo_json("tobias", "a", "2026-10-03T00:00:00Z", "")
                )),
                limit(0),
            ))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 1);
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].id, "rate-limit");
        // A secondary limit (429 with Retry-After) pauses for the time it names.
        let (server, p) = instance(false, "").await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "120"))
            .expect(1)
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unavailable);
        let wait = p.0.paused().unwrap();
        assert!(
            wait > Duration::from_secs(100) && wait <= Duration::from_secs(120),
            "{wait:?}"
        );
        let checks = p.0.poll().await.unwrap();
        assert_eq!(
            checks[0].detail.as_deref(),
            Some("rate limit reached; requests resume in 2 min")
        );
    }

    #[tokio::test]
    async fn rejected_tokens_and_errors_never_show_the_secret() {
        // A new instance each: a rejected token is not sent again at once.
        for status in [401, 403, 500, 502] {
            let (server, p) = instance(false, "").await;
            Mock::given(method("GET"))
                .and(header_exists("authorization"))
                .respond_with(
                    ResponseTemplate::new(status)
                        .set_body_string(format!(r#"{{"message":"Bad credentials {TOKEN}"}}"#)),
                )
                .mount(&server)
                .await;
            p.0.cache.invalidate();
            let e = p.search(&q("")).await.unwrap_err();
            assert!(!e.message.contains(TOKEN), "{status}: {}", e.message);
            let e = p.0.poll().await.unwrap_err();
            assert!(!e.message.contains(TOKEN), "{status}: {}", e.message);
            let expected = match status {
                401 | 403 => ProviderErrorKind::Unauthorized,
                _ => ProviderErrorKind::Unavailable,
            };
            assert_eq!(e.kind, expected, "{status}");
            assert!(p.0.paused().is_none(), "{status} is no rate limit");
        }
    }

    #[tokio::test]
    async fn a_token_without_actions_rights_is_one_check() {
        let (server, p) = instance(false, "").await;
        mock_user_repos(
            &server,
            &[
                repo_json("tobias", "a", "2026-10-03T00:00:00Z", ""),
                repo_json("tobias", "b", "2026-10-02T00:00:00Z", ""),
            ],
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/repos/tobias/a/actions/runs"))
            .respond_with(ResponseTemplate::new(403).set_body_string(
                r#"{"message":"Resource not accessible by personal access token"}"#,
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/repos/tobias/b/actions/runs"))
            .respond_with(ResponseTemplate::new(502))
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["repo/tobias/b", "actions"]);
        assert_eq!(checks[0].health, Health::Unknown);
        assert!(
            checks[1]
                .detail
                .as_deref()
                .unwrap()
                .contains("Actions: read")
        );
    }

    #[tokio::test]
    async fn a_slow_api_is_unavailable_and_search_keeps_the_last_list() {
        let (server, p) = instance(false, "").await;
        mock_user_repos(
            &server,
            &[repo_json("tobias", "a", "2026-10-03T00:00:00Z", "")],
        )
        .await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 1);
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        let items = p.search(&q("")).await.unwrap();
        assert!(items[0].badges.iter().any(|b| b.text == "stale"));
        assert!(p.0.poll().await.is_err());

        let (server, p) = instance(false, "timeout = \"1s\"\n").await;
        Mock::given(method("GET"))
            .respond_with(json("[]".to_owned()).set_delay(Duration::from_secs(5)))
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unavailable, "{e}");
    }

    #[test]
    fn kept_answers_are_bounded_by_count_and_size() {
        let mut etags = Etags::default();
        let body = |n: usize| Arc::new(vec![b'x'; n]);
        for i in 0..(MAX_ETAGS + 10) {
            etags.insert(format!("u{i}"), (format!("\"t{i}\""), body(10)));
        }
        assert_eq!(etags.map.len(), MAX_ETAGS);
        assert!(etags.get("u0").is_none(), "the oldest went first");
        assert!(etags.get(&format!("u{}", MAX_ETAGS + 9)).is_some());
        // Large answers: the total stays within the limit.
        let big = MAX_ETAG_BYTES / 4;
        for i in 0..8 {
            etags.insert(format!("big{i}"), ("\"b\"".into(), body(big)));
        }
        assert!(etags.bytes <= MAX_ETAG_BYTES, "{}", etags.bytes);
        assert_eq!(
            etags.bytes,
            etags.map.values().map(|((_, b), _)| b.len()).sum::<usize>()
        );
        // Too large to keep at all; replacing an answer counts it once.
        etags.insert("huge".into(), ("\"h\"".into(), body(big + 1)));
        assert!(etags.get("huge").is_none());
        etags.insert("big7".into(), ("\"b2\"".into(), body(5)));
        assert_eq!(etags.get("big7").unwrap().0, "\"b2\"");
        assert_eq!(
            etags.bytes,
            etags.map.values().map(|((_, b), _)| b.len()).sum::<usize>()
        );
    }

    /// A rejected token goes out once for several searches and polls, not again on every one
    /// (P5v2-M2); after the wait, or with a new value in the Credential Manager, it is tried
    /// again.
    #[tokio::test]
    async fn a_rejected_token_is_sent_once_until_the_wait_ends_or_it_changes() {
        let (server, p) = instance(false, "").await;
        Mock::given(wiremock::matchers::any())
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_raw(r#"{"message":"Bad credentials"}"#, "application/json"),
            )
            .mount(&server)
            .await;
        for _ in 0..5 {
            let e = p.search(&q("")).await.unwrap_err();
            assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized, "{e}");
            assert!(p.0.poll().await.is_err());
        }
        let e = p.search(&q("")).await.unwrap_err();
        assert!(e.message.contains("as soon as the token changes"), "{e}");
        let first = server.received_requests().await.unwrap().len();
        assert!((1..=1).contains(&first), "{first} requests in one attempt");
        tokio::time::pause();
        tokio::time::advance(common::SIGN_IN_BACKOFF).await;
        tokio::time::resume();
        assert!(p.search(&q("")).await.is_err());
        let second = server.received_requests().await.unwrap().len();
        assert!(second > first, "once more after the wait");
        assert!(p.search(&q("")).await.is_err());
        assert!(p.0.poll().await.is_err());
        assert_eq!(server.received_requests().await.unwrap().len(), second);
        // A new value in the Credential Manager is tried at once.
        p.0.ctx
            .secrets
            .store()
            .write("scry/github", &SecretString::new("github_pat_0003"), None)
            .unwrap();
        assert!(p.search(&q("")).await.is_err());
        assert!(server.received_requests().await.unwrap().len() > second);
    }
}
