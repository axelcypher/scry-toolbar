//! authentik: applications and outposts through API v3, and the health of the outposts.
//!
//! Every request carries the API token (`Authorization: Bearer <token>`). The applications
//! (`/api/v3/core/applications/`, with `superuser_full_list=true`: all of them for an
//! administrator, otherwise those the token's user may open) and the outposts
//! (`/api/v3/outposts/instances/`) are read page by page (100 each, at most 10 pages) and
//! cached briefly. Applications open their launch address when it is http(s), and the
//! application in the admin interface; outposts open the outpost list. Nothing is changed.
//!
//! Status: one check per outpost that serves at least one provider, from
//! `/api/v3/outposts/instances/<uuid>/health/` (one entry per running instance of the outpost):
//! none is down (not connected), an instance whose version differs from the server's is
//! degraded (outdated), otherwise ok. At most 25 outposts are asked per poll. A list that cannot
//! be read once keeps what it held last time (marked stale in the search) and is a check of its
//! own; an outpost whose health cannot be read once keeps its last health (both for at most ten
//! times the cache time, see [`common::stale_limit`]). A token authentik rejects (401, or 403
//! "Token invalid/expired") is not sent again on every search ([`SignInGuard`]); a 403 for a
//! missing permission only leaves out that list.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::future::join_all;
use parking_lot::Mutex;
use scry_config::integrations::AuthentikConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query,
    Risk, Tone,
};
use scry_net::{Http, Method, NetError, RequestBuilder, header};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::time::Instant;
use url::Url;

use crate::common::{self, AnsweredParts, Cache, Credential, Ctx, Kind, SignInGuard};
use crate::forge::web_address;

pub const KIND: Kind = Kind {
    key: "authentik",
    label: "authentik",
    keyword: "auth",
    icon: "lock",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(60),
    inventory_ttl: Duration::from_secs(60),
    actions: false,
};

/// Entries per page.
pub const PAGE_SIZE: usize = 100;
/// Most pages read per list.
pub const MAX_PAGES: usize = 10;
/// Most outposts whose health one poll asks for.
pub const MAX_OUTPOSTS: usize = 25;

// --- The API's shapes (only the fields Scry reads) ---

/// A page of a list: `pagination.next` is the number of the next page, 0 after the last.
#[derive(Debug, Deserialize)]
struct Paged<T> {
    #[serde(default)]
    pagination: Option<Pagination>,
    #[serde(default = "Vec::new")]
    results: Vec<T>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Pagination {
    next: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawApp {
    name: Option<String>,
    slug: Option<String>,
    launch_url: Option<String>,
    meta_description: Option<String>,
    meta_publisher: Option<String>,
    group: Option<String>,
    provider_obj: Option<RawProvider>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawProvider {
    name: Option<String>,
    verbose_name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawOutpost {
    pk: Option<String>,
    name: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(deserialize_with = "common::nullable")]
    providers: Vec<Value>,
    #[serde(deserialize_with = "common::nullable")]
    providers_obj: Vec<RawProvider>,
    managed: Option<String>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
struct RawHealth {
    version: Option<String>,
    version_should: Option<String>,
    version_outdated: Option<bool>,
}

/// An application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Application {
    pub slug: String,
    pub name: String,
    /// Its launch address (http(s) only).
    pub launch_url: Option<String>,
    pub description: Option<String>,
    pub publisher: Option<String>,
    pub group: Option<String>,
    /// The provider it uses ("Proxy Provider immich").
    pub provider: Option<String>,
}

impl Application {
    fn from_raw(r: RawApp) -> Option<Self> {
        let slug = common::present(r.slug.as_deref())?.to_owned();
        Some(Self {
            name: common::present(r.name.as_deref()).map_or_else(|| slug.clone(), str::to_owned),
            // authentik marks applications without a launch address as `blank://blank`.
            launch_url: r.launch_url.as_deref().and_then(|u| web_address(u, false)),
            description: common::present(r.meta_description.as_deref()).map(str::to_owned),
            publisher: common::present(r.meta_publisher.as_deref()).map(str::to_owned),
            group: common::present(r.group.as_deref()).map(str::to_owned),
            provider: r.provider_obj.and_then(|p| {
                let name = common::present(p.name.as_deref())?;
                Some(match common::present(p.verbose_name.as_deref()) {
                    Some(kind) => format!("{kind} {name}"),
                    None => name.to_owned(),
                })
            }),
            slug,
        })
    }
}

/// An outpost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outpost {
    pub id: String,
    pub name: String,
    /// `proxy`, `ldap`, `radius`, `rac`.
    pub kind: Option<String>,
    /// Names of the providers it serves.
    pub providers: Vec<String>,
    /// How many providers it serves.
    pub provider_count: usize,
    /// authentik's own outpost.
    pub embedded: bool,
}

impl Outpost {
    fn from_raw(r: RawOutpost) -> Option<Self> {
        let id = common::present(r.pk.as_deref())?.to_owned();
        Some(Self {
            name: common::present(r.name.as_deref()).map_or_else(|| id.clone(), str::to_owned),
            kind: common::present(r.kind.as_deref()).map(str::to_owned),
            providers: r
                .providers_obj
                .iter()
                .filter_map(|p| common::present(p.name.as_deref()).map(str::to_owned))
                .collect(),
            provider_count: r.providers.len().max(r.providers_obj.len()),
            embedded: r
                .managed
                .as_deref()
                .is_some_and(|m| m.ends_with("/embedded")),
            id,
        })
    }
}

/// What an outpost's instances report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutpostHealth {
    pub health: Health,
    pub detail: String,
}

impl OutpostHealth {
    fn of(instances: &[RawHealth], ctx: &Ctx) -> Self {
        if instances.is_empty() {
            return Self {
                health: Health::Down,
                detail: ctx.tr("nicht verbunden", "not connected").to_owned(),
            };
        }
        let outdated: Vec<&RawHealth> = instances
            .iter()
            .filter(|h| h.version_outdated == Some(true))
            .collect();
        if let Some(h) = outdated.first() {
            let have = h.version.as_deref().unwrap_or("?");
            let detail = match h.version_should.as_deref() {
                Some(should) if ctx.german => format!("veraltet: {have} (erwartet {should})"),
                Some(should) => format!("outdated: {have} (expected {should})"),
                None => format!("{}: {have}", ctx.tr("veraltet", "outdated")),
            };
            return Self {
                health: Health::Degraded,
                detail,
            };
        }
        let n = instances.len();
        let version = instances[0].version.as_deref().map(|v| format!(" · {v}"));
        let detail = match (n, ctx.german) {
            (1, true) => "1 Instanz verbunden".to_owned(),
            (n, true) => format!("{n} Instanzen verbunden"),
            (1, false) => "1 instance connected".to_owned(),
            (n, false) => format!("{n} instances connected"),
        } + version.as_deref().unwrap_or("");
        Self {
            health: Health::Ok,
            detail,
        }
    }
}

/// The part of an [`Inventory`] with the applications.
const APPLICATIONS: &str = "applications";
/// The part of an [`Inventory`] with the outposts.
const OUTPOSTS: &str = "outposts";

/// The applications and outposts of an instance.
#[derive(Debug, Default)]
pub struct Inventory {
    pub applications: Vec<Application>,
    pub outposts: Vec<Outpost>,
    /// Lists that could not be read (`APPLICATIONS`, `OUTPOSTS`), with the reason.
    pub failed: Vec<(&'static str, String)>,
    /// When each list last answered, and which ones are taken over.
    pub parts: AnsweredParts,
}

impl Inventory {
    /// Takes the lists that could not be read from `previous` while their last real answer is
    /// younger than `limit`: a list that fails once does not make its outposts (and their
    /// confirmed problems) vanish.
    fn carry_over(&mut self, previous: &Inventory, limit: Duration) {
        for (list, _) in &self.failed {
            if !self.parts.carry(&previous.parts, list, limit) {
                continue;
            }
            match *list {
                APPLICATIONS => self.applications = previous.applications.clone(),
                OUTPOSTS => self.outposts = previous.outposts.clone(),
                _ => {}
            }
        }
    }
}

/// An authentik instance: search provider and status source.
pub struct Authentik {
    cfg: AuthentikConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Inventory>,
    /// The health of each outpost from the polls, with the time it was read, for the search
    /// and for an outpost whose health cannot be read once.
    health: Mutex<HashMap<String, (OutpostHealth, Instant)>>,
    /// A token authentik rejected: not sent again on every search and poll.
    guard: SignInGuard,
}

/// Whether authentik rejected the token: 401, or the 403 it answers an unknown or expired
/// token with ("Token invalid/expired", "Authentication credentials were not provided."). A
/// 403 "You do not have permission to perform this action." is a missing permission.
fn rejects_token(e: &NetError) -> bool {
    match e {
        NetError::Unauthorized { .. } => true,
        NetError::Forbidden { detail, .. } => {
            let d = detail.to_ascii_lowercase();
            [
                "token invalid",
                "invalid token",
                "token expired",
                "credentials were not provided",
            ]
            .iter()
            .any(|m| d.contains(m))
        }
        _ => false,
    }
}

impl std::fmt::Debug for Authentik {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Authentik")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Authentik {
    pub fn new(cfg: AuthentikConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            health: Mutex::new(HashMap::new()),
            guard: SignInGuard::new(Credential::Token).rejecting(rejects_token),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// The API token; `Err` with the remembered rejection while authentik's last refusal of it
    /// is recent (see [`SignInGuard`]).
    async fn token(&self) -> Result<SecretString, ProviderError> {
        let token = self
            .ctx
            .credential(&self.cfg, "token", self.cfg.token.as_ref())
            .await?;
        // The bare token as well: an error message may echo it without the scheme.
        self.http.set_secret("authentik-token", token.expose());
        self.guard.check(&token, &self.ctx)?;
        Ok(token)
    }

    /// Adds the API token (`Authorization: Bearer <token>`).
    fn auth(
        &self,
        http: &Http,
        builder: RequestBuilder,
        token: &SecretString,
    ) -> Result<RequestBuilder, NetError> {
        let value = SecretString::new(format!("Bearer {}", token.expose()));
        http.secret_header(
            builder.header(header::ACCEPT, "application/json"),
            "Authorization",
            value.expose(),
        )
    }

    /// `<base>/api/v3/<segments…>/?<query>` (authentik's paths end with a slash).
    fn api_url(
        &self,
        http: &Http,
        segments: &[&str],
        query: &[(&str, String)],
    ) -> Result<Url, NetError> {
        let mut url = http.url("api/v3/")?;
        url.path_segments_mut()
            .map_err(|()| NetError::Config("the authentik address cannot take a path".to_owned()))?
            .pop_if_empty()
            .extend(segments)
            .push("");
        if !query.is_empty() {
            let mut q = url.query_pairs_mut();
            for (k, v) in query {
                q.append_pair(k, v);
            }
        }
        Ok(url)
    }

    /// Every page of a list.
    async fn list<T: DeserializeOwned>(
        &self,
        http: &Http,
        token: &SecretString,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<Vec<T>, NetError> {
        let mut out = Vec::new();
        let mut page = 1;
        for _ in 0..MAX_PAGES {
            let mut q: Vec<(&str, String)> =
                query.iter().map(|(k, v)| (*k, (*v).to_owned())).collect();
            q.push(("page_size", PAGE_SIZE.to_string()));
            q.push(("page", page.to_string()));
            let url = self.api_url(http, segments, &q)?;
            let req = self.auth(http, http.request_url(Method::GET, url), token)?;
            let list: Paged<T> = self.guard.note(token, http.json(req).await)?;
            let n = list.results.len();
            out.extend(list.results);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let next = list
                .pagination
                .and_then(|p| p.next)
                .filter(|n| n.is_finite() && *n >= 1.0)
                .map(|n| n as usize);
            match next {
                Some(next) if next > page && n > 0 => page = next,
                _ => break,
            }
        }
        Ok(out)
    }

    /// The applications and outposts (cached).
    pub async fn inventory(&self) -> Result<Arc<Inventory>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    async fn fetch(&self, http: &Http) -> Result<Inventory, ProviderError> {
        let token = self.token().await?;
        let (apps, outposts) = tokio::join!(
            self.list::<RawApp>(
                http,
                &token,
                &["core", "applications"],
                &[("superuser_full_list", "true"), ("ordering", "name")],
            ),
            self.list::<RawOutpost>(
                http,
                &token,
                &["outposts", "instances"],
                &[("ordering", "name")],
            ),
        );
        // A rejected token is no gap of one list.
        for r in [apps.as_ref().err(), outposts.as_ref().err()] {
            if let Some(e) = r.filter(|e| self.guard.rejects(e)) {
                return Err(common::rejection(e));
            }
        }
        let mut inv = Inventory::default();
        match (apps, outposts) {
            (Err(e), Err(_)) => return Err(e.into()),
            (apps, outposts) => {
                match apps {
                    Ok(list) => {
                        inv.parts.answered(APPLICATIONS);
                        inv.applications =
                            list.into_iter().filter_map(Application::from_raw).collect();
                    }
                    Err(e) => inv.failed.push((APPLICATIONS, e.to_string())),
                }
                match outposts {
                    Ok(list) => {
                        inv.parts.answered(OUTPOSTS);
                        inv.outposts = list.into_iter().filter_map(Outpost::from_raw).collect();
                    }
                    Err(e) => inv.failed.push((OUTPOSTS, e.to_string())),
                }
            }
        }
        for (list, e) in &inv.failed {
            tracing::debug!(list, error = %e, "authentik list not readable; the last answer is kept");
        }
        if let Some(previous) = self.cache.last() {
            inv.carry_over(&previous, self.cache.max_age());
        }
        Ok(inv)
    }

    /// A page of the admin interface (`<url>/if/admin/#<route>`).
    fn admin_url(&self, route: &str) -> String {
        match self.http.url("if/admin/") {
            Ok(mut u) => {
                u.set_fragment(Some(route));
                u.to_string()
            }
            Err(_) => self.cfg.url.to_string(),
        }
    }

    fn app_item(&self, a: &Application) -> Item {
        let ctx = &self.ctx;
        let mut parts: Vec<String> = Vec::new();
        if let Some(u) = &a.launch_url {
            parts.push(u.trim_end_matches('/').to_owned());
        }
        if let Some(g) = &a.group {
            parts.push(g.clone());
        }
        if let Some(d) = &a.description {
            parts.push(scry_common::redact::truncate(d, 120));
        }
        let mut item = Item::new(format!("app/{}", a.slug), a.name.clone())
            .icon(Icon::Builtin(KIND.icon.to_owned()));
        if !parts.is_empty() {
            item = item.subtitle(parts.join(" · "));
        }
        if let Some(u) = &a.launch_url {
            item = item.action(Action::new(
                "open",
                ctx.tr("Öffnen", "Open"),
                Risk::Safe,
                ActionKind::Open { target: u.clone() },
            ));
        }
        item = item.action(Action::new(
            "open-admin",
            ctx.tr("In authentik verwalten", "Open in authentik admin"),
            Risk::Safe,
            ActionKind::Open {
                target: self.admin_url(&format!("/core/applications/{}", a.slug)),
            },
        ));
        if let Some(u) = &a.launch_url {
            item = item.action(Action::copy(
                "copy-url",
                ctx.tr("Adresse kopieren", "Copy address"),
                u.clone(),
            ));
        }
        item = item.keyword(a.slug.clone());
        for k in a.group.iter().chain(a.publisher.iter()) {
            item = item.keyword(k.clone());
        }
        let mut rows = vec![(
            ctx.tr("Anwendung", "Application").to_owned(),
            a.name.clone(),
        )];
        let mut row = |key: &str, value: Option<String>| {
            if let Some(v) = value {
                rows.push((key.to_owned(), v));
            }
        };
        row("Slug", Some(a.slug.clone()));
        row(ctx.tr("Adresse", "Launch URL"), a.launch_url.clone());
        row(ctx.tr("Gruppe", "Group"), a.group.clone());
        row("Provider", a.provider.clone());
        row(ctx.tr("Herausgeber", "Publisher"), a.publisher.clone());
        row(ctx.tr("Beschreibung", "Description"), a.description.clone());
        item.preview(Preview::Table(rows))
    }

    fn outpost_item(&self, o: &Outpost, health: Option<&OutpostHealth>) -> Item {
        let ctx = &self.ctx;
        let mut parts = vec!["Outpost".to_owned()];
        if let Some(k) = &o.kind {
            parts.push(k.clone());
        }
        parts.push(match (o.provider_count, ctx.german) {
            (1, true) => "1 Provider".to_owned(),
            (n, true) => format!("{n} Provider"),
            (1, false) => "1 provider".to_owned(),
            (n, false) => format!("{n} providers"),
        });
        let mut item = Item::new(format!("outpost/{}", o.id), o.name.clone())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("shield".to_owned()))
            .action(Action::new(
                "open-admin",
                ctx.tr("Outposts öffnen", "Open outposts"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.admin_url("/outpost/outposts"),
                },
            ))
            .action(Action::copy(
                "copy-name",
                ctx.tr("Namen kopieren", "Copy name"),
                o.name.clone(),
            ))
            .keyword("outpost");
        if let Some(h) = health {
            let (text, tone) = match h.health {
                Health::Ok => (ctx.tr("verbunden", "connected"), Tone::Ok),
                Health::Degraded => (ctx.tr("veraltet", "outdated"), Tone::Warning),
                Health::Down => (ctx.tr("nicht verbunden", "not connected"), Tone::Error),
                Health::Unknown => (ctx.tr("unbekannt", "unknown"), Tone::Neutral),
            };
            item = item.badge(Badge::new(text, tone));
        }
        for p in &o.providers {
            item = item.keyword(p.clone());
        }
        let mut rows = vec![("Outpost".to_owned(), o.name.clone())];
        if let Some(k) = &o.kind {
            rows.push((ctx.tr("Art", "Type").to_owned(), k.clone()));
        }
        if !o.providers.is_empty() {
            rows.push(("Provider".to_owned(), o.providers.join(", ")));
        }
        if o.embedded {
            rows.push((
                ctx.tr("Eingebettet", "Embedded").to_owned(),
                ctx.tr("ja", "yes").to_owned(),
            ));
        }
        if let Some(h) = health {
            rows.push(("Status".to_owned(), h.detail.clone()));
        }
        item.preview(Preview::Table(rows))
    }

    fn title(&self) -> String {
        common::display_name(&KIND, &self.cfg.name)
    }
}

/// The search provider of an authentik instance.
#[derive(Debug, Clone)]
pub struct AuthentikProvider(pub Arc<Authentik>);

#[async_trait]
impl Provider for AuthentikProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let a = &self.0;
        let inv = a.inventory().await?;
        // Results of a list taken over from an earlier answer are stale.
        let apps_stale = inv.parts.is_carried(APPLICATIONS);
        let outposts_stale = inv.parts.is_carried(OUTPOSTS);
        let mut items: Vec<Item> = inv
            .applications
            .iter()
            .map(|x| common::mark_stale_one(a.app_item(x), apps_stale, &a.ctx))
            .collect();
        {
            let health = a.health.lock();
            items.extend(inv.outposts.iter().map(|o| {
                common::mark_stale_one(
                    a.outpost_item(o, health.get(&o.id).map(|(h, _)| h)),
                    outposts_stale,
                    &a.ctx,
                )
            }));
        }
        Ok(common::mark_stale(items, a.cache.stale(), &a.ctx))
    }
}

#[async_trait]
impl StatusSource for Authentik {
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
        let mut out: Vec<Check> = Vec::new();
        for (list, e) in &inv.failed {
            let (de, en) = match *list {
                APPLICATIONS => ("Anwendungen", "Applications"),
                _ => ("Outposts", "Outposts"),
            };
            out.push(
                Check::new(format!("list/{list}"), ctx.tr(de, en), Health::Unknown)
                    .detail(format!("{}: {e}", ctx.tr("nicht lesbar", "not readable"))),
            );
        }
        // Outposts without providers serve nothing: their connection does not matter.
        let serving: Vec<&Outpost> = inv
            .outposts
            .iter()
            .filter(|o| o.provider_count > 0)
            .take(MAX_OUTPOSTS)
            .collect();
        let token = self.token().await?;
        let results = join_all(serving.iter().map(|o| async {
            let url = self.api_url(
                &self.check,
                &["outposts", "instances", &o.id, "health"],
                &[],
            )?;
            let req = self.auth(
                &self.check,
                self.check.request_url(Method::GET, url),
                &token,
            )?;
            self.guard
                .note(&token, self.check.json::<Vec<RawHealth>>(req).await)
        }))
        .await;
        let mut health = HashMap::new();
        let previous = std::mem::take(&mut *self.health.lock());
        let keep = self.cache.max_age();
        let url = self.admin_url("/outpost/outposts");
        for (o, result) in serving.iter().zip(results) {
            let (h, detail) = match result {
                Ok(instances) => {
                    let h = OutpostHealth::of(&instances, ctx);
                    health.insert(o.id.clone(), (h.clone(), Instant::now()));
                    (h.health, h.detail)
                }
                Err(e) => match previous.get(&o.id).filter(|(_, at)| at.elapsed() < keep) {
                    // Not readable this time: the last health stays (with its old time).
                    Some((last, at)) => {
                        health.insert(o.id.clone(), (last.clone(), *at));
                        (
                            last.health,
                            format!(
                                "{} ({}: {e})",
                                last.detail,
                                ctx.tr("jetzt nicht lesbar", "not readable now")
                            ),
                        )
                    }
                    None => (
                        Health::Unknown,
                        format!(
                            "{}: {e}",
                            ctx.tr("Zustand nicht lesbar", "health not readable")
                        ),
                    ),
                },
            };
            out.push(
                Check::new(format!("outpost/{}", o.id), o.name.clone(), h)
                    .detail(detail)
                    .url(url.clone()),
            );
        }
        *self.health.lock() = health;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const TOKEN: &str = "ak-token-0123456789abcdef";

    const APPS: &str = r#"{"pagination":{"next":0,"previous":0,"count":4,"current":1,"total_pages":1,"start_index":1,"end_index":4},
        "results":[
        {"pk":"5f0c8a5e-0000-4000-8000-000000000001","name":"Immich","slug":"immich","provider":1,
         "provider_obj":{"pk":1,"name":"immich-proxy","verbose_name":"Proxy Provider"},
         "launch_url":"https://photos.example.internal","meta_launch_url":"","meta_description":"Photos",
         "meta_publisher":"Immich","group":"Media","open_in_new_tab":true},
        {"pk":"5f0c8a5e-0000-4000-8000-000000000002","name":"LDAP","slug":"ldap","launch_url":"blank://blank","group":""},
        {"pk":"5f0c8a5e-0000-4000-8000-000000000003","name":"Bad","slug":"bad","launch_url":"javascript:alert(1)"},
        {"pk":"5f0c8a5e-0000-4000-8000-000000000004","name":"No slug","slug":""}
    ]}"#;

    const OUTPOSTS: &str = r#"{"pagination":{"next":0},"results":[
        {"pk":"aaaaaaaa-0000-4000-8000-000000000001","name":"authentik Embedded Outpost","type":"proxy",
         "providers":[1],"providers_obj":[{"pk":1,"name":"immich-proxy"}],"managed":"goauthentik.io/outposts/embedded"},
        {"pk":"aaaaaaaa-0000-4000-8000-000000000002","name":"ldap-outpost","type":"ldap","providers":[2],"providers_obj":[{"pk":2,"name":"ldap"}]},
        {"pk":"aaaaaaaa-0000-4000-8000-000000000003","name":"radius","type":"radius","providers":[3],"providers_obj":[{"pk":3,"name":"radius"}]},
        {"pk":"aaaaaaaa-0000-4000-8000-000000000004","name":"spare","type":"proxy","providers":[],"providers_obj":[]}
    ]}"#;

    async fn instance(german: bool, extra: &str) -> (MockServer, AuthentikProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/authentik", &SecretString::new(TOKEN), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let timeout = if extra.contains("timeout") {
            ""
        } else {
            "timeout = \"30s\"\n"
        };
        let toml = format!(
            "[[integrations.authentik]]\nname = \"auth\"\nurl = \"{}\"\ntoken = \"credman:scry/authentik\"\n{timeout}{extra}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .authentik
            .remove(0);
        (server, AuthentikProvider(Authentik::new(cfg, ctx).unwrap()))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("auth {text}"),
            text: text.into(),
            keyword: Some("auth".into()),
            generation: 1,
        }
    }

    fn json(body: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
    }

    fn health(version: &str, outdated: bool) -> String {
        format!(
            r#"{{"uid":"u1","last_seen":"2026-10-15T10:00:00Z","version":"{version}","version_should":"2026.8.1",
                "version_outdated":{outdated},"golang_version":"go1.24","hostname":"ak-outpost-1"}}"#
        )
    }

    async fn mock(server: &MockServer) {
        Mock::given(method("GET"))
            .and(path("/api/v3/core/applications/"))
            .and(query_param("superuser_full_list", "true"))
            .and(query_param("page_size", "100"))
            .and(header("Authorization", format!("Bearer {TOKEN}").as_str()))
            .respond_with(json(APPS))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/outposts/instances/"))
            .and(header("Authorization", format!("Bearer {TOKEN}").as_str()))
            .respond_with(json(OUTPOSTS))
            .mount(server)
            .await;
        let h = |id: &str| {
            format!("/api/v3/outposts/instances/aaaaaaaa-0000-4000-8000-00000000000{id}/health/")
        };
        Mock::given(method("GET"))
            .and(path(h("1")))
            .respond_with(json(&format!("[{}]", health("2026.8.1", false))))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path(h("2")))
            .respond_with(json(&format!("[{}]", health("2026.2.0", true))))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path(h("3")))
            .respond_with(json("[]"))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn lists_applications_and_outposts() {
        let (server, p) = instance(true, "").await;
        mock(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "app/immich",
                "app/ldap",
                "app/bad",
                "outpost/aaaaaaaa-0000-4000-8000-000000000001",
                "outpost/aaaaaaaa-0000-4000-8000-000000000002",
                "outpost/aaaaaaaa-0000-4000-8000-000000000003",
                "outpost/aaaaaaaa-0000-4000-8000-000000000004"
            ]
        );
        let immich = &items[0];
        assert_eq!(
            immich.subtitle.as_deref(),
            Some("https://photos.example.internal · Media · Photos")
        );
        let actions: Vec<_> = immich.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(actions, ["open", "open-admin", "copy-url"]);
        assert!(
            immich.actions.iter().all(|a| a.risk == Risk::Safe),
            "read-only"
        );
        assert!(matches!(
            &immich.actions[0].kind,
            ActionKind::Open { target } if target == "https://photos.example.internal/"
        ));
        assert!(matches!(
            &immich.actions[1].kind,
            ActionKind::Open { target } if *target == format!("{}/if/admin/#/core/applications/immich", server.uri())
        ));
        assert!(immich.keywords.contains(&"Media".to_owned()));
        // Without an http(s) launch address: only the admin interface.
        for i in [&items[1], &items[2]] {
            let actions: Vec<_> = i.actions.iter().map(|a| a.id.as_str()).collect();
            assert_eq!(actions, ["open-admin"], "{}", i.title);
        }
        let outpost = &items[4];
        assert_eq!(
            outpost.subtitle.as_deref(),
            Some("Outpost · ldap · 1 Provider")
        );
        assert!(outpost.badges.is_empty(), "no poll yet");
        assert!(matches!(
            &outpost.actions[0].kind,
            ActionKind::Open { target } if *target == format!("{}/if/admin/#/outpost/outposts", server.uri())
        ));
        // The badges of the last poll.
        let _ = p.0.poll().await.unwrap();
        p.0.cache.invalidate();
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items[3].badges, [Badge::new("verbunden", Tone::Ok)]);
        assert_eq!(items[4].badges, [Badge::new("veraltet", Tone::Warning)]);
        assert_eq!(
            items[5].badges,
            [Badge::new("nicht verbunden", Tone::Error)]
        );
        assert!(items[6].badges.is_empty());
        assert_eq!(p.info().keyword.as_deref(), Some("auth"));
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn status_reports_the_health_of_serving_outposts() {
        let (server, p) = instance(false, "").await;
        mock(&server).await;
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "outpost/aaaaaaaa-0000-4000-8000-000000000001",
                "outpost/aaaaaaaa-0000-4000-8000-000000000002",
                "outpost/aaaaaaaa-0000-4000-8000-000000000003"
            ],
            "the outpost without providers is left out"
        );
        assert_eq!(checks[0].health, Health::Ok);
        assert_eq!(
            checks[0].detail.as_deref(),
            Some("1 instance connected · 2026.8.1")
        );
        assert_eq!(checks[1].health, Health::Degraded);
        assert_eq!(
            checks[1].detail.as_deref(),
            Some("outdated: 2026.2.0 (expected 2026.8.1)")
        );
        assert_eq!(checks[2].health, Health::Down);
        assert_eq!(checks[2].detail.as_deref(), Some("not connected"));
        assert_eq!(
            checks[2].url.as_deref(),
            Some(format!("{}/if/admin/#/outpost/outposts", server.uri()).as_str())
        );
    }

    #[tokio::test]
    async fn pages_are_followed() {
        let (server, p) = instance(false, "").await;
        Mock::given(method("GET"))
            .and(path("/api/v3/core/applications/"))
            .and(query_param("page", "1"))
            .respond_with(json(
                r#"{"pagination":{"next":2},"results":[{"name":"A","slug":"a"}]}"#,
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/core/applications/"))
            .and(query_param("page", "2"))
            .respond_with(json(
                r#"{"pagination":{"next":0},"results":[{"name":"B","slug":"b"}]}"#,
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/outposts/instances/"))
            .respond_with(json(r#"{"pagination":{"next":0},"results":[]}"#))
            .mount(&server)
            .await;
        let ids: Vec<String> = p
            .search(&q(""))
            .await
            .unwrap()
            .into_iter()
            .map(|i| i.id)
            .collect();
        assert_eq!(ids, ["app/a", "app/b"]);
    }

    #[tokio::test]
    async fn an_unreadable_list_is_a_check_and_the_rest_stays() {
        let (server, p) = instance(false, "").await;
        Mock::given(method("GET"))
            .and(path("/api/v3/core/applications/"))
            .respond_with(json(APPS))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/outposts/instances/"))
            .respond_with(ResponseTemplate::new(403).set_body_string(
                r#"{"detail":"You do not have permission to perform this action."}"#,
            ))
            .mount(&server)
            .await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 3);
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].id, "list/outposts");
        assert_eq!(checks[0].health, Health::Unknown);
        assert!(checks[0].detail.as_deref().unwrap().contains("permission"));
        // A health request that fails is that outpost's check.
        server.reset().await;
        mock(&server).await;
        Mock::given(method("GET"))
            .and(path(
                "/api/v3/outposts/instances/aaaaaaaa-0000-4000-8000-000000000001/health/",
            ))
            .respond_with(ResponseTemplate::new(500))
            .with_priority(1)
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks[0].health, Health::Unknown);
        assert!(
            checks[0]
                .detail
                .as_deref()
                .unwrap()
                .starts_with("health not readable: ")
        );
    }

    #[tokio::test]
    async fn rejected_tokens_and_errors_never_show_the_secret() {
        // A new instance each: a rejected token is not sent again at once.
        for status in [401, 403, 429, 500] {
            let (server, p) = instance(false, "").await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(status)
                        .set_body_string(format!(r#"{{"detail":"Token invalid: {TOKEN}"}}"#)),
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
    async fn search_keeps_the_last_list_and_a_slow_server_is_unavailable() {
        let (server, p) = instance(false, "").await;
        mock(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 7);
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
            .respond_with(json(APPS).set_delay(Duration::from_secs(5)))
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable, "{e}");
    }

    #[tokio::test]
    async fn a_missing_token_asks_nothing() {
        let server = MockServer::start().await;
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let toml = format!(
            "[[integrations.authentik]]\nname = \"auth\"\nurl = \"{}\"\ntoken = \"credman:scry/none\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .authentik
            .remove(0);
        let p = AuthentikProvider(Authentik::new(cfg, ctx).unwrap());
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(p.0.poll().await.is_err());
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    /// A rejected token (authentik says so with 403 "Token invalid/expired") goes out once for several searches and polls, not again on every one
    /// (P5v2-M2); after the wait, or with a new value in the Credential Manager, it is tried
    /// again.
    #[tokio::test]
    async fn a_rejected_token_is_sent_once_until_the_wait_ends_or_it_changes() {
        let (server, p) = instance(false, "").await;
        Mock::given(wiremock::matchers::any())
            .respond_with(
                ResponseTemplate::new(403)
                    .set_body_raw(r#"{"detail":"Token invalid/expired"}"#, "application/json"),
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
        assert!((1..=2).contains(&first), "{first} requests in one attempt");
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
            .write(
                "scry/authentik",
                &SecretString::new("authentik-token-0003"),
                None,
            )
            .unwrap();
        assert!(p.search(&q("")).await.is_err());
        assert!(server.received_requests().await.unwrap().len() > second);
    }
}
