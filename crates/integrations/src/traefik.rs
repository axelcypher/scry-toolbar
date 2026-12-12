//! Traefik: the HTTP routers of an instance as a catalogue of services, through its API.
//!
//! `GET /api/http/routers` and `/api/http/services` list what Traefik serves (page by page, 100
//! each, following `X-Next-Page`), with HTTP basic authentication when the API sits behind it.
//! Routers of Traefik itself (`@internal`) are left out, and with `entry_points` only the
//! routers of those entry points are listed. A router's web address comes from its rule: each
//! plain `Host(…)` with a literal host name (no `HostRegexp`, no wildcards), `https://` when the
//! router has TLS, else `http://`; a rule with any negation (`!Host(…)`, `!(…)`) gives no
//! address. Results open that address (a router on plain HTTP is left out when a TLS router
//! serves the same host: it is usually the redirect) and the router in Traefik's dashboard, and
//! copy the address and the rule. Nothing is changed.
//!
//! The routers complement the bookmarks of `[[integrations.services]]`: a router whose address
//! has the host of a bookmark is not listed (the bookmark is the result for that application),
//! and routers get no HTTP or TLS check of their own; an application that should be checked is
//! added as a service.
//!
//! Status: one check for the routers (how many are enabled), one per router Traefik could not
//! set up (`disabled`: down; `warning`: degraded; with Traefik's errors), and one per service
//! whose health check fails for some (degraded) or all (down) of its servers. A list (routers
//! or services) that cannot be read once keeps what it held last time (for up to ten times the
//! cache time, see [`common::stale_limit`]; marked stale in the search) and is a check of its
//! own. A password Traefik rejects (401) is not sent again on every search ([`SignInGuard`]):
//! CrowdSec or fail2ban in front of Traefik would block the computer's address. Without user
//! name and password a 401 waits just as long.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use scry_common::redact;
use scry_config::integrations::TraefikConfig;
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
use url::Url;

use crate::common::{self, AnsweredParts, Cache, Credential, Ctx, Kind, SignInGuard};

pub const KIND: Kind = Kind {
    key: "traefik",
    label: "Traefik",
    keyword: "traefik",
    icon: "route",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(60),
    inventory_ttl: Duration::from_secs(30),
    actions: false,
};

/// Entries per page.
pub const PER_PAGE: usize = 100;
/// Most pages read per list.
pub const MAX_PAGES: usize = 20;
/// Longest error text kept in a check.
const MAX_ERROR_CHARS: usize = 300;

// --- The API's shapes (only the fields Scry reads) ---

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawRouter {
    name: String,
    rule: Option<String>,
    service: Option<String>,
    #[serde(deserialize_with = "common::nullable")]
    entry_points: Vec<String>,
    #[serde(deserialize_with = "common::nullable")]
    middlewares: Vec<String>,
    /// Present (an object, possibly empty) when the router terminates TLS.
    tls: Option<Value>,
    /// `enabled`, `disabled` or `warning`.
    status: Option<String>,
    provider: Option<String>,
    #[serde(deserialize_with = "common::nullable")]
    error: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawService {
    name: String,
    status: Option<String>,
    provider: Option<String>,
    /// Server address → `UP` or `DOWN` (only with a health check).
    #[serde(deserialize_with = "common::nullable")]
    server_status: BTreeMap<String, String>,
    #[serde(deserialize_with = "common::nullable")]
    error: Vec<String>,
    #[serde(deserialize_with = "common::nullable")]
    used_by: Vec<String>,
}

/// A router.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Router {
    /// `name@provider`.
    pub name: String,
    pub rule: Option<String>,
    pub service: Option<String>,
    pub entry_points: Vec<String>,
    pub middlewares: Vec<String>,
    pub tls: bool,
    pub status: String,
    pub provider: Option<String>,
    pub errors: Vec<String>,
    /// The literal host names of its rule.
    pub hosts: Vec<String>,
}

impl Router {
    fn from_raw(r: RawRouter) -> Option<Self> {
        let name = r.name.trim().to_owned();
        if name.is_empty() {
            return None;
        }
        let provider = common::present(r.provider.as_deref())
            .map(str::to_owned)
            .or_else(|| name.split_once('@').map(|(_, p)| p.to_owned()));
        Some(Self {
            hosts: r.rule.as_deref().map(rule_hosts).unwrap_or_default(),
            name,
            rule: common::present(r.rule.as_deref()).map(str::to_owned),
            service: common::present(r.service.as_deref()).map(str::to_owned),
            entry_points: r.entry_points,
            middlewares: r.middlewares,
            tls: r.tls.is_some_and(|t| !t.is_null()),
            status: common::present(r.status.as_deref())
                .unwrap_or("enabled")
                .to_ascii_lowercase(),
            provider,
            errors: r.error,
        })
    }

    /// The name without `@provider`.
    pub fn short_name(&self) -> &str {
        self.name.split_once('@').map_or(&self.name, |(n, _)| n)
    }

    fn internal(&self) -> bool {
        self.provider.as_deref() == Some("internal")
    }

    /// The web address of its first host (http(s) only, checked).
    pub fn address(&self) -> Option<String> {
        let host = self.hosts.first()?;
        let scheme = if self.tls { "https" } else { "http" };
        let url = Url::parse(&format!("{scheme}://{host}/")).ok()?;
        (matches!(url.scheme(), "http" | "https") && url.host_str() == Some(host.as_str()))
            .then(|| url.to_string())
    }

    /// Down when Traefik could not set it up, degraded with a warning.
    pub fn health(&self) -> Health {
        match self.status.as_str() {
            "enabled" => Health::Ok,
            "warning" => Health::Degraded,
            "disabled" => Health::Down,
            _ => Health::Unknown,
        }
    }
}

/// A service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub status: String,
    pub provider: Option<String>,
    pub servers: BTreeMap<String, String>,
    pub errors: Vec<String>,
    pub used_by: Vec<String>,
}

impl Service {
    fn from_raw(s: RawService) -> Option<Self> {
        let name = s.name.trim().to_owned();
        if name.is_empty() {
            return None;
        }
        let provider = common::present(s.provider.as_deref())
            .map(str::to_owned)
            .or_else(|| name.split_once('@').map(|(_, p)| p.to_owned()));
        Some(Self {
            name,
            status: common::present(s.status.as_deref())
                .unwrap_or("enabled")
                .to_ascii_lowercase(),
            provider,
            servers: s.server_status,
            errors: s.error,
            used_by: s.used_by,
        })
    }

    /// The health and why: Traefik's state first, then its servers' health checks.
    pub fn health(&self, ctx: &Ctx) -> (Health, Option<String>) {
        let errors = (!self.errors.is_empty())
            .then(|| redact::truncate(&self.errors.join("; "), MAX_ERROR_CHARS));
        match self.status.as_str() {
            "disabled" => return (Health::Down, errors),
            "warning" => return (Health::Degraded, errors),
            _ => {}
        }
        let down = self
            .servers
            .values()
            .filter(|s| s.eq_ignore_ascii_case("down"))
            .count();
        let total = self.servers.len();
        if down == 0 {
            return (Health::Ok, None);
        }
        let text = if ctx.german {
            format!("{down} von {total} Servern nicht erreichbar")
        } else {
            format!("{down} of {total} servers down")
        };
        let health = if down == total {
            Health::Down
        } else {
            Health::Degraded
        };
        (health, Some(text))
    }
}

/// Whether a rule negates anything (`!` outside its quoted arguments): `!Host(…)`, `!(…)`.
fn negates(rule: &str) -> bool {
    let mut quote: Option<char> = None;
    for c in rule.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '`' | '"') => quote = Some(c),
            (None, '!') => return true,
            (None, _) => {}
        }
    }
    false
}

/// The literal host names of a rule: the arguments of each `Host(…)` (Traefik v2 allows
/// several) that are plain DNS names. `HostRegexp`, `HostSNI` and names with wildcards or
/// placeholders are skipped, and a rule that negates anything (`!Host(…)`, `!(Host(…) || …)`)
/// gives none: which hosts it serves cannot be told from the rule alone.
pub fn rule_hosts(rule: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if negates(rule) {
        return out;
    }
    let lower = rule.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut from = 0;
    while let Some(pos) = lower[from..].find("host(") {
        let start = from + pos;
        from = start + 5;
        // A word of its own (not `XHost(`), not negated (`!Host(`, `! Host(`).
        let joined = start
            .checked_sub(1)
            .is_some_and(|i| bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_');
        let negated = lower[..start].trim_end().ends_with('!');
        if joined || negated {
            continue;
        }
        let Some(end) = rule[from..].find(')') else {
            break;
        };
        for arg in rule[from..from + end].split(',') {
            let arg = arg.trim();
            let host = arg
                .strip_prefix('`')
                .and_then(|a| a.strip_suffix('`'))
                .or_else(|| arg.strip_prefix('"').and_then(|a| a.strip_suffix('"')));
            if let Some(h) = host.map(str::to_ascii_lowercase)
                && plain_host(&h)
                && !out.contains(&h)
            {
                out.push(h);
            }
        }
        from += end;
    }
    out
}

/// A DNS name of letters, digits, `-` and `.`, with labels that do not start or end with `-`.
fn plain_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && !label.starts_with('-')
                && !label.ends_with('-')
        })
}

/// The part of an [`Inventory`] with the routers.
const ROUTER_LIST: &str = "routers";
/// The part of an [`Inventory`] with the services.
const SERVICE_LIST: &str = "services";

/// The routers and services of an instance.
#[derive(Debug, Default)]
pub struct Inventory {
    pub routers: Vec<Router>,
    pub services: Vec<Service>,
    /// Lists that could not be read this time (`routers`, `services`), with the reason.
    pub failed: Vec<(&'static str, String)>,
    /// When each list last answered, and which ones are taken over.
    pub parts: AnsweredParts,
}

impl Inventory {
    /// Takes the lists that could not be read from `previous` while their last real answer is
    /// younger than `limit`.
    fn carry_over(&mut self, previous: &Inventory, limit: Duration) {
        for (list, _) in &self.failed {
            if !self.parts.carry(&previous.parts, list, limit) {
                continue;
            }
            match *list {
                ROUTER_LIST => self.routers = previous.routers.clone(),
                SERVICE_LIST => self.services = previous.services.clone(),
                _ => {}
            }
        }
    }
}

/// What [`SignInGuard`] remembers for the authentication sent: the `Authorization` value, or
/// nothing (an empty value) when the API is asked without one.
fn guarded(auth: Option<&SecretString>) -> SecretString {
    auth.cloned()
        .unwrap_or_else(|| SecretString::new(String::new()))
}

/// A Traefik instance: search provider and status source.
pub struct Traefik {
    cfg: TraefikConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Inventory>,
    /// Hosts of the bookmarks in `[[integrations.services]]` (lower case): routers with such
    /// an address are not listed.
    bookmarks: Vec<String>,
    /// A password Traefik rejected: not sent again on every search and poll.
    guard: SignInGuard,
}

impl std::fmt::Debug for Traefik {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Traefik")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Traefik {
    pub fn new(cfg: TraefikConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        Self::with_bookmarks(cfg, ctx, &[])
    }

    /// Like [`Traefik::new`]; routers whose address has the host of one of `bookmarks` (the
    /// addresses of `[[integrations.services]]`) are not listed, so an application is found
    /// once.
    pub fn with_bookmarks(
        cfg: TraefikConfig,
        ctx: Ctx,
        bookmarks: &[Url],
    ) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        let mut hosts: Vec<String> = bookmarks
            .iter()
            .filter_map(|u| u.host_str().map(str::to_ascii_lowercase))
            .collect();
        hosts.sort();
        hosts.dedup();
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            bookmarks: hosts,
            guard: SignInGuard::new(Credential::Password),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// The `Authorization` value for HTTP Basic, when user name and password are configured.
    /// `Err` with the remembered rejection while Traefik's last refusal is recent (see
    /// [`SignInGuard`]).
    async fn authorization(&self) -> Result<Option<SecretString>, ProviderError> {
        let auth = match (&self.cfg.username, &self.cfg.password) {
            (Some(user), Some(password)) => {
                let password = self
                    .ctx
                    .credential(&self.cfg, "password", Some(password))
                    .await?;
                // The bare password is removed from errors too, not only the encoded header.
                self.http.set_secret("traefik-password", password.expose());
                Some(common::basic_auth(user, password.expose()))
            }
            _ => None,
        };
        self.guard.check(&guarded(auth.as_ref()), &self.ctx)?;
        Ok(auth)
    }

    fn request(
        &self,
        http: &Http,
        url: Url,
        auth: Option<&SecretString>,
    ) -> Result<RequestBuilder, NetError> {
        let req = http
            .request_url(Method::GET, url)
            .header(header::ACCEPT, "application/json");
        match auth {
            Some(a) => http.secret_header(req, "Authorization", a.expose()),
            None => Ok(req),
        }
    }

    /// Every page of a list (`X-Next-Page` names the next one; Traefik sends 1 after the last).
    async fn list<T: DeserializeOwned>(
        &self,
        http: &Http,
        path: &str,
        auth: Option<&SecretString>,
    ) -> Result<Vec<T>, NetError> {
        let mut out = Vec::new();
        let mut page = 1;
        for _ in 0..MAX_PAGES {
            let mut url = http.url(path)?;
            url.query_pairs_mut()
                .append_pair("per_page", &PER_PAGE.to_string())
                .append_pair("page", &page.to_string());
            let response = self.guard.note(
                &guarded(auth),
                http.send(self.request(http, url, auth)?).await,
            )?;
            let next = response
                .headers()
                .get("x-next-page")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<usize>().ok());
            let (bytes, at) = http.read_body(response).await?;
            out.extend(http.decode::<Vec<T>>(&bytes, &at)?);
            match next {
                Some(n) if n > page => page = n,
                _ => break,
            }
        }
        Ok(out)
    }

    /// The configured entry points without empty names.
    fn wanted(&self) -> Vec<&str> {
        self.cfg
            .entry_points
            .iter()
            .map(|e| e.trim())
            .filter(|e| !e.is_empty())
            .collect()
    }

    /// Whether a router is listed: not Traefik's own, on a configured entry point.
    fn listed(&self, r: &Router) -> bool {
        let wanted = self.wanted();
        !r.internal()
            && (wanted.is_empty() || r.entry_points.iter().any(|e| wanted.contains(&e.as_str())))
    }

    /// The routers and services (cached).
    pub async fn inventory(&self) -> Result<Arc<Inventory>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    async fn fetch(&self, http: &Http) -> Result<Inventory, ProviderError> {
        let auth = self.authorization().await?;
        let auth = auth.as_ref();
        let (routers, services) = tokio::join!(
            self.list::<RawRouter>(http, "api/http/routers", auth),
            self.list::<RawService>(http, "api/http/services", auth),
        );
        // A rejected password is no gap of one list.
        for r in [routers.as_ref().err(), services.as_ref().err()] {
            if let Some(e) = r.filter(|e| self.guard.rejects(e)) {
                return Err(common::rejection(e));
            }
        }
        let mut inv = Inventory::default();
        match routers {
            Ok(list) => {
                inv.parts.answered(ROUTER_LIST);
                inv.routers = list
                    .into_iter()
                    .filter_map(Router::from_raw)
                    .filter(|r| self.listed(r))
                    .collect();
            }
            // Neither list: Traefik is unreachable (or the password rejected).
            Err(e) if services.is_err() => return Err(e.into()),
            Err(e) => {
                tracing::debug!(error = %e, "Traefik routers not readable; the last answer is kept");
                inv.failed.push((ROUTER_LIST, e.to_string()));
            }
        }
        if let Some(previous) = self.cache.last()
            && inv.failed.iter().any(|(l, _)| *l == ROUTER_LIST)
        {
            // The services are filtered by their routers: take those over first.
            inv.carry_over(&previous, self.cache.max_age());
        }
        match services {
            Ok(list) => {
                inv.parts.answered(SERVICE_LIST);
                inv.services = list
                    .into_iter()
                    .filter_map(Service::from_raw)
                    .filter(|s| {
                        s.provider.as_deref() != Some("internal")
                            && (self.wanted().is_empty()
                                || s.used_by
                                    .iter()
                                    .any(|u| inv.routers.iter().any(|r| &r.name == u)))
                    })
                    .collect();
            }
            Err(e) => {
                tracing::debug!(error = %e, "Traefik services not readable; the last answer is kept");
                inv.failed.push((SERVICE_LIST, e.to_string()));
                if let Some(previous) = self.cache.last()
                    && inv
                        .parts
                        .carry(&previous.parts, SERVICE_LIST, self.cache.max_age())
                {
                    inv.services = previous.services.clone();
                }
            }
        }
        Ok(inv)
    }

    /// The router in the dashboard (`<url>/dashboard/#/http/routers/<name>`).
    fn dashboard_url(&self, kind: &str, name: &str) -> String {
        match self.http.url("dashboard/") {
            Ok(mut u) => {
                u.set_fragment(Some(&format!("/http/{kind}/{name}")));
                u.to_string()
            }
            Err(_) => self.cfg.url.to_string(),
        }
    }

    /// Whether a TLS router serves the same host as this plain one (the plain one is then
    /// usually the redirect to HTTPS).
    fn shadowed(inv: &Inventory, r: &Router) -> bool {
        !r.tls
            && r.hosts.first().is_some_and(|h| {
                inv.routers
                    .iter()
                    .any(|o| o.tls && o.hosts.first() == Some(h))
            })
    }

    fn item(&self, r: &Router) -> Item {
        let ctx = &self.ctx;
        let address = r.address();
        let mut parts: Vec<String> = Vec::new();
        if let Some(a) = &address {
            parts.push(a.trim_end_matches('/').to_owned());
        }
        if !r.entry_points.is_empty() {
            parts.push(r.entry_points.join(", "));
        }
        if let Some(p) = &r.provider {
            parts.push(p.clone());
        }
        let mut item = Item::new(format!("router/{}", r.name), r.short_name().to_owned())
            .icon(Icon::Builtin(KIND.icon.to_owned()));
        if !parts.is_empty() {
            item = item.subtitle(parts.join(" · "));
        }
        match r.health() {
            Health::Ok => {}
            Health::Degraded => {
                item = item.badge(Badge::new(ctx.tr("Warnung", "warning"), Tone::Warning))
            }
            Health::Down => {
                item = item.badge(Badge::new(ctx.tr("deaktiviert", "disabled"), Tone::Error));
            }
            Health::Unknown => item = item.badge(Badge::new(r.status.clone(), Tone::Neutral)),
        }
        if let Some(a) = &address {
            item = item.action(Action::new(
                "open",
                ctx.tr("Öffnen", "Open"),
                Risk::Safe,
                ActionKind::Open { target: a.clone() },
            ));
        }
        item = item.action(Action::new(
            "open-dashboard",
            ctx.tr(
                "Im Traefik-Dashboard öffnen",
                "Open in the Traefik dashboard",
            ),
            Risk::Safe,
            ActionKind::Open {
                target: self.dashboard_url("routers", &r.name),
            },
        ));
        if let Some(a) = &address {
            item = item.action(Action::copy(
                "copy-url",
                ctx.tr("Adresse kopieren", "Copy address"),
                a.clone(),
            ));
        }
        if let Some(rule) = &r.rule {
            item = item.action(Action::copy(
                "copy-rule",
                ctx.tr("Regel kopieren", "Copy rule"),
                rule.clone(),
            ));
        }
        for k in r
            .hosts
            .iter()
            .chain(r.service.iter())
            .chain(r.provider.iter())
        {
            item = item.keyword(k.clone());
        }
        item = item.keyword(r.name.clone());
        let mut rows = vec![("Router".to_owned(), r.name.clone())];
        let mut row = |key: &str, value: Option<String>| {
            if let Some(v) = value.filter(|v| !v.is_empty()) {
                rows.push((key.to_owned(), v));
            }
        };
        row(ctx.tr("Adresse", "Address"), address.clone());
        row(ctx.tr("Regel", "Rule"), r.rule.clone());
        row("Service", r.service.clone());
        row("Entrypoints", Some(r.entry_points.join(", ")));
        row("Middlewares", Some(r.middlewares.join(", ")));
        let tls = if r.tls {
            ctx.tr("ja", "yes")
        } else {
            ctx.tr("nein", "no")
        };
        row("TLS", Some(tls.to_owned()));
        row("Provider", r.provider.clone());
        row("Status", Some(r.status.clone()));
        row(
            ctx.tr("Fehler", "Errors"),
            Some(redact::truncate(&r.errors.join("; "), MAX_ERROR_CHARS)),
        );
        item.preview(Preview::Table(rows))
    }

    /// Whether a bookmark of `[[integrations.services]]` has the host of the router's address
    /// (the bookmark is then the result for that application).
    fn bookmarked(&self, r: &Router) -> bool {
        r.address().is_some()
            && r.hosts
                .first()
                .is_some_and(|h| self.bookmarks.iter().any(|b| b == h))
    }

    fn title(&self) -> String {
        common::display_name(&KIND, &self.cfg.name)
    }
}

/// The search provider of a Traefik instance.
#[derive(Debug, Clone)]
pub struct TraefikProvider(pub Arc<Traefik>);

#[async_trait]
impl Provider for TraefikProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let t = &self.0;
        let inv = t.inventory().await?;
        // Routers taken over from an earlier answer are stale.
        let carried = inv.parts.is_carried(ROUTER_LIST);
        let items = inv
            .routers
            .iter()
            .filter(|r| !Traefik::shadowed(&inv, r) && !t.bookmarked(r))
            .map(|r| common::mark_stale_one(t.item(r), carried, &t.ctx))
            .collect();
        Ok(common::mark_stale(items, t.cache.stale(), &t.ctx))
    }
}

#[async_trait]
impl StatusSource for Traefik {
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
        let enabled = inv
            .routers
            .iter()
            .filter(|r| r.health() == Health::Ok)
            .count();
        let summary = if ctx.german {
            format!("{enabled} von {} aktiv", inv.routers.len())
        } else {
            format!("{enabled} of {} enabled", inv.routers.len())
        };
        let mut out = vec![
            Check::new("routers", "Router", Health::Ok)
                .detail(summary)
                .url(
                    self.dashboard_url("routers", "")
                        .trim_end_matches('/')
                        .to_owned(),
                ),
        ];
        for r in &inv.routers {
            let health = r.health();
            if health == Health::Ok {
                continue;
            }
            let detail = if r.errors.is_empty() {
                r.status.clone()
            } else {
                format!(
                    "{}: {}",
                    r.status,
                    redact::truncate(&r.errors.join("; "), MAX_ERROR_CHARS)
                )
            };
            out.push(
                Check::new(format!("router/{}", r.name), r.name.clone(), health)
                    .detail(detail)
                    .url(self.dashboard_url("routers", &r.name)),
            );
        }
        for (list, e) in &inv.failed {
            let title = if *list == ROUTER_LIST {
                "Router"
            } else {
                "Services"
            };
            out.push(
                Check::new(format!("list/{list}"), title, Health::Unknown)
                    .detail(format!("{}: {e}", ctx.tr("nicht lesbar", "not readable"))),
            );
        }
        for s in &inv.services {
            let (health, detail) = s.health(ctx);
            if health == Health::Ok {
                continue;
            }
            let mut c = Check::new(format!("service/{}", s.name), s.name.clone(), health)
                .url(self.dashboard_url("services", &s.name));
            if let Some(d) = detail {
                c = c.detail(d);
            }
            out.push(c);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const ROUTERS: &str = r#"[
        {"entryPoints":["websecure"],"middlewares":["auth@file"],"service":"immich","rule":"Host(`photos.example.internal`)",
         "tls":{"certResolver":"le"},"status":"enabled","using":["websecure"],"name":"immich@docker","provider":"docker"},
        {"entryPoints":["web"],"middlewares":["redirect@file"],"service":"immich","rule":"Host(`photos.example.internal`)",
         "status":"enabled","using":["web"],"name":"immich-http@docker","provider":"docker"},
        {"entryPoints":["web"],"service":"wiki","rule":"Host(`wiki.example.internal`) && PathPrefix(`/docs`)",
         "status":"enabled","name":"wiki@file","provider":"file"},
        {"entryPoints":["websecure"],"service":"grafana","rule":"Host(`grafana.example.internal`, `metrics.example.internal`)",
         "tls":{},"status":"warning","error":["middleware \"auth@file\" does not exist"],"name":"grafana@docker","provider":"docker"},
        {"entryPoints":["websecure"],"service":"api","rule":"HostRegexp(`{sub:[a-z]+}.example.internal`)",
         "tls":{},"status":"disabled","error":["the service \"api@docker\" does not exist"],"name":"api@docker","provider":"docker"},
        {"entryPoints":["web"],"service":"noop@internal","rule":"HostRegexp(`^.+$`)","status":"enabled",
         "name":"web-to-websecure@internal","provider":"internal"},
        {"entryPoints":["websecure"],"service":"api@internal","rule":"Host(`traefik.example.internal`)","tls":{},
         "status":"enabled","name":"dashboard@file","provider":"file"}
    ]"#;

    const SERVICES: &str = r#"[
        {"loadBalancer":{"servers":[{"url":"http://10.0.0.5:2283"}]},"status":"enabled","usedBy":["immich@docker","immich-http@docker"],
         "serverStatus":{"http://10.0.0.5:2283":"UP"},"name":"immich@docker","provider":"docker","type":"loadbalancer"},
        {"loadBalancer":{},"status":"enabled","usedBy":["grafana@docker"],
         "serverStatus":{"http://10.0.0.6:3000":"DOWN","http://10.0.0.7:3000":"UP"},"name":"grafana@docker","provider":"docker"},
        {"status":"enabled","usedBy":["wiki@file"],"serverStatus":{"http://10.0.0.8:80":"DOWN"},"name":"wiki@file","provider":"file"},
        {"status":"enabled","usedBy":["dashboard@file"],"name":"api@internal","provider":"internal"}
    ]"#;

    async fn instance(german: bool, extra: &str) -> (MockServer, TraefikProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/traefik", &SecretString::new("traefik-pw-0042"), None)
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
            "[[integrations.traefik]]\nname = \"edge\"\nurl = \"{}\"\n{timeout}{extra}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .traefik
            .remove(0);
        (server, TraefikProvider(Traefik::new(cfg, ctx).unwrap()))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("traefik {text}"),
            text: text.into(),
            keyword: Some("traefik".into()),
            generation: 1,
        }
    }

    fn json(body: &str) -> ResponseTemplate {
        ResponseTemplate::new(200)
            .set_body_raw(body.to_owned(), "application/json")
            .insert_header("x-next-page", "1")
    }

    async fn mock(server: &MockServer) {
        Mock::given(method("GET"))
            .and(path("/api/http/routers"))
            .and(query_param("per_page", "100"))
            .respond_with(json(ROUTERS))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/http/services"))
            .respond_with(json(SERVICES))
            .mount(server)
            .await;
    }

    #[test]
    fn hosts_come_only_from_plain_host_rules() {
        assert_eq!(
            rule_hosts("Host(`a.example.internal`)"),
            ["a.example.internal"]
        );
        assert_eq!(
            rule_hosts("Host(`A.example.internal`) && PathPrefix(`/x`)"),
            ["a.example.internal"]
        );
        assert_eq!(
            rule_hosts(
                "Host(`a.example.internal`, \"b.example.internal\") || Host(`a.example.internal`)"
            ),
            ["a.example.internal", "b.example.internal"]
        );
        assert_eq!(
            rule_hosts("(Host(`a.example.internal`) || Host(`c.example.internal`))"),
            ["a.example.internal", "c.example.internal"]
        );
        assert_eq!(
            rule_hosts("host(`lower.example.internal`)"),
            ["lower.example.internal"]
        );
        for none in [
            "HostRegexp(`{sub:[a-z]+}.example.internal`)",
            "HostRegexp(`^.+\\.example\\.internal$`)",
            "Host(`*.example.internal`)",
            "Host(`{name}.example.internal`)",
            "!Host(`a.example.internal`)",
            "! Host(`a.example.internal`)",
            "!(Host(`a.example.internal`))",
            "!(Host(`a.example.internal`) || Host(`b.example.internal`))",
            "Host(`a.example.internal`) && !PathPrefix(`/admin`)",
            "HostSNI(`*`)",
            "PathPrefix(`/api`)",
            "Host(a.example.internal)",
            "Host(`a.example.internal/evil`)",
            "Host(`a..example.internal`)",
            "Host(`-a.example.internal`)",
            "Host(`javascript:alert(1)`)",
            "Host(`a.example.internal`",
            "",
        ] {
            assert!(rule_hosts(none).is_empty(), "{none}");
        }
    }

    #[tokio::test]
    async fn routers_are_a_catalogue_of_addresses() {
        let (server, p) = instance(true, "").await;
        mock(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "router/immich@docker",
                "router/wiki@file",
                "router/grafana@docker",
                "router/api@docker",
                "router/dashboard@file"
            ],
            "the redirect and Traefik's own routers are left out"
        );
        let immich = &items[0];
        assert_eq!(immich.title, "immich");
        assert_eq!(
            immich.subtitle.as_deref(),
            Some("https://photos.example.internal · websecure · docker")
        );
        let actions: Vec<_> = immich.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(actions, ["open", "open-dashboard", "copy-url", "copy-rule"]);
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
            ActionKind::Open { target } if *target == format!("{}/dashboard/#/http/routers/immich@docker", server.uri())
        ));
        assert!(
            immich
                .keywords
                .contains(&"photos.example.internal".to_owned())
        );
        assert!(
            immich.keywords.contains(&"immich".to_owned()),
            "the service"
        );
        // Plain HTTP without TLS.
        assert!(matches!(
            &items[1].actions[0].kind,
            ActionKind::Open { target } if target == "http://wiki.example.internal/"
        ));
        assert_eq!(items[2].badges[0], Badge::new("Warnung", Tone::Warning));
        // Without a literal host: only the dashboard and the rule.
        let api = &items[3];
        let actions: Vec<_> = api.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(actions, ["open-dashboard", "copy-rule"]);
        assert_eq!(api.badges[0], Badge::new("deaktiviert", Tone::Error));
        // Cached.
        let _ = p.search(&q("immich")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
        assert_eq!(p.info().keyword.as_deref(), Some("traefik"));
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn entry_points_filter_routers_and_their_services() {
        let (server, p) = instance(false, "entry_points = [\"websecure\", \" \"]\n").await;
        mock(&server).await;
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
                "router/immich@docker",
                "router/grafana@docker",
                "router/api@docker",
                "router/dashboard@file"
            ]
        );
        let checks = p.0.poll().await.unwrap();
        assert!(
            !checks.iter().any(|c| c.id == "service/wiki@file"),
            "the wiki is on another entry point"
        );
    }

    #[tokio::test]
    async fn status_reports_broken_routers_and_failing_servers() {
        let (server, p) = instance(false, "").await;
        mock(&server).await;
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "routers",
                "router/grafana@docker",
                "router/api@docker",
                "service/grafana@docker",
                "service/wiki@file"
            ]
        );
        assert_eq!(checks[0].health, Health::Ok);
        assert_eq!(checks[0].detail.as_deref(), Some("4 of 6 enabled"));
        assert_eq!(checks[1].health, Health::Degraded);
        assert_eq!(
            checks[1].detail.as_deref(),
            Some("warning: middleware \"auth@file\" does not exist")
        );
        assert_eq!(checks[2].health, Health::Down);
        assert_eq!(
            checks[2].url.as_deref(),
            Some(format!("{}/dashboard/#/http/routers/api@docker", server.uri()).as_str())
        );
        assert_eq!(checks[3].health, Health::Degraded);
        assert_eq!(checks[3].detail.as_deref(), Some("1 of 2 servers down"));
        assert_eq!(checks[4].health, Health::Down);
        // Every poll asks again.
        let _ = p.0.poll().await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 4);
    }

    #[tokio::test]
    async fn pages_are_followed() {
        let (server, p) = instance(false, "").await;
        let router = |n: usize| {
            format!(
                r#"{{"entryPoints":["websecure"],"rule":"Host(`r{n}.example.internal`)","tls":{{}},"status":"enabled","name":"r{n}@docker","provider":"docker"}}"#
            )
        };
        let first: Vec<String> = (0..100).map(router).collect();
        Mock::given(method("GET"))
            .and(path("/api/http/routers"))
            .and(query_param("page", "1"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(format!("[{}]", first.join(",")), "application/json")
                    .insert_header("x-next-page", "2"),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/http/routers"))
            .and(query_param("page", "2"))
            .respond_with(json(&format!("[{}]", router(100))))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/http/services"))
            .respond_with(json("[]"))
            .mount(&server)
            .await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 101);
    }

    #[tokio::test]
    async fn basic_authentication_is_sent_and_never_shown() {
        let (server, p) = instance(
            false,
            "username = \"admin\"\npassword = \"credman:scry/traefik\"\n",
        )
        .await;
        let expected = common::basic_auth("admin", "traefik-pw-0042");
        Mock::given(method("GET"))
            .and(path("/api/http/routers"))
            .and(header("Authorization", expected.expose()))
            .respond_with(json(ROUTERS))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/http/services"))
            .and(header("Authorization", expected.expose()))
            .respond_with(ResponseTemplate::new(403).set_body_string("denied for traefik-pw-0042"))
            .mount(&server)
            .await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 5);
        // The services cannot be read: a check of their own, the routers are fine.
        let checks = p.0.poll().await.unwrap();
        let services = checks.iter().find(|c| c.id == "list/services").unwrap();
        assert_eq!(services.health, Health::Unknown);
        assert!(
            !services
                .detail
                .as_deref()
                .unwrap()
                .contains("traefik-pw-0042")
        );
        // Rejected credentials.
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(401).set_body_string("bad password traefik-pw-0042"),
            )
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(!e.message.contains("traefik-pw-0042"), "{}", e.message);
    }

    #[tokio::test]
    async fn errors_are_unavailable_and_search_keeps_the_last_list() {
        let (server, p) = instance(false, "").await;
        mock(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 5);
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(502))
            .mount(&server)
            .await;
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        let items = p.search(&q("")).await.unwrap();
        assert!(items[0].badges.iter().any(|b| b.text == "stale"));
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable);

        let (server, p) = instance(false, "timeout = \"1s\"\n").await;
        Mock::given(method("GET"))
            .respond_with(json("[]").set_delay(Duration::from_secs(5)))
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable, "{e}");
    }

    #[test]
    fn a_negation_inside_a_quoted_host_is_no_negation() {
        // `!` is not valid in a host name, but inside quotes it is no operator either.
        assert!(!negates("Host(`a!.example.internal`)"));
        assert!(negates("Host(`a.example.internal`) && !Path(`/x`)"));
    }

    #[tokio::test]
    async fn a_list_that_fails_once_keeps_its_last_answer() {
        let (server, p) = instance(false, "").await;
        mock(&server).await;
        let first = p.0.poll().await.unwrap();
        assert!(first.iter().any(|c| c.id == "service/wiki@file"));
        // The services fail: their failing servers stay, the gap is reported.
        server.reset().await;
        Mock::given(method("GET"))
            .and(path("/api/http/routers"))
            .respond_with(json(ROUTERS))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/http/services"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let second = p.0.poll().await.unwrap();
        assert!(second.iter().any(|c| c.id == "list/services"));
        assert_eq!(
            second
                .iter()
                .find(|c| c.id == "service/wiki@file")
                .map(|c| c.health),
            Some(Health::Down),
            "{second:#?}"
        );
        // The routers fail: they stay (stale in the search), the services are current.
        server.reset().await;
        Mock::given(method("GET"))
            .and(path("/api/http/routers"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/http/services"))
            .respond_with(json(SERVICES))
            .mount(&server)
            .await;
        let third = p.0.poll().await.unwrap();
        assert!(third.iter().any(|c| c.id == "list/routers"));
        assert!(third.iter().any(|c| c.id == "router/api@docker"));
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 5);
        assert!(
            items
                .iter()
                .all(|i| i.badges.iter().any(|b| b.text == "stale"))
        );
    }

    #[tokio::test]
    async fn a_router_with_the_host_of_a_bookmark_is_not_listed_twice() {
        let server = MockServer::start().await;
        mock(&server).await;
        let toml = format!(
            "[[integrations.traefik]]
name = \"edge\"
url = \"{}\"
timeout = \"30s\"
",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .traefik
            .remove(0);
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let bookmark = Url::parse("https://Photos.example.internal/albums").unwrap();
        let p = TraefikProvider(Traefik::with_bookmarks(cfg, ctx, &[bookmark]).unwrap());
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 4);
        assert!(!items.iter().any(|i| i.id == "router/immich@docker"));
        // Its problems are still Traefik's: the status is unchanged.
        assert!(p.0.poll().await.is_ok());
    }

    /// A rejected password goes out once for several searches and polls, not again on every one
    /// (P5v2-M2); after the wait, or with a new value in the Credential Manager, it is tried
    /// again.
    #[tokio::test]
    async fn a_rejected_password_is_sent_once_until_the_wait_ends_or_it_changes() {
        let (server, p) = instance(
            false,
            "username = \"admin\"\npassword = \"credman:scry/traefik\"\n",
        )
        .await;
        Mock::given(wiremock::matchers::any())
            .respond_with(ResponseTemplate::new(401).set_body_string("401 Unauthorized"))
            .mount(&server)
            .await;
        for _ in 0..5 {
            let e = p.search(&q("")).await.unwrap_err();
            assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized, "{e}");
            assert!(p.0.poll().await.is_err());
        }
        let e = p.search(&q("")).await.unwrap_err();
        assert!(e.message.contains("as soon as the password changes"), "{e}");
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
            .write("scry/traefik", &SecretString::new("traefik-pw-0043"), None)
            .unwrap();
        assert!(p.search(&q("")).await.is_err());
        assert!(server.received_requests().await.unwrap().len() > second);
    }
}
