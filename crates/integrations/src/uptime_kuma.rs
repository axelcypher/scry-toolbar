//! Uptime Kuma: the monitors of public status pages and their latest heartbeat.
//!
//! Each configured status page is read through the two JSON endpoints its web page uses:
//! `GET /api/status-page/<slug>` (title and the monitors of its groups) and
//! `GET /api/status-page/heartbeat/<slug>` (the recent heartbeats and the 24-hour uptime of each
//! monitor). Neither needs credentials: only what the page shows publicly is read, and Uptime
//! Kuma's own login is never used. A monitor on several pages is listed once. Results open the
//! status page and, when the page shows it, the monitored address, and copy name and address.
//! Nothing is changed.
//!
//! Status: one check per monitor from its newest heartbeat: down is down, pending (failed, being
//! retried) is degraded, up and maintenance (planned work) are ok, no heartbeat yet is unknown.
//! A page that cannot be read is a check of its own, and its monitors stay as they were last
//! time (for up to ten times the cache time; marked stale in the search), so their confirmed
//! problems do not vanish; only when no page answers is the instance unreachable.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::future::join_all;
use scry_common::redact;
use scry_config::integrations::UptimeKumaConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query,
    Risk, Tone,
};
use scry_net::{Http, Method, NetError, header};
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use url::Url;

use crate::common::{self, AnsweredParts, Cache, Ctx, Kind};
use crate::forge::web_address;

pub const KIND: Kind = Kind {
    key: "uptime_kuma",
    label: "Uptime Kuma",
    keyword: "kuma",
    icon: "pulse",
    timeout: Duration::from_secs(10),
    // Uptime Kuma caches the heartbeats of a status page for a minute.
    poll: Duration::from_secs(60),
    inventory_ttl: Duration::from_secs(30),
    actions: false,
};

/// Longest heartbeat message kept.
const MAX_MESSAGE_CHARS: usize = 200;

// --- The API's shapes (only the fields Scry reads) ---

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPage {
    config: Option<RawPageConfig>,
    #[serde(rename = "publicGroupList", deserialize_with = "common::nullable")]
    groups: Vec<RawGroup>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPageConfig {
    title: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawGroup {
    name: Option<String>,
    #[serde(rename = "monitorList", deserialize_with = "common::nullable")]
    monitors: Vec<RawMonitor>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawMonitor {
    id: Value,
    name: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    /// Only when the page shows the address ("Show clickable link").
    url: Option<String>,
    #[serde(deserialize_with = "common::nullable")]
    tags: Vec<RawTag>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawTag {
    name: Option<String>,
    value: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawBeats {
    /// Monitor id → its recent heartbeats.
    #[serde(rename = "heartbeatList", deserialize_with = "common::nullable")]
    heartbeats: HashMap<String, Option<Vec<RawBeat>>>,
    /// `<id>_24` → the uptime of the last 24 hours (0 to 1).
    #[serde(rename = "uptimeList", deserialize_with = "common::nullable")]
    uptime: HashMap<String, Option<f64>>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
struct RawBeat {
    status: Option<i64>,
    time: Option<String>,
    msg: Option<String>,
    ping: Option<f64>,
}

/// The state of a monitor's newest heartbeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Up,
    Down,
    /// Failed, being retried before it counts as down.
    Pending,
    /// In a planned maintenance window.
    Maintenance,
    /// No heartbeat yet.
    Unknown,
}

impl State {
    /// Uptime Kuma's codes: 0 down, 1 up, 2 pending, 3 maintenance.
    pub fn from_code(code: Option<i64>) -> Self {
        match code {
            Some(0) => Self::Down,
            Some(1) => Self::Up,
            Some(2) => Self::Pending,
            Some(3) => Self::Maintenance,
            _ => Self::Unknown,
        }
    }

    pub fn health(self) -> Health {
        match self {
            Self::Up | Self::Maintenance => Health::Ok,
            Self::Pending => Health::Degraded,
            Self::Down => Health::Down,
            Self::Unknown => Health::Unknown,
        }
    }

    fn text(self, ctx: &Ctx) -> &'static str {
        match self {
            Self::Up => ctx.tr("erreichbar", "up"),
            Self::Down => ctx.tr("ausgefallen", "down"),
            Self::Pending => ctx.tr("ausstehend", "pending"),
            Self::Maintenance => ctx.tr("Wartung", "maintenance"),
            Self::Unknown => ctx.tr("unbekannt", "unknown"),
        }
    }

    fn tone(self) -> Tone {
        match self {
            Self::Up => Tone::Ok,
            Self::Down => Tone::Error,
            Self::Pending => Tone::Warning,
            Self::Maintenance => Tone::Info,
            Self::Unknown => Tone::Neutral,
        }
    }
}

/// A monitor of a status page.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub id: String,
    pub name: String,
    /// The group on the page.
    pub group: Option<String>,
    /// Slug and title of the page it was found on.
    pub page: String,
    pub page_title: Option<String>,
    /// `http`, `ping`, `dns`, …
    pub kind: Option<String>,
    /// The monitored address, when the page shows it (http(s) only).
    pub url: Option<String>,
    pub tags: Vec<String>,
    pub state: State,
    pub message: Option<String>,
    pub ping_ms: Option<f64>,
    /// Uptime of the last 24 hours, 0 to 1.
    pub uptime: Option<f64>,
}

fn id_text(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        _ => None,
    }
}

/// The newest of a monitor's heartbeats (by time; the last one when times are equal or missing).
fn newest(beats: &[RawBeat]) -> Option<&RawBeat> {
    beats
        .iter()
        .enumerate()
        .max_by(|(i, a), (j, b)| a.time.cmp(&b.time).then(i.cmp(j)))
        .map(|(_, b)| b)
}

/// One status page.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub slug: String,
    pub monitors: Vec<Monitor>,
}

/// What the configured status pages show.
#[derive(Debug, Default)]
pub struct Inventory {
    pub monitors: Vec<Monitor>,
    /// Pages that could not be read, with the reason.
    pub failed: Vec<(String, String)>,
    /// When each page (by slug) last answered, and which ones are taken over.
    pub parts: AnsweredParts,
}

impl Inventory {
    /// Takes the monitors of the pages that could not be read from `previous`, while the
    /// page's last real answer is younger than `limit`.
    fn carry_over(&mut self, previous: &Inventory, limit: Duration) {
        for (slug, _) in &self.failed {
            if !self.parts.carry(&previous.parts, slug, limit) {
                continue;
            }
            for m in previous.monitors.iter().filter(|m| &m.page == slug) {
                if !self.monitors.iter().any(|x| x.id == m.id) {
                    self.monitors.push(m.clone());
                }
            }
        }
    }
}

/// An Uptime Kuma instance: search provider and status source.
pub struct UptimeKuma {
    cfg: UptimeKumaConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Inventory>,
}

impl std::fmt::Debug for UptimeKuma {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UptimeKuma")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl UptimeKuma {
    pub fn new(cfg: UptimeKumaConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// `<base>/<segments…>`, each segment percent-encoded.
    fn url(&self, segments: &[&str]) -> Result<Url, NetError> {
        let mut url = self.cfg.url.as_url().clone();
        url.set_query(None);
        url.set_fragment(None);
        url.path_segments_mut()
            .map_err(|()| {
                NetError::Config("the Uptime Kuma address cannot take a path".to_owned())
            })?
            .pop_if_empty()
            .extend(segments);
        Ok(url)
    }

    async fn get<T: DeserializeOwned>(
        &self,
        http: &Http,
        segments: &[&str],
    ) -> Result<T, NetError> {
        let url = self.url(segments)?;
        let req = http
            .request_url(Method::GET, url)
            .header(header::ACCEPT, "application/json");
        http.json(req).await
    }

    /// One status page with the state of its monitors.
    async fn page(&self, http: &Http, slug: &str) -> Result<Page, NetError> {
        let page_path = ["api", "status-page", slug];
        let beats_path = ["api", "status-page", "heartbeat", slug];
        let (page, beats) = tokio::join!(
            self.get::<RawPage>(http, &page_path),
            self.get::<RawBeats>(http, &beats_path),
        );
        let page = page?;
        let beats = beats?;
        let title = page
            .config
            .and_then(|c| common::present(c.title.as_deref()).map(str::to_owned));
        let mut monitors = Vec::new();
        for g in page.groups {
            let group = common::present(g.name.as_deref()).map(str::to_owned);
            for m in g.monitors {
                let Some(id) = id_text(&m.id) else { continue };
                let list = beats
                    .heartbeats
                    .get(&id)
                    .cloned()
                    .flatten()
                    .unwrap_or_default();
                let beat = newest(&list).cloned().unwrap_or_default();
                monitors.push(Monitor {
                    name: common::present(m.name.as_deref())
                        .map_or_else(|| format!("#{id}"), str::to_owned),
                    group: group.clone(),
                    page: slug.to_owned(),
                    page_title: title.clone(),
                    kind: common::present(m.kind.as_deref()).map(str::to_owned),
                    url: m.url.as_deref().and_then(|u| web_address(u, false)),
                    tags: m
                        .tags
                        .into_iter()
                        .filter_map(|t| {
                            let name = common::present(t.name.as_deref())?.to_owned();
                            Some(match common::present(t.value.as_deref()) {
                                Some(v) => format!("{name}:{v}"),
                                None => name,
                            })
                        })
                        .collect(),
                    state: State::from_code(beat.status),
                    message: common::present(beat.msg.as_deref())
                        .map(|m| redact::truncate(m, MAX_MESSAGE_CHARS)),
                    ping_ms: beat.ping.filter(|p| p.is_finite() && *p >= 0.0),
                    uptime: beats
                        .uptime
                        .get(&format!("{id}_24"))
                        .copied()
                        .flatten()
                        .filter(|u| u.is_finite()),
                    id,
                });
            }
        }
        Ok(Page {
            slug: slug.to_owned(),
            monitors,
        })
    }

    /// The monitors of every page (cached).
    pub async fn inventory(&self) -> Result<Arc<Inventory>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    async fn fetch(&self, http: &Http) -> Result<Inventory, ProviderError> {
        let slugs: Vec<&str> = self
            .cfg
            .status_pages
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        let results = join_all(slugs.iter().map(|s| self.page(http, s))).await;
        let mut inv = Inventory::default();
        let mut first_error = None;
        for (slug, result) in slugs.iter().zip(results) {
            match result {
                Ok(page) => {
                    inv.parts.answered(*slug);
                    for m in page.monitors {
                        if !inv.monitors.iter().any(|x| x.id == m.id) {
                            inv.monitors.push(m);
                        }
                    }
                }
                Err(e) => {
                    tracing::debug!(page = %slug, error = %e, "Uptime Kuma status page not readable");
                    inv.failed.push(((*slug).to_owned(), e.to_string()));
                    first_error.get_or_insert(e);
                }
            }
        }
        if inv.failed.len() == slugs.len()
            && let Some(e) = first_error
        {
            return Err(e.into());
        }
        if let Some(previous) = self.cache.last() {
            inv.carry_over(&previous, self.cache.max_age());
        }
        Ok(inv)
    }

    /// The status page in the browser (`<url>/status/<slug>`).
    fn page_url(&self, slug: &str) -> String {
        self.url(&["status", slug])
            .map(String::from)
            .unwrap_or_else(|_| self.cfg.url.to_string())
    }

    fn uptime_text(&self, u: f64) -> String {
        let p = (u * 1000.0).round() / 10.0;
        let text = format!("{p:.1}");
        let text = if self.ctx.german {
            text.replace('.', ",")
        } else {
            text
        };
        format!("{text} % (24 h)")
    }

    fn item(&self, m: &Monitor) -> Item {
        let ctx = &self.ctx;
        let mut parts: Vec<String> = Vec::new();
        if let Some(g) = &m.group {
            parts.push(g.clone());
        }
        if let Some(u) = m.uptime {
            parts.push(self.uptime_text(u));
        }
        if let Some(p) = m.ping_ms {
            parts.push(format!("{} ms", p.round()));
        }
        let mut item = Item::new(format!("monitor/{}", m.id), m.name.clone())
            .icon(Icon::Builtin(KIND.icon.to_owned()))
            .badge(Badge::new(m.state.text(ctx), m.state.tone()))
            .action(Action::new(
                "open",
                ctx.tr("Statusseite öffnen", "Open status page"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.page_url(&m.page),
                },
            ));
        if !parts.is_empty() {
            item = item.subtitle(parts.join(" · "));
        }
        if let Some(u) = &m.url {
            item = item
                .action(Action::new(
                    "open-url",
                    ctx.tr("Adresse öffnen", "Open address"),
                    Risk::Safe,
                    ActionKind::Open { target: u.clone() },
                ))
                .action(Action::copy(
                    "copy-url",
                    ctx.tr("Adresse kopieren", "Copy address"),
                    u.clone(),
                ));
        }
        item = item.action(Action::copy(
            "copy-name",
            ctx.tr("Namen kopieren", "Copy name"),
            m.name.clone(),
        ));
        for k in m
            .group
            .iter()
            .chain(m.kind.iter())
            .chain(m.tags.iter())
            .chain(std::iter::once(&m.page))
        {
            item = item.keyword(k.clone());
        }
        let mut rows = vec![("Monitor".to_owned(), m.name.clone())];
        let mut row = |key: &str, value: Option<String>| {
            if let Some(v) = value {
                rows.push((key.to_owned(), v));
            }
        };
        row("Status", Some(m.state.text(ctx).to_owned()));
        row(ctx.tr("Meldung", "Message"), m.message.clone());
        row(ctx.tr("Gruppe", "Group"), m.group.clone());
        row(
            ctx.tr("Statusseite", "Status page"),
            Some(m.page_title.clone().unwrap_or_else(|| m.page.clone())),
        );
        row(ctx.tr("Art", "Type"), m.kind.clone());
        row(ctx.tr("Adresse", "Address"), m.url.clone());
        row("Uptime", m.uptime.map(|u| self.uptime_text(u)));
        row("Ping", m.ping_ms.map(|p| format!("{} ms", p.round())));
        row("Tags", (!m.tags.is_empty()).then(|| m.tags.join(", ")));
        item.preview(Preview::Table(rows))
    }

    fn title(&self) -> String {
        common::display_name(&KIND, &self.cfg.name)
    }
}

/// The search provider of an Uptime Kuma instance.
#[derive(Debug, Clone)]
pub struct UptimeKumaProvider(pub Arc<UptimeKuma>);

#[async_trait]
impl Provider for UptimeKumaProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let k = &self.0;
        let inv = k.inventory().await?;
        // Monitors of a page taken over from an earlier answer are stale.
        let items = inv
            .monitors
            .iter()
            .map(|m| common::mark_stale_one(k.item(m), inv.parts.is_carried(&m.page), &k.ctx))
            .collect();
        Ok(common::mark_stale(items, k.cache.stale(), &k.ctx))
    }
}

#[async_trait]
impl StatusSource for UptimeKuma {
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
            .map(|(slug, e)| {
                Check::new(format!("page/{slug}"), slug.clone(), Health::Unknown)
                    .detail(format!("{}: {e}", ctx.tr("nicht lesbar", "not readable")))
                    .url(self.page_url(slug))
            })
            .collect();
        for m in &inv.monitors {
            let mut detail = m.state.text(ctx).to_owned();
            if let Some(msg) = &m.message
                && m.state != State::Up
            {
                detail.push_str(&format!(": {msg}"));
            }
            if let Some(p) = m.ping_ms
                && m.state == State::Up
            {
                detail.push_str(&format!(" · {} ms", p.round()));
            }
            out.push(
                Check::new(
                    format!("monitor/{}", m.id),
                    m.name.clone(),
                    m.state.health(),
                )
                .detail(detail)
                .url(self.page_url(&m.page)),
            );
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{MemoryStore, Secrets};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const PAGE: &str = r#"{"config":{"slug":"homelab","title":"Homelab","published":true},
        "incident":null,
        "publicGroupList":[
            {"id":1,"name":"Services","weight":1,"monitorList":[
                {"id":1,"name":"Immich","sendUrl":1,"type":"http","url":"https://photos.example.internal","tags":[{"name":"media","value":""}]},
                {"id":2,"name":"Paperless","sendUrl":0,"type":"http","tags":[]},
                {"id":3,"name":"Backup","type":"push","url":"javascript:alert(1)"}
            ]},
            {"id":2,"name":"Network","monitorList":[
                {"id":4,"name":"Gateway","type":"ping","tags":null},
                {"id":5,"name":"New","type":"dns"}
            ]}
        ],
        "maintenanceList":[]}"#;

    const BEATS: &str = r#"{"heartbeatList":{
            "1":[{"status":0,"time":"2026-10-15 10:00:00","msg":"timeout","ping":null},
                 {"status":1,"time":"2026-10-15 10:01:00","msg":"200 - OK","ping":23.4}],
            "2":[{"status":1,"time":"2026-10-15 10:01:00"},{"status":0,"time":"2026-10-15 10:02:00","msg":"connect ECONNREFUSED"}],
            "3":[{"status":2,"time":"2026-10-15 10:02:00","msg":"No heartbeat in the time window"}],
            "4":[{"status":3,"time":"2026-10-15 10:02:00","msg":""}],
            "5":[]
        },
        "uptimeList":{"1_24":0.9987,"2_24":0.5,"4_24":1}}"#;

    async fn instance(german: bool, pages: &str, extra: &str) -> (MockServer, UptimeKumaProvider) {
        let server = MockServer::start().await;
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german,
        };
        let timeout = if extra.contains("timeout") {
            ""
        } else {
            "timeout = \"30s\"\n"
        };
        let toml = format!(
            "[[integrations.uptime_kuma]]\nname = \"kuma\"\nurl = \"{}\"\nstatus_pages = [{pages}]\n{timeout}{extra}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .uptime_kuma
            .remove(0);
        (
            server,
            UptimeKumaProvider(UptimeKuma::new(cfg, ctx).unwrap()),
        )
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("kuma {text}"),
            text: text.into(),
            keyword: Some("kuma".into()),
            generation: 1,
        }
    }

    fn json(body: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
    }

    async fn mock(server: &MockServer, slug: &str, page: &str, beats: &str) {
        Mock::given(method("GET"))
            .and(path(format!("/api/status-page/{slug}")))
            .respond_with(json(page))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!("/api/status-page/heartbeat/{slug}")))
            .respond_with(json(beats))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn lists_the_monitors_of_a_page() {
        let (server, p) = instance(true, "\"homelab\"", "").await;
        mock(&server, "homelab", PAGE, BEATS).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "monitor/1",
                "monitor/2",
                "monitor/3",
                "monitor/4",
                "monitor/5"
            ]
        );
        let immich = &items[0];
        assert_eq!(immich.title, "Immich");
        assert_eq!(
            immich.subtitle.as_deref(),
            Some("Services · 99,9 % (24 h) · 23 ms")
        );
        assert_eq!(immich.badges, [Badge::new("erreichbar", Tone::Ok)]);
        let actions: Vec<_> = immich.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(actions, ["open", "open-url", "copy-url", "copy-name"]);
        assert!(
            immich.actions.iter().all(|a| a.risk == Risk::Safe),
            "read-only"
        );
        assert!(matches!(
            &immich.actions[0].kind,
            ActionKind::Open { target } if *target == format!("{}/status/homelab", server.uri())
        ));
        assert!(matches!(
            &immich.actions[1].kind,
            ActionKind::Open { target } if target == "https://photos.example.internal/"
        ));
        assert!(immich.keywords.contains(&"media".to_owned()));
        // No address shown, or one that is no web address: only the page.
        for i in [&items[1], &items[2]] {
            let actions: Vec<_> = i.actions.iter().map(|a| a.id.as_str()).collect();
            assert_eq!(actions, ["open", "copy-name"], "{}", i.title);
        }
        assert_eq!(items[1].badges[0], Badge::new("ausgefallen", Tone::Error));
        assert_eq!(items[2].badges[0], Badge::new("ausstehend", Tone::Warning));
        assert_eq!(items[3].badges[0], Badge::new("Wartung", Tone::Info));
        assert_eq!(items[4].badges[0], Badge::new("unbekannt", Tone::Neutral));
        // No credentials are sent; cached.
        let _ = p.search(&q("immich")).await.unwrap();
        let reqs = server.received_requests().await.unwrap();
        assert_eq!(reqs.len(), 2);
        assert!(
            reqs.iter()
                .all(|r| r.headers.get("authorization").is_none())
        );
        assert_eq!(p.info().keyword.as_deref(), Some("kuma"));
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn status_maps_every_heartbeat_state() {
        let (server, p) = instance(false, "\"homelab\"", "").await;
        mock(&server, "homelab", PAGE, BEATS).await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        assert_eq!(
            by_id("monitor/1").health,
            Health::Ok,
            "the newest beat is up"
        );
        assert_eq!(by_id("monitor/1").detail.as_deref(), Some("up · 23 ms"));
        let down = by_id("monitor/2");
        assert_eq!(down.health, Health::Down);
        assert_eq!(down.detail.as_deref(), Some("down: connect ECONNREFUSED"));
        assert_eq!(
            down.url.as_deref(),
            Some(format!("{}/status/homelab", server.uri()).as_str())
        );
        assert_eq!(by_id("monitor/3").health, Health::Degraded, "pending");
        assert_eq!(by_id("monitor/4").health, Health::Ok, "maintenance");
        assert_eq!(by_id("monitor/4").detail.as_deref(), Some("maintenance"));
        assert_eq!(by_id("monitor/5").health, Health::Unknown, "no heartbeat");
        assert_eq!(checks.len(), 5);
        let _ = p.0.poll().await.unwrap();
        assert_eq!(
            server.received_requests().await.unwrap().len(),
            4,
            "asked anew"
        );
    }

    #[tokio::test]
    async fn monitors_on_several_pages_are_listed_once_and_a_missing_page_is_a_check() {
        let (server, p) = instance(false, "\"homelab\", \"public\", \"gone\"", "").await;
        mock(&server, "homelab", PAGE, BEATS).await;
        mock(
            &server,
            "public",
            r#"{"config":{"title":"Public"},"publicGroupList":[{"name":"Web","monitorList":[{"id":1,"name":"Immich"},{"id":9,"name":"Blog"}]}]}"#,
            r#"{"heartbeatList":{"9":[{"status":1}]},"uptimeList":{}}"#,
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/api/status-page/gone"))
            .respond_with(
                ResponseTemplate::new(404).set_body_string(r#"{"ok":false,"msg":"Not Found"}"#),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/status-page/heartbeat/gone"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 6, "Immich once");
        assert_eq!(items[5].id, "monitor/9");
        let checks = p.0.poll().await.unwrap();
        let gone = checks.iter().find(|c| c.id == "page/gone").unwrap();
        assert_eq!(gone.health, Health::Unknown);
        assert!(
            gone.detail
                .as_deref()
                .unwrap()
                .starts_with("not readable: ")
        );
        // No page answers: the instance is unreachable.
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable);
    }

    #[tokio::test]
    async fn search_keeps_the_last_list_and_a_slow_server_is_unavailable() {
        let (server, p) = instance(false, "\"homelab\"", "").await;
        mock(&server, "homelab", PAGE, BEATS).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 5);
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
        // Not JSON (a login page in front of it).
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("<html>login</html>"))
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Failed);

        let (server, p) = instance(false, "\"homelab\"", "timeout = \"1s\"\n").await;
        Mock::given(method("GET"))
            .respond_with(json(PAGE).set_delay(Duration::from_secs(5)))
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable, "{e}");
    }

    #[test]
    fn heartbeat_codes() {
        assert_eq!(State::from_code(Some(0)).health(), Health::Down);
        assert_eq!(State::from_code(Some(9)), State::Unknown);
        assert_eq!(State::from_code(None).health(), Health::Unknown);
        let beats = [
            RawBeat {
                status: Some(1),
                time: Some("2026-10-15 10:00:00".into()),
                ..RawBeat::default()
            },
            RawBeat {
                status: Some(0),
                time: Some("2026-10-15 09:00:00".into()),
                ..RawBeat::default()
            },
        ];
        assert_eq!(
            newest(&beats).unwrap().status,
            Some(1),
            "by time, not by place"
        );
        assert!(newest(&[]).is_none());
    }
}
