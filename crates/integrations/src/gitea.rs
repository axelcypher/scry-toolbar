//! Gitea and Forgejo: repositories and the state of their workflows, through API v1.
//!
//! Every request carries the access token (`Authorization: token <token>`). Without `owners`
//! the repositories are those the token sees (`/api/v1/repos/search`); with them, the
//! repositories of each user or organisation (`/api/v1/users/<owner>/repos`, else
//! `/api/v1/orgs/<owner>/repos`), page by page (50 each, at most 20 pages). The list is cached
//! briefly, so typing does not ask the server on every key. Results open the repository, its
//! Actions, issues and pull requests, and copy the clone addresses (HTTPS and SSH) and the name.
//! Nothing on the server is changed.
//!
//! Status: the runs of the ten most recently changed repositories that may have workflows (not
//! archived, no mirror, no fork, Actions not switched off), `actions/runs` (Gitea 1.24+,
//! Forgejo) or else `actions/tasks` (Gitea 1.22+), the newest 20 each. A repository whose
//! newest decisive run of a workflow on the default branch failed is degraded (see
//! [`forge::Verdict`]); one without any run is left alone for an hour. An owner whose
//! repositories cannot be read once keeps them (marked stale in the search) and is a check of
//! its own; a repository whose runs cannot be read once keeps its last check (both for at most
//! ten times the cache time, see [`common::stale_limit`]). A token the server rejects (401) is
//! not sent again on every search ([`SignInGuard`]); a 403 (a missing scope) only leaves out
//! what it was for.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::future::join_all;
use parking_lot::Mutex;
use scry_config::integrations::GiteaConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{Item, Provider, ProviderError, ProviderInfo, Query};
use scry_net::{ErrorKind, Http, Method, NetError, RequestBuilder, header};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::time::Instant;
use url::Url;

use crate::common::{self, Cache, Credential, Ctx, Kind, SignInGuard};
use crate::forge::{self, RawRepo, RawRun, RawRuns, Repo, RunMemory};

pub const KIND: Kind = Kind {
    key: "gitea",
    label: "Gitea",
    keyword: "git",
    icon: "git",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(120),
    inventory_ttl: Duration::from_secs(60),
    actions: false,
};

const SYSTEM: forge::System = forge::System {
    name: "Gitea",
    icon: "git",
};

/// Repositories per page (Gitea's default maximum).
pub const PAGE_LIMIT: usize = 50;
/// Most pages read per list (1000 repositories).
pub const MAX_PAGES: usize = 20;
/// Most repositories whose runs one status poll asks for.
pub const MAX_RUN_REPOS: usize = 10;

/// `/repos/search` wraps its list.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SearchResult {
    #[serde(deserialize_with = "common::nullable")]
    data: Vec<RawRepo>,
}

/// Where this server lists the runs of a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunsApi {
    /// `actions/runs`: Gitea 1.24+ and Forgejo.
    Runs,
    /// `actions/tasks`: Gitea 1.22 and 1.23 (one entry per job).
    Tasks,
}

impl RunsApi {
    fn segment(self) -> &'static str {
        match self {
            Self::Runs => "runs",
            Self::Tasks => "tasks",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Runs => Self::Tasks,
            Self::Tasks => Self::Runs,
        }
    }
}

pub use crate::forge::Inventory;

/// A Gitea or Forgejo server: search provider and status source.
pub struct Gitea {
    cfg: GiteaConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Inventory>,
    runs_api: Mutex<RunsApi>,
    memory: Mutex<RunMemory>,
    /// A token the server rejected: not sent again on every search and poll.
    guard: SignInGuard,
}

impl std::fmt::Debug for Gitea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gitea")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Gitea {
    pub fn new(cfg: GiteaConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            runs_api: Mutex::new(RunsApi::Runs),
            memory: Mutex::new(RunMemory::default()),
            guard: SignInGuard::new(Credential::Token),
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

    /// The access token; `Err` with the remembered rejection while the server's last refusal
    /// of it is recent (see [`SignInGuard`]).
    async fn token(&self) -> Result<SecretString, ProviderError> {
        let token = self
            .ctx
            .credential(&self.cfg, "token", self.cfg.token.as_ref())
            .await?;
        // The bare token as well: an error message may echo it without the scheme.
        self.http.set_secret("gitea-token", token.expose());
        self.guard.check(&token, &self.ctx)?;
        Ok(token)
    }

    /// Adds the token (`Authorization: token <token>`).
    fn auth(
        &self,
        http: &Http,
        builder: RequestBuilder,
        token: &SecretString,
    ) -> Result<RequestBuilder, NetError> {
        let value = SecretString::new(format!("token {}", token.expose()));
        http.secret_header(
            builder.header(header::ACCEPT, "application/json"),
            "Authorization",
            value.expose(),
        )
    }

    /// `<base>/api/v1/<segments…>?<query>`, each segment percent-encoded.
    fn api_url(
        &self,
        http: &Http,
        segments: &[&str],
        query: &[(&str, String)],
    ) -> Result<Url, NetError> {
        let mut url = http.url("api/v1/")?;
        url.path_segments_mut()
            .map_err(|()| NetError::Config("the Gitea address cannot take a path".to_owned()))?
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

    /// Every page of a repository list (`X-Total-Count` says how many there are; without it, a
    /// short page is the last one).
    async fn list<T: DeserializeOwned>(
        &self,
        http: &Http,
        token: &SecretString,
        segments: &[&str],
        query: &[(&str, String)],
        unwrap: fn(T) -> Vec<RawRepo>,
    ) -> Result<Vec<RawRepo>, NetError> {
        let mut out = Vec::new();
        for page in 1..=MAX_PAGES {
            let mut q = query.to_vec();
            q.push(("limit", PAGE_LIMIT.to_string()));
            q.push(("page", page.to_string()));
            let url = self.api_url(http, segments, &q)?;
            let req = self.auth(http, http.request_url(Method::GET, url), token)?;
            let response = self.guard.note(token, http.send(req).await)?;
            let total = response
                .headers()
                .get("x-total-count")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<usize>().ok());
            let (bytes, at) = http.read_body(response).await?;
            let items = unwrap(http.decode::<T>(&bytes, &at)?);
            let n = items.len();
            out.extend(items);
            let more = match total {
                Some(t) => n > 0 && out.len() < t,
                None => n >= PAGE_LIMIT,
            };
            if !more {
                break;
            }
        }
        Ok(out)
    }

    /// The repositories of a user, else of an organisation.
    async fn owner_repos(
        &self,
        http: &Http,
        token: &SecretString,
        owner: &str,
    ) -> Result<Vec<RawRepo>, NetError> {
        let plain = |v: Vec<RawRepo>| v;
        match self
            .list(http, token, &["users", owner, "repos"], &[], plain)
            .await
        {
            Err(e) if e.http_status() == Some(404) => {
                self.list(http, token, &["orgs", owner, "repos"], &[], plain)
                    .await
            }
            other => other,
        }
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
            let query = [("sort", "updated".to_owned()), ("order", "desc".to_owned())];
            raw = self
                .list(
                    http,
                    &token,
                    &["repos", "search"],
                    &query,
                    |r: SearchResult| r.data,
                )
                .await?;
        } else {
            let results = join_all(owners.iter().map(|o| self.owner_repos(http, &token, o))).await;
            // A rejected token is no gap of one owner.
            if let Some(e) = results
                .iter()
                .filter_map(|r| r.as_ref().err())
                .find(|e| self.guard.rejects(e))
            {
                return Err(common::rejection(e));
            }
            let mut first_error = None;
            for (owner, result) in owners.iter().zip(results) {
                match result {
                    Ok(list) => {
                        inv.answered(owner);
                        raw.extend(list);
                    }
                    Err(e) => {
                        tracing::debug!(owner = %owner, error = %e, "Gitea owner not readable; the last answer is kept");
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

    /// The newest runs of a repository; `None` when the server has no Actions for it.
    async fn runs(
        &self,
        http: &Http,
        token: &SecretString,
        repo: &Repo,
    ) -> Result<Option<Vec<RawRun>>, NetError> {
        let Some((owner, name)) = repo.owner_and_name() else {
            return Ok(None);
        };
        let first = *self.runs_api.lock();
        for api in [first, first.other()] {
            let query = [
                ("limit", forge::RUNS_PER_REPO.to_string()),
                ("page", "1".to_owned()),
            ];
            let url = self.api_url(
                http,
                &["repos", owner, name, "actions", api.segment()],
                &query,
            )?;
            let req = self.auth(http, http.request_url(Method::GET, url), token)?;
            match self.guard.note(token, http.json::<RawRuns>(req).await) {
                Ok(r) => {
                    if api != first {
                        *self.runs_api.lock() = api;
                    }
                    return Ok(Some(r.workflow_runs));
                }
                // This version lacks the endpoint, or the repository has no Actions.
                Err(e) if e.http_status() == Some(404) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }

    fn title(&self) -> String {
        common::display_name(&KIND, &self.cfg.name)
    }
}

/// The search provider of a Gitea or Forgejo server.
#[derive(Debug, Clone)]
pub struct GiteaProvider(pub Arc<Gitea>);

#[async_trait]
impl Provider for GiteaProvider {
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
impl StatusSource for Gitea {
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
        // The status asks now (once, without retries); the search keeps the last answer.
        let inv = self.cache.get_fresh(|| self.fetch(&self.check)).await?;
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
        let results = join_all(candidates.iter().map(|r| self.runs(&self.check, &token, r))).await;
        let mut denied = None;
        let mut memory = self.memory.lock();
        if let Some(e) = results
            .iter()
            .filter_map(|r| r.as_ref().err())
            .find(|e| self.guard.rejects(e))
        {
            return Err(common::rejection(e));
        }
        let keep = self.cache.max_age();
        for (repo, result) in candidates.iter().zip(results) {
            match result {
                Ok(runs) => out.extend(memory.record(repo, runs.as_deref(), now, ctx)),
                Err(e) if matches!(e.kind(), ErrorKind::Unauthorized | ErrorKind::Forbidden) => {
                    denied.get_or_insert(e.to_string());
                }
                Err(e) => out.push(memory.unreadable(repo, &e.to_string(), ctx, keep)),
            }
        }
        if let Some(e) = denied {
            out.push(
                Check::new("actions", "Actions", Health::Unknown).detail(format!(
                    "{}: {e}",
                    ctx.tr(
                        "das Token darf die Workflow-Läufe nicht lesen",
                        "the token may not read workflow runs"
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
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const TOKEN: &str = "gitea-tok-0123456789";

    /// A repository of the API; `extra` replaces fields (`,"private":true`).
    fn repo_json(owner: &str, name: &str, updated: &str, extra: &str) -> String {
        let mut v = serde_json::json!({
            "id": 1, "name": name, "full_name": format!("{owner}/{name}"),
            "owner": {"login": owner}, "description": format!("About {name}"),
            "private": false, "fork": false, "archived": false, "mirror": false, "empty": false,
            "html_url": format!("https://git.example.internal/{owner}/{name}"),
            "clone_url": format!("https://git.example.internal/{owner}/{name}.git"),
            "ssh_url": format!("git@git.example.internal:{owner}/{name}.git"),
            "default_branch": "main", "stars_count": 1, "updated_at": updated,
            "has_actions": true, "has_issues": true, "has_pull_requests": true
        });
        if !extra.is_empty() {
            let more: serde_json::Value =
                serde_json::from_str(&format!("{{{}}}", extra.trim_start_matches(','))).unwrap();
            for (k, x) in more.as_object().unwrap() {
                v[k] = x.clone();
            }
        }
        v.to_string()
    }

    async fn instance(german: bool, extra: &str) -> (MockServer, GiteaProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/gitea", &SecretString::new(TOKEN), None)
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
            "[[integrations.gitea]]\nname = \"home\"\nurl = \"{}\"\ntoken = \"credman:scry/gitea\"\n{timeout}{extra}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .gitea
            .remove(0);
        (server, GiteaProvider(Gitea::new(cfg, ctx).unwrap()))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("git {text}"),
            text: text.into(),
            keyword: Some("git".into()),
            generation: 1,
        }
    }

    fn json(body: String) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_raw(body, "application/json")
    }

    async fn mock_search(server: &MockServer, repos: &[String]) {
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/search"))
            .and(header("Authorization", format!("token {TOKEN}").as_str()))
            .and(query_param("limit", "50"))
            .and(query_param("page", "1"))
            .respond_with(
                json(format!(r#"{{"ok":true,"data":[{}]}}"#, repos.join(",")))
                    .insert_header("x-total-count", repos.len().to_string().as_str()),
            )
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn lists_the_repositories_the_token_sees() {
        let (server, p) = instance(true, "").await;
        mock_search(
            &server,
            &[
                repo_json("homelab", "apps", "2026-10-01T10:00:00Z", ""),
                repo_json(
                    "tobias",
                    "dotfiles",
                    "2026-09-01T10:00:00Z",
                    r#","private":true,"has_actions":false,"has_pull_requests":false"#,
                ),
            ],
        )
        .await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["repo/homelab/apps", "repo/tobias/dotfiles"]);
        let apps = &items[0];
        assert_eq!(apps.title, "homelab/apps");
        assert_eq!(apps.subtitle.as_deref(), Some("About apps · ★ 1"));
        let actions: Vec<_> = apps.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            actions,
            [
                "open",
                "open-actions",
                "open-issues",
                "open-pulls",
                "copy-clone",
                "copy-ssh",
                "copy-name"
            ]
        );
        assert!(
            apps.actions.iter().all(|a| a.risk == Risk::Safe),
            "read-only"
        );
        assert_eq!(apps.actions[0].title, "In Gitea öffnen");
        assert!(matches!(
            &apps.actions[0].kind,
            ActionKind::Open { target } if target == "https://git.example.internal/homelab/apps"
        ));
        assert!(matches!(
            &apps.actions[1].kind,
            ActionKind::Open { target } if target == "https://git.example.internal/homelab/apps/actions"
        ));
        assert!(matches!(
            &apps.actions[4].kind,
            ActionKind::Copy { text } if text == "https://git.example.internal/homelab/apps.git"
        ));
        assert!(matches!(
            &apps.actions[5].kind,
            ActionKind::Copy { text } if text == "git@git.example.internal:homelab/apps.git"
        ));
        assert!(apps.keywords.contains(&"homelab".to_owned()));
        let dotfiles = &items[1];
        assert_eq!(dotfiles.badges[0].text, "privat");
        let actions: Vec<_> = dotfiles.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            actions,
            ["open", "open-issues", "copy-clone", "copy-ssh", "copy-name"],
            "no Actions, no pull requests"
        );
        // Cached.
        let _ = p.search(&q("apps")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
        assert_eq!(p.info().keyword.as_deref(), Some("git"));
        assert!(p.info().remote);
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn owners_are_users_or_organisations_and_pages_are_followed() {
        let (server, p) = instance(
            false,
            "owners = [\"tobias\", \"homelab\", \" \", \"gone\"]\n",
        )
        .await;
        let page1: Vec<String> = (0..50)
            .map(|i| repo_json("tobias", &format!("r{i}"), "2026-10-01T10:00:00Z", ""))
            .collect();
        Mock::given(method("GET"))
            .and(path("/api/v1/users/tobias/repos"))
            .and(query_param("page", "1"))
            .respond_with(
                json(format!("[{}]", page1.join(","))).insert_header("x-total-count", "51"),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/users/tobias/repos"))
            .and(query_param("page", "2"))
            .respond_with(
                json(format!(
                    "[{}]",
                    repo_json("tobias", "last", "2026-10-01T10:00:00Z", "")
                ))
                .insert_header("x-total-count", "51"),
            )
            .mount(&server)
            .await;
        // An organisation is not a user here.
        Mock::given(method("GET"))
            .and(path("/api/v1/users/homelab/repos"))
            .respond_with(
                ResponseTemplate::new(404).set_body_string(r#"{"message":"user does not exist"}"#),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/orgs/homelab/repos"))
            .respond_with(json(format!(
                "[{},{}]",
                repo_json("homelab", "apps", "2026-10-01T10:00:00Z", ""),
                // Listed twice (also through the user): shown once.
                repo_json("tobias", "r0", "2026-10-01T10:00:00Z", "")
            )))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/users/gone/repos"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/orgs/gone/repos"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 52, "50 + 1 of the user, 1 of the organisation");
        assert!(items.iter().any(|i| i.id == "repo/homelab/apps"));
        // The owner that does not exist is a check of its own; the others are fine.
        Mock::given(method("GET"))
            .and(path_regex_actions())
            .respond_with(json(r#"{"workflow_runs":[],"total_count":0}"#.to_owned()))
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        let gone = checks.iter().find(|c| c.id == "owner/gone").unwrap();
        assert_eq!(gone.health, Health::Unknown);
        assert!(
            gone.detail
                .as_deref()
                .unwrap()
                .starts_with("not readable: ")
        );
    }

    fn path_regex_actions() -> wiremock::matchers::PathRegexMatcher {
        wiremock::matchers::path_regex(r"^/api/v1/repos/[^/]+/[^/]+/actions/(runs|tasks)$")
    }

    #[tokio::test]
    async fn failed_workflows_degrade_their_repository() {
        let (server, p) = instance(false, "").await;
        mock_search(
            &server,
            &[
                repo_json("homelab", "apps", "2026-10-03T10:00:00Z", ""),
                repo_json("homelab", "site", "2026-10-02T10:00:00Z", ""),
                repo_json(
                    "homelab",
                    "old",
                    "2026-10-01T10:00:00Z",
                    r#","archived":true"#,
                ),
                repo_json("homelab", "quiet", "2026-09-01T10:00:00Z", ""),
            ],
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/homelab/apps/actions/runs"))
            .and(query_param("limit", "20"))
            .and(header("Authorization", format!("token {TOKEN}").as_str()))
            .respond_with(json(
                r#"{"workflow_runs":[
                    {"id":12,"path":"ci.yml@refs/heads/main","head_branch":"main","status":"completed","conclusion":"failure","run_number":12,"html_url":"https://git.example.internal/homelab/apps/actions/runs/12"},
                    {"id":11,"path":"ci.yml@refs/heads/main","head_branch":"main","status":"completed","conclusion":"success","run_number":11}
                ],"total_count":2}"#
                    .to_owned(),
            ))
            .expect(2)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/homelab/site/actions/runs"))
            .respond_with(json(
                r#"{"workflow_runs":[{"id":3,"path":"deploy.yml","head_branch":"main","status":"completed","conclusion":"success","run_number":3}]}"#
                    .to_owned(),
            ))
            .mount(&server)
            .await;
        // A repository without runs is asked once, then left alone.
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/homelab/quiet/actions/runs"))
            .respond_with(json(r#"{"workflow_runs":null,"total_count":0}"#.to_owned()))
            .expect(1)
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            ["repo/homelab/apps", "repo/homelab/site"],
            "archived: not asked"
        );
        assert_eq!(checks[0].health, Health::Degraded);
        assert_eq!(checks[0].detail.as_deref(), Some("ci failed (#12)"));
        assert_eq!(
            checks[0].url.as_deref(),
            Some("https://git.example.internal/homelab/apps/actions/runs/12")
        );
        assert_eq!(checks[1].health, Health::Ok);
        assert_eq!(checks[1].detail.as_deref(), Some("1 workflow ok"));
        // The search shows what the status found.
        let items = p.search(&q("")).await.unwrap();
        assert!(items[0].badges.iter().any(|b| b.text == "workflow failed"));
        assert!(items[1].badges.is_empty());
        let _ = p.0.poll().await.unwrap();
        assert!(
            !server
                .received_requests()
                .await
                .unwrap()
                .iter()
                .any(|r| r.url.path().contains("/old/")),
            "archived repositories are not asked"
        );
    }

    #[tokio::test]
    async fn older_servers_list_tasks_and_the_choice_is_kept() {
        let (server, p) = instance(false, "").await;
        mock_search(
            &server,
            &[
                repo_json("homelab", "apps", "2026-10-03T10:00:00Z", ""),
                repo_json("homelab", "site", "2026-10-02T10:00:00Z", ""),
            ],
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/homelab/apps/actions/runs"))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/homelab/apps/actions/tasks"))
            .respond_with(json(
                r#"{"workflow_runs":[
                    {"id":2,"name":"test","workflow_id":"ci.yml","head_branch":"main","status":"failure","run_number":7},
                    {"id":1,"name":"lint","workflow_id":"ci.yml","head_branch":"main","status":"success","run_number":7}
                ],"total_count":2}"#
                    .to_owned(),
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/homelab/site/actions/tasks"))
            .respond_with(json(
                r#"{"workflow_runs":[{"id":3,"name":"build","workflow_id":"ci.yml","head_branch":"main","status":"success","run_number":1}]}"#
                    .to_owned(),
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/homelab/site/actions/runs"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        // The two repositories are asked at once: the first poll may try both endpoints for
        // both; the second asks only `tasks`.
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks.len(), 2, "{checks:?}");
        let _ = p.0.poll().await.unwrap();
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks[0].health, Health::Degraded);
        assert_eq!(checks[0].detail.as_deref(), Some("ci failed (#7)"));
        assert_eq!(
            checks[0].url.as_deref(),
            Some("https://git.example.internal/homelab/apps/actions"),
            "tasks carry no run page"
        );
    }

    #[tokio::test]
    async fn a_token_without_access_to_runs_is_one_check() {
        let (server, p) = instance(false, "").await;
        mock_search(
            &server,
            &[repo_json("homelab", "apps", "2026-10-03T10:00:00Z", "")],
        )
        .await;
        Mock::given(method("GET"))
            .and(path_regex_actions())
            .respond_with(
                ResponseTemplate::new(403)
                    .set_body_string(format!(r#"{{"message":"token {TOKEN} lacks scope"}}"#)),
            )
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].id, "actions");
        assert_eq!(checks[0].health, Health::Unknown);
        let detail = checks[0].detail.as_deref().unwrap();
        assert!(!detail.contains(TOKEN), "{detail}");
        // A server error of one repository is that repository's check.
        server.reset().await;
        mock_search(
            &server,
            &[repo_json("homelab", "apps", "2026-10-03T10:00:00Z", "")],
        )
        .await;
        Mock::given(method("GET"))
            .and(path_regex_actions())
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks[0].id, "repo/homelab/apps");
        assert_eq!(checks[0].health, Health::Unknown);
    }

    #[tokio::test]
    async fn rejected_tokens_and_errors_never_show_the_secret() {
        // A new instance each: a rejected token is not sent again at once.
        for status in [401, 403, 429, 500] {
            let (server, p) = instance(false, "").await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(status)
                        .set_body_string(format!(r#"{{"message":"bad token {TOKEN}"}}"#)),
                )
                .mount(&server)
                .await;
            p.0.cache.invalidate();
            let e = p.search(&q("")).await.unwrap_err();
            assert!(!e.message.contains(TOKEN), "{status}: {}", e.message);
            let e = p.0.poll().await.unwrap_err();
            assert!(!e.message.contains(TOKEN), "{status}: {}", e.message);
            let expected = match status {
                401 | 403 => scry_core::ProviderErrorKind::Unauthorized,
                _ => scry_core::ProviderErrorKind::Unavailable,
            };
            assert_eq!(e.kind, expected, "{status}");
        }
    }

    #[tokio::test]
    async fn a_slow_server_is_unavailable_and_search_keeps_the_last_list() {
        let (server, p) = instance(false, "").await;
        mock_search(
            &server,
            &[repo_json("homelab", "apps", "2026-10-03T10:00:00Z", "")],
        )
        .await;
        Mock::given(method("GET"))
            .and(path_regex_actions())
            .respond_with(json(r#"{"workflow_runs":[]}"#.to_owned()))
            .mount(&server)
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
        assert_eq!(items.len(), 1, "the last list");
        assert!(items[0].badges.iter().any(|b| b.text == "stale"));
        assert!(p.0.poll().await.is_err(), "the status is never stale");

        let (server, p) = instance(false, "timeout = \"1s\"\n").await;
        Mock::given(method("GET"))
            .respond_with(json("{}".to_owned()).set_delay(Duration::from_secs(5)))
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable, "{e}");
    }

    #[tokio::test]
    async fn a_base_path_is_kept() {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/gitea", &SecretString::new(TOKEN), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german: false,
        };
        let toml = format!(
            "[[integrations.gitea]]\nname = \"home\"\nurl = \"{}/git/\"\ntoken = \"credman:scry/gitea\"\nowners = [\"a b\"]\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .gitea
            .remove(0);
        let p = GiteaProvider(Gitea::new(cfg, ctx).unwrap());
        Mock::given(method("GET"))
            .and(path("/git/api/v1/users/a%20b/repos"))
            .respond_with(json("[]".to_owned()))
            .expect(1)
            .mount(&server)
            .await;
        assert!(p.search(&q("")).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_missing_token_asks_nothing() {
        let server = MockServer::start().await;
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let toml = format!(
            "[[integrations.gitea]]\nname = \"home\"\nurl = \"{}\"\ntoken = \"credman:scry/none\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .gitea
            .remove(0);
        let p = GiteaProvider(Gitea::new(cfg, ctx).unwrap());
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(p.0.poll().await.is_err());
        assert!(server.received_requests().await.unwrap().is_empty());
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
                    .set_body_raw(r#"{"message":"user does not exist"}"#, "application/json"),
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
            .write("scry/gitea", &SecretString::new("gitea-token-0003"), None)
            .unwrap();
        assert!(p.search(&q("")).await.is_err());
        assert!(server.received_requests().await.unwrap().len() > second);
    }
}
