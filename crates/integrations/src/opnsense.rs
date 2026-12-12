//! OPNsense: interfaces, gateways and services of a firewall.
//!
//! The API takes the key and secret as HTTP basic authentication. Three lists are fetched and
//! cached briefly: interfaces (`/api/interfaces/overview/interfacesInfo`, OPNsense 23.1 and
//! later; left out on older versions), gateways (`/api/routes/gateway/status`) and services
//! (`/api/core/service/search`, all rows). Actions restart a running service and start a
//! stopped one (`POST /api/core/service/<restart|start>/<id>`). Every restart is dangerous: it
//! interrupts the service, and for DNS (Unbound), DHCP, the firewall or the web interface the
//! whole network, or Scry's own access, depends on it.
//! Status: every gateway (down, packet loss, latency) and the result of the last firmware check
//! (`/api/core/firmware/status`; Scry does not start a check itself, that would change the
//! firewall's state). A poll asks for these two only, once and without retries; interfaces and
//! services are left to the search. The gateways a poll reads are the search's as well. A list
//! that cannot be read once keeps what it held last time (marked stale in the search; the
//! firmware check as it was) and is reported as a check of its own. A key OPNsense rejects
//! (401) is not sent again on every search ([`SignInGuard`]).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use parking_lot::Mutex;
use scry_config::integrations::OpnsenseConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, ActionOutcome, Badge, Icon, Item, Preview, Provider, ProviderError,
    ProviderInfo, Query, Risk, Tone,
};
use scry_net::{ErrorKind, Http, Method, NetError, RequestBuilder, header};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::time::Instant;
use url::Url;

use crate::common::{self, AnsweredParts, Cache, Credential, Ctx, Kind, SignInGuard, present};

pub const KIND: Kind = Kind {
    key: "opnsense",
    label: "OPNsense",
    keyword: "fw",
    icon: "shield",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(60),
    inventory_ttl: Duration::from_secs(30),
    actions: true,
};

/// Pages of the web interface (OPNsense 24.1 and later).
mod page {
    pub const INTERFACE: &str = "interfaces.php";
    pub const GATEWAYS: &str = "ui/routing/configuration";
    pub const SERVICES: &str = "ui/core/service";
    pub const FIRMWARE: &str = "ui/core/firmware";
}

/// A value that is set, not blank and not OPNsense's placeholder `~`.
fn known(s: Option<&str>) -> Option<&str> {
    present(s).filter(|s| *s != "~")
}

/// OPNsense sends flags as `true`, `1` or `"1"`.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_u64().is_some_and(|n| n != 0),
        Value::String(s) => matches!(s.trim(), "1" | "true" | "yes"),
        _ => false,
    }
}

#[derive(Debug, Deserialize)]
struct Rows<T> {
    #[serde(default = "Vec::new")]
    rows: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct Items<T> {
    #[serde(default = "Vec::new")]
    items: Vec<T>,
}

/// An interface (`interfaces/overview/interfacesInfo`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Interface {
    /// `lan`, `wan`, `opt1`, …
    pub identifier: String,
    pub description: Option<String>,
    /// `igb0`, `vtnet1`, …
    pub device: Option<String>,
    /// `up`, `down`, `no carrier`.
    pub status: Option<String>,
    pub addr4: Option<String>,
    pub addr6: Option<String>,
    pub macaddr: Option<String>,
    pub enabled: Value,
}

impl Interface {
    fn label(&self) -> &str {
        present(self.description.as_deref()).unwrap_or(&self.identifier)
    }

    /// Enabled unless the API says otherwise.
    fn enabled(&self) -> bool {
        self.enabled.is_null() || truthy(&self.enabled)
    }

    /// The IPv4 address without its prefix length.
    fn ip(&self) -> Option<&str> {
        present(self.addr4.as_deref()).map(|a| a.split('/').next().unwrap_or(a))
    }
}

/// A gateway (`routes/gateway/status`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Gateway {
    pub name: String,
    pub address: Option<String>,
    /// `none` (online), `down`, `loss`, `delay`, `delay+loss`, `force_down`, …
    pub status: Option<String>,
    pub status_translated: Option<String>,
    /// "0.0 %".
    pub loss: Option<String>,
    /// "1.2 ms".
    pub delay: Option<String>,
    pub monitor: Option<String>,
}

impl Gateway {
    /// Down, degraded by loss or latency, or ok; `None` for a gateway marked down on purpose.
    fn health(&self) -> Option<Health> {
        Some(match self.status.as_deref().unwrap_or("").trim() {
            "none" | "online" => Health::Ok,
            "down" => Health::Down,
            "force_down" => return None,
            "loss" | "highloss" | "delay" | "highdelay" | "delay+loss" => Health::Degraded,
            _ => Health::Unknown,
        })
    }

    fn address(&self) -> Option<&str> {
        known(self.address.as_deref())
    }

    /// "1.2 ms · 0.0 %", without the placeholders of an unmonitored gateway.
    fn quality(&self) -> Option<String> {
        let parts: Vec<&str> = [known(self.delay.as_deref()), known(self.loss.as_deref())]
            .into_iter()
            .flatten()
            .collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

/// A service (`core/service/search`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Service {
    /// `unbound`, `openvpn/1`, …
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub running: Value,
    pub locked: Value,
}

impl Service {
    fn label(&self) -> &str {
        present(self.description.as_deref())
            .or(present(self.name.as_deref()))
            .unwrap_or(&self.id)
    }

    fn running(&self) -> bool {
        truthy(&self.running)
    }
}

/// The result of the last firmware check (`core/firmware/status`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Firmware {
    /// `none`, `update`, `upgrade`, `error`, …
    status: Option<String>,
    status_msg: Option<String>,
    product: Option<Product>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Product {
    product_version: Option<String>,
    product_latest: Option<String>,
}

/// The part of [`Lists`] with the interfaces.
const INTERFACES: &str = "interfaces";
/// The part of [`Lists`] with the services.
const SERVICES: &str = "services";

/// Interfaces and services (the lists only the search needs).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lists {
    pub interfaces: Vec<Interface>,
    pub services: Vec<Service>,
    /// Lists that could not be read this time (`INTERFACES`, `SERVICES`), with the reason.
    pub failed: Vec<(&'static str, String)>,
    /// When each list last answered, and which ones are taken over.
    pub parts: AnsweredParts,
}

impl Lists {
    /// Takes the lists that could not be read from `previous` while their last real answer is
    /// younger than `limit`.
    fn carry_over(&mut self, previous: &Lists, limit: Duration) {
        for (list, _) in &self.failed {
            if !self.parts.carry(&previous.parts, list, limit) {
                continue;
            }
            match *list {
                INTERFACES => self.interfaces = previous.interfaces.clone(),
                SERVICES => self.services = previous.services.clone(),
                _ => {}
            }
        }
    }
}

/// A service command: the action id, the API verb, labels, risk and whether it fits.
struct Command {
    id: &'static str,
    verb: &'static str,
    de: &'static str,
    en: &'static str,
    risk: Risk,
    running: bool,
}

const COMMANDS: &[Command] = &[
    Command {
        id: "service.restart",
        verb: "restart",
        de: "Neu starten",
        en: "Restart",
        risk: Risk::Dangerous,
        running: true,
    },
    Command {
        id: "service.start",
        verb: "start",
        de: "Starten",
        en: "Start",
        risk: Risk::Change,
        running: false,
    },
];

/// An OPNsense firewall: search provider and status source.
pub struct Opnsense {
    cfg: OpnsenseConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    /// The gateways: asked anew by every poll, served to the search.
    gateways: Cache<Vec<Gateway>>,
    /// Interfaces and services, for the search.
    lists: Cache<Lists>,
    /// The last firmware check that could be read, and when.
    firmware: Mutex<Option<(Instant, Check)>>,
    /// A key OPNsense rejected: not sent again on every search and poll.
    guard: SignInGuard,
}

impl std::fmt::Debug for Opnsense {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Opnsense")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Opnsense {
    pub fn new(cfg: OpnsenseConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            gateways: Cache::new(KIND.inventory_ttl),
            lists: Cache::new(KIND.inventory_ttl),
            firmware: Mutex::new(None),
            guard: SignInGuard::new(Credential::Key),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// The `Authorization` value: key and secret as HTTP basic authentication. `Err` with the
    /// remembered rejection while OPNsense's last refusal of it is recent (see
    /// [`SignInGuard`]).
    async fn authorization(&self) -> Result<SecretString, ProviderError> {
        let key = self
            .ctx
            .credential(&self.cfg, "api_key", self.cfg.api_key.as_ref())
            .await?;
        let secret = self
            .ctx
            .credential(&self.cfg, "api_secret", self.cfg.api_secret.as_ref())
            .await?;
        // The bare values are removed from errors too, not only the encoded header.
        self.http.set_secret("opnsense-key", key.expose());
        self.http.set_secret("opnsense-secret", secret.expose());
        let auth = common::basic_auth(key.expose(), secret.expose());
        self.guard.check(&auth, &self.ctx)?;
        Ok(auth)
    }

    fn auth(
        &self,
        http: &Http,
        auth: &SecretString,
        builder: RequestBuilder,
    ) -> Result<RequestBuilder, NetError> {
        http.secret_header(
            builder.header(header::ACCEPT, "application/json"),
            "Authorization",
            auth.expose(),
        )
    }

    async fn get<T: DeserializeOwned>(
        &self,
        http: &Http,
        auth: &SecretString,
        path: &str,
    ) -> Result<T, NetError> {
        let req = self.auth(http, auth, http.get(path)?)?;
        self.guard.note(auth, http.json(req).await)
    }

    /// The gateways (cached; every poll asks anew).
    pub async fn gateways(&self) -> Result<Arc<Vec<Gateway>>, ProviderError> {
        self.gateways.get(|| self.fetch_gateways(&self.http)).await
    }

    async fn fetch_gateways(&self, http: &Http) -> Result<Vec<Gateway>, ProviderError> {
        let auth = self.authorization().await?;
        let mut list = self
            .get::<Items<Gateway>>(http, &auth, "api/routes/gateway/status")
            .await?
            .items;
        list.retain(|g| !g.name.trim().is_empty());
        Ok(list)
    }

    /// Interfaces and services (cached).
    pub async fn lists(&self) -> Result<Arc<Lists>, ProviderError> {
        self.lists.get(|| self.fetch_lists(&self.http)).await
    }

    /// Interfaces and services. One that fails keeps its last answer (see
    /// [`Lists::carry_over`]); only when both fail is the fetch an error.
    async fn fetch_lists(&self, http: &Http) -> Result<Lists, ProviderError> {
        let auth = self.authorization().await?;
        let (interfaces, services) = tokio::join!(
            self.get::<Rows<Interface>>(http, &auth, "api/interfaces/overview/interfacesInfo"),
            // `rowCount=-1`: every row, also on versions that answer page by page.
            self.get::<Rows<Service>>(http, &auth, "api/core/service/search?rowCount=-1"),
        );
        // A rejected key is no gap of one list.
        for r in [interfaces.as_ref().err(), services.as_ref().err()] {
            if let Some(e) = r.filter(|e| self.guard.rejects(e)) {
                return Err(common::rejection(e));
            }
        }
        let mut lists = Lists::default();
        let mut errors: Vec<NetError> = Vec::new();
        match interfaces {
            Ok(r) => {
                lists.parts.answered(INTERFACES);
                lists.interfaces = r.rows;
            }
            // Versions before 23.1 have no interface overview.
            Err(e) if e.kind() == ErrorKind::NotFound => lists.parts.answered(INTERFACES),
            Err(e) => {
                lists.failed.push((INTERFACES, e.to_string()));
                errors.push(e);
            }
        }
        match services {
            Ok(r) => {
                lists.parts.answered(SERVICES);
                lists.services = r.rows;
            }
            Err(e) => {
                lists.failed.push((SERVICES, e.to_string()));
                errors.push(e);
            }
        }
        if errors.len() == 2 {
            return Err(errors.swap_remove(0).into());
        }
        for (list, e) in &lists.failed {
            tracing::debug!(list, error = %e, "OPNsense list not readable; the last answer is kept");
        }
        lists.interfaces.retain(|i| !i.identifier.trim().is_empty());
        lists.services.retain(|s| !s.id.trim().is_empty());
        if let Some(previous) = self.lists.last() {
            lists.carry_over(&previous, self.lists.max_age());
        }
        Ok(lists)
    }

    /// A page of the web interface, with a query if given.
    fn page(&self, path: &str, query: Option<(&str, &str)>) -> String {
        let mut url = self
            .http
            .url(path)
            .unwrap_or_else(|_| self.cfg.url.as_url().clone());
        if let Some((k, v)) = query {
            url.query_pairs_mut().append_pair(k, v);
        }
        url.to_string()
    }

    /// `<base>/api/core/service/<verb>/<id…>`, each part of the id percent-encoded.
    fn service_url(&self, verb: &str, id: &str) -> Result<Url, ProviderError> {
        let mut url = self.http.url("api/core/service")?;
        url.path_segments_mut()
            .map_err(|()| ProviderError::config("the OPNsense address cannot take a path"))?
            .push(verb)
            .extend(id.split('/'));
        Ok(url)
    }

    fn open(&self, target: String) -> Action {
        Action::new(
            "open",
            self.ctx.tr("In OPNsense öffnen", "Open in OPNsense"),
            Risk::Safe,
            ActionKind::Open { target },
        )
    }

    fn interface_item(&self, i: &Interface) -> Item {
        let ctx = &self.ctx;
        let status = present(i.status.as_deref());
        let mut parts = vec![ctx.tr("Schnittstelle", "Interface").to_owned()];
        parts.extend(present(i.device.as_deref()).map(str::to_owned));
        parts.extend(present(i.addr4.as_deref()).map(str::to_owned));
        let mut item = Item::new(format!("interface/{}", i.identifier), i.label())
            .icon(Icon::Builtin("network".to_owned()))
            .action(self.open(self.page(page::INTERFACE, Some(("if", &i.identifier)))))
            .keyword(i.identifier.clone());
        let badge = if !i.enabled() {
            Some(Badge::new(ctx.tr("deaktiviert", "disabled"), Tone::Neutral))
        } else {
            status.map(|s| {
                let tone = if s == "up" { Tone::Ok } else { Tone::Error };
                Badge::new(s, tone)
            })
        };
        if let Some(b) = badge {
            item = item.badge(b);
        }
        for k in [&i.device, &i.addr4, &i.macaddr].into_iter().flatten() {
            if !k.trim().is_empty() {
                item = item.keyword(k.clone());
            }
        }
        if let Some(ip) = i.ip() {
            item = item.action(Action::copy(
                "copy-ip",
                ctx.tr("IP-Adresse kopieren", "Copy IP address"),
                ip.to_owned(),
            ));
        }
        let mut rows = vec![(
            ctx.tr("Kennung", "Identifier").to_owned(),
            i.identifier.clone(),
        )];
        let mut row = |k: &str, v: Option<&str>| {
            if let Some(v) = present(v) {
                rows.push((k.to_owned(), v.to_owned()));
            }
        };
        row(ctx.tr("Gerät", "Device"), i.device.as_deref());
        row("Status", status);
        row("IPv4", i.addr4.as_deref());
        row("IPv6", i.addr6.as_deref());
        row("MAC", i.macaddr.as_deref());
        item.subtitle(parts.join(" · "))
            .preview(Preview::Table(rows))
    }

    fn gateway_badge(&self, g: &Gateway) -> Badge {
        let text = present(g.status_translated.as_deref())
            .or(present(g.status.as_deref()))
            .unwrap_or("?");
        let tone = match g.health() {
            Some(Health::Ok) => Tone::Ok,
            Some(Health::Degraded) => Tone::Warning,
            Some(Health::Down) => Tone::Error,
            _ => Tone::Neutral,
        };
        Badge::new(text, tone)
    }

    fn gateway_item(&self, g: &Gateway) -> Item {
        let ctx = &self.ctx;
        let mut parts = vec!["Gateway".to_owned()];
        parts.extend(g.address().map(str::to_owned));
        parts.extend(g.quality());
        let mut item = Item::new(format!("gateway/{}", g.name), g.name.clone())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("globe".to_owned()))
            .badge(self.gateway_badge(g))
            .action(self.open(self.page(page::GATEWAYS, None)));
        for k in [g.address(), known(g.monitor.as_deref())]
            .into_iter()
            .flatten()
        {
            item = item.keyword(k.to_owned());
        }
        let mut rows = Vec::new();
        let mut row = |k: &str, v: Option<&str>| {
            if let Some(v) = present(v) {
                rows.push((k.to_owned(), v.to_owned()));
            }
        };
        row(ctx.tr("Adresse", "Address"), g.address());
        row(ctx.tr("Überwacht", "Monitor"), known(g.monitor.as_deref()));
        row(
            "Status",
            g.status_translated.as_deref().or(g.status.as_deref()),
        );
        row(ctx.tr("Latenz", "Latency"), g.delay.as_deref());
        row(ctx.tr("Verlust", "Loss"), g.loss.as_deref());
        item.preview(Preview::Table(rows))
    }

    fn service_item(&self, s: &Service) -> Item {
        let ctx = &self.ctx;
        let running = s.running();
        let state = if running {
            ctx.tr("läuft", "running")
        } else {
            ctx.tr("gestoppt", "stopped")
        };
        let mut parts = vec![ctx.tr("Dienst", "Service").to_owned()];
        parts.extend(present(s.name.as_deref()).map(str::to_owned));
        parts.push(state.to_owned());
        let mut item = Item::new(format!("service/{}", s.id), s.label())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("tools".to_owned()))
            .badge(Badge::new(
                state,
                if running { Tone::Ok } else { Tone::Neutral },
            ))
            .action(self.open(self.page(page::SERVICES, None)))
            .keyword(s.id.clone());
        if let Some(n) = present(s.name.as_deref()) {
            item = item.keyword(n.to_owned());
        }
        for c in COMMANDS.iter().filter(|c| c.running == running) {
            item = item.action(Action::invoke(
                c.id,
                ctx.tr(c.de, c.en),
                c.risk,
                json!({ "id": s.id }),
            ));
        }
        let mut rows = vec![
            ("ID".to_owned(), s.id.clone()),
            ("Status".to_owned(), state.to_owned()),
        ];
        if truthy(&s.locked) {
            rows.push((
                ctx.tr("Geschützt", "Locked").to_owned(),
                ctx.tr("ja", "yes").to_owned(),
            ));
        }
        item.preview(Preview::Table(rows))
    }

    /// The firmware check: updates pending is degraded, an error unknown.
    async fn firmware_check(&self, auth: &SecretString) -> Result<Check, ProviderError> {
        let fw: Firmware = self
            .get(&self.check, auth, "api/core/firmware/status")
            .await?;
        let ctx = &self.ctx;
        let product = fw.product.unwrap_or_default();
        let version = present(product.product_version.as_deref());
        let latest = present(product.product_latest.as_deref());
        let message = present(fw.status_msg.as_deref()).map(str::to_owned);
        let (health, detail) = match present(fw.status.as_deref()) {
            Some("update" | "upgrade") => (
                Health::Degraded,
                message
                    .unwrap_or_else(|| ctx.tr("Updates verfügbar", "updates available").to_owned()),
            ),
            Some("error") => (
                Health::Unknown,
                message
                    .unwrap_or_else(|| ctx.tr("Prüfung fehlgeschlagen", "check failed").to_owned()),
            ),
            _ => match (version, latest) {
                (Some(v), Some(l)) if v != l => (Health::Degraded, format!("{v} → {l}")),
                _ => (
                    Health::Ok,
                    version.map_or_else(
                        || ctx.tr("aktuell", "up to date").to_owned(),
                        |v| format!("{v} · {}", ctx.tr("aktuell", "up to date")),
                    ),
                ),
            },
        };
        Ok(Check::new("firmware", "Firmware", health)
            .detail(detail)
            .url(self.page(page::FIRMWARE, None)))
    }
}

/// The search provider of an OPNsense firewall.
#[derive(Debug, Clone)]
pub struct OpnsenseProvider(pub Arc<Opnsense>);

#[async_trait]
impl Provider for OpnsenseProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let o = &self.0;
        let (gateways, lists) = tokio::join!(o.gateways(), o.lists());
        // One of the two is enough to show something.
        let (gateways, lists) = match (gateways, lists) {
            (Err(e), Err(_)) => return Err(e),
            (g, l) => (g.ok(), l.ok()),
        };
        // What the firewall said before is stale: a list whose last fetch (or poll) failed,
        // and a list a fetch took over from the previous one. The rest is fresh.
        let mark = |item: Item, old: bool| common::mark_stale_one(item, old, &o.ctx);
        let lists_stale = o.lists.stale();
        let mut out = Vec::new();
        if let Some(l) = &lists {
            let old = lists_stale || l.parts.is_carried(INTERFACES);
            out.extend(l.interfaces.iter().map(|i| mark(o.interface_item(i), old)));
        }
        if let Some(g) = &gateways {
            let old = o.gateways.stale();
            out.extend(g.iter().map(|g| mark(o.gateway_item(g), old)));
        }
        if let Some(l) = &lists {
            let old = lists_stale || l.parts.is_carried(SERVICES);
            out.extend(l.services.iter().map(|s| mark(o.service_item(s), old)));
        }
        Ok(out)
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let o = &self.0;
        let c = COMMANDS
            .iter()
            .find(|c| c.id == command)
            .ok_or_else(|| ProviderError::invalid(format!("unknown action {command:?}")))?;
        let id = item_id
            .strip_prefix("service/")
            .filter(|id| !id.is_empty())
            .ok_or_else(|| ProviderError::invalid(format!("{item_id} is no service")))?;
        if args.get("id").and_then(Value::as_str) != Some(id) {
            return Err(ProviderError::invalid(
                "the action does not belong to this service",
            ));
        }
        let inv = o.lists().await?;
        let s = inv
            .services
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| ProviderError::invalid(format!("{id} is no longer in OPNsense")))?;
        if id
            .split('/')
            .any(|part| part.trim().is_empty() || part == "..")
        {
            return Err(ProviderError::invalid(format!("{id:?} is no service id")));
        }
        let auth = o.authorization().await?;
        let url = o.service_url(c.verb, id)?;
        let req = o.auth(
            &o.http,
            &auth,
            o.http.request_url(Method::POST, url).json(&json!({})),
        )?;
        let answer: Value = o.guard.note(&auth, o.http.json(req).await)?;
        let result = answer.get("result").and_then(Value::as_str).unwrap_or("ok");
        if !result.eq_ignore_ascii_case("ok") {
            return Err(ProviderError::failed(format!(
                "OPNsense did not {} {}: {result}",
                c.verb,
                s.label()
            )));
        }
        o.lists.invalidate();
        let label = s.label();
        let msg = if o.ctx.german {
            format!("{label}: {} angefordert", c.de)
        } else {
            format!("{label}: {} requested", c.en.to_lowercase())
        };
        Ok(ActionOutcome::message(msg).refreshed())
    }
}

#[async_trait]
impl StatusSource for Opnsense {
    fn id(&self) -> String {
        common::provider_id(&KIND, &self.cfg.name)
    }

    fn name(&self) -> String {
        common::display_name(&KIND, &self.cfg.name)
    }

    fn interval(&self) -> Duration {
        common::poll_interval(&KIND, &self.common())
    }

    async fn poll(&self) -> Result<Vec<Check>, ProviderError> {
        // The status asks now (once, without retries) for the gateways and the firmware only;
        // the search keeps the last gateways when this fails.
        let auth = self.authorization().await?;
        let (gateways, firmware) = tokio::join!(
            self.gateways.get_fresh(|| self.fetch_gateways(&self.check)),
            self.firmware_check(&auth),
        );
        let ctx = &self.ctx;
        let url = self.page(page::GATEWAYS, None);
        let mut out = Vec::new();
        let gateways = match gateways {
            Ok(g) => g,
            // Nothing answered: the firewall is unreachable (or the key rejected).
            Err(e) if firmware.is_err() => return Err(e),
            // The firmware answered: the gateways of before, and their gap.
            Err(e) => {
                out.push(
                    Check::new("list/gateways", "Gateways", Health::Unknown)
                        .detail(format!("{}: {e}", ctx.tr("nicht lesbar", "not readable")))
                        .url(url.clone()),
                );
                self.gateways.last().unwrap_or_default()
            }
        };
        for g in gateways.iter() {
            let Some(health) = g.health() else { continue };
            let mut detail = vec![self.gateway_badge(g).text];
            if health != Health::Down {
                detail.extend(g.quality());
            }
            out.push(
                Check::new(format!("gateway/{}", g.name), g.name.clone(), health)
                    .detail(detail.join(" · "))
                    .url(url.clone()),
            );
        }
        match firmware {
            Ok(c) => {
                *self.firmware.lock() = Some((Instant::now(), c.clone()));
                out.push(c);
            }
            // An account without the firmware privilege still has its gateways.
            Err(e) if e.kind == scry_core::ProviderErrorKind::Unauthorized => {
                tracing::debug!(error = %e, "OPNsense firmware status not allowed");
                *self.firmware.lock() = None;
                out.push(
                    Check::new("firmware", "Firmware", Health::Unknown).detail(ctx.tr(
                        "keine Berechtigung für den Firmware-Status",
                        "no permission for the firmware status",
                    )),
                );
            }
            // Not readable this time: the last check stays (as long as any answer is kept, see
            // `common::stale_limit`), the gap is a check of its own.
            Err(e) => {
                let limit = self.gateways.max_age();
                let last = self
                    .firmware
                    .lock()
                    .clone()
                    .filter(|(at, _)| at.elapsed() < limit);
                out.extend(last.map(|(_, c)| c));
                out.push(
                    Check::new("list/firmware", "Firmware", Health::Unknown)
                        .detail(format!("{}: {e}", ctx.tr("nicht lesbar", "not readable")))
                        .url(self.page(page::FIRMWARE, None)),
                );
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{body_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const KEY: &str = "opn-key-0001";
    const SECRET: &str = "opn-secret-0002";
    /// `base64("opn-key-0001:opn-secret-0002")`.
    const BASIC: &str = "Basic b3BuLWtleS0wMDAxOm9wbi1zZWNyZXQtMDAwMg==";

    const INTERFACES: &str = r#"{"total":3,"rowCount":3,"current":1,"rows":[
        {"identifier":"wan","description":"WAN","device":"igb0","status":"up","addr4":"203.0.113.10/24","addr6":"","macaddr":"00:00:5e:00:53:01","enabled":true},
        {"identifier":"lan","description":"LAN","device":"igb1","status":"up","addr4":"192.0.2.1/24","enabled":true},
        {"identifier":"opt1","description":"","device":"igb2","status":"no carrier","enabled":false},
        {"identifier":"","description":"ghost"}
    ]}"#;

    const GATEWAYS: &str = r#"{"items":[
        {"name":"WAN_DHCP","address":"203.0.113.1","status":"none","status_translated":"Online","loss":"0.0 %","stddev":"0.2 ms","delay":"1.4 ms","monitor":"203.0.113.1"},
        {"name":"WAN_LTE","address":"198.51.100.1","status":"loss","status_translated":"Packetloss","loss":"25.0 %","delay":"60.1 ms","monitor":"198.51.100.1"},
        {"name":"VPN_GW","address":"~","status":"down","status_translated":"Offline","loss":"100.0 %","delay":"~","monitor":"~"},
        {"name":"OLD_GW","status":"force_down","status_translated":"Offline (forced)"}
    ],"status":"ok"}"#;

    const SERVICES: &str = r#"{"total":3,"rowCount":3,"current":1,"rows":[
        {"id":"unbound","locked":0,"running":1,"description":"Unbound DNS","name":"unbound"},
        {"id":"openvpn/1","locked":0,"running":0,"description":"OpenVPN server: road warrior","name":"openvpn"},
        {"id":"configd","locked":1,"running":1,"description":"System Configuration Daemon","name":"configd"}
    ]}"#;

    async fn setup(german: bool) -> (MockServer, OpnsenseProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/opn-key", &SecretString::new(KEY), None)
            .unwrap();
        store
            .write("scry/opn-secret", &SecretString::new(SECRET), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let toml = format!(
            "[[integrations.opnsense]]\nname = \"fw\"\nurl = \"{}\"\napi_key = \"credman:scry/opn-key\"\napi_secret = \"credman:scry/opn-secret\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .opnsense
            .remove(0);
        (server, OpnsenseProvider(Opnsense::new(cfg, ctx).unwrap()))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("fw {text}"),
            text: text.into(),
            keyword: Some("fw".into()),
            generation: 1,
        }
    }

    async fn mock_get(server: &MockServer, p: &str, body: &str) {
        Mock::given(method("GET"))
            .and(path(p.to_owned()))
            .and(header("Authorization", BASIC))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
            .mount(server)
            .await;
    }

    async fn mock_lists(server: &MockServer) {
        mock_get(
            server,
            "/api/interfaces/overview/interfacesInfo",
            INTERFACES,
        )
        .await;
        mock_get(server, "/api/routes/gateway/status", GATEWAYS).await;
        mock_get(server, "/api/core/service/search", SERVICES).await;
    }

    fn action_ids(item: &Item) -> Vec<&str> {
        item.actions.iter().map(|a| a.id.as_str()).collect()
    }

    #[tokio::test]
    async fn lists_interfaces_gateways_and_services() {
        let (server, p) = setup(true).await;
        mock_lists(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "interface/wan",
                "interface/lan",
                "interface/opt1",
                "gateway/WAN_DHCP",
                "gateway/WAN_LTE",
                "gateway/VPN_GW",
                "gateway/OLD_GW",
                "service/unbound",
                "service/openvpn/1",
                "service/configd"
            ]
        );
        let by_id = |id: &str| items.iter().find(|i| i.id == id).unwrap();
        let wan = by_id("interface/wan");
        assert_eq!(wan.title, "WAN");
        assert_eq!(
            wan.subtitle.as_deref(),
            Some("Schnittstelle · igb0 · 203.0.113.10/24")
        );
        assert_eq!(wan.badges, [Badge::new("up", Tone::Ok)]);
        assert_eq!(action_ids(wan), ["open", "copy-ip"]);
        assert!(matches!(
            &wan.actions[0].kind,
            ActionKind::Open { target } if *target == format!("{}/interfaces.php?if=wan", server.uri())
        ));
        assert!(matches!(
            &wan.actions[1].kind,
            ActionKind::Copy { text } if text == "203.0.113.10"
        ));
        let opt1 = by_id("interface/opt1");
        assert_eq!(opt1.title, "opt1");
        assert_eq!(opt1.badges[0].text, "deaktiviert");

        let lte = by_id("gateway/WAN_LTE");
        assert_eq!(
            lte.subtitle.as_deref(),
            Some("Gateway · 198.51.100.1 · 60.1 ms · 25.0 %")
        );
        assert_eq!(lte.badges, [Badge::new("Packetloss", Tone::Warning)]);
        assert_eq!(by_id("gateway/VPN_GW").badges[0].tone, Tone::Error);
        assert_eq!(
            by_id("gateway/VPN_GW").subtitle.as_deref(),
            Some("Gateway · 100.0 %")
        );

        let unbound = by_id("service/unbound");
        assert_eq!(unbound.title, "Unbound DNS");
        assert_eq!(action_ids(unbound), ["open", "service.restart"]);
        assert_eq!(unbound.actions[1].risk, Risk::Dangerous);
        assert!(matches!(
            &unbound.actions[1].kind,
            ActionKind::Invoke { command, args } if command == "service.restart" && args == &json!({"id": "unbound"})
        ));
        let vpn = by_id("service/openvpn/1");
        assert_eq!(action_ids(vpn), ["open", "service.start"]);
        assert_eq!(vpn.actions[1].risk, Risk::Change);
        assert_eq!(vpn.badges[0].text, "gestoppt");

        assert_eq!(p.info().keyword.as_deref(), Some("fw"));
        assert!(p.info().remote);
        let _ = p.search(&q("dns")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 3, "cached");
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn older_versions_without_the_interface_overview_still_work() {
        let (server, p) = setup(false).await;
        mock_get(&server, "/api/routes/gateway/status", GATEWAYS).await;
        mock_get(&server, "/api/core/service/search", SERVICES).await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 7);
        assert!(items.iter().all(|i| !i.id.starts_with("interface/")));
    }

    #[tokio::test]
    async fn services_are_restarted_and_started_with_their_id() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        Mock::given(method("POST"))
            .and(path("/api/core/service/restart/unbound"))
            .and(header("Authorization", BASIC))
            .and(body_json(json!({})))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(r#"{"result":"ok"}"#, "application/json"),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/core/service/start/openvpn/1"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(r#"{"result":"ok"}"#, "application/json"),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/core/service/restart/configd"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(r#"{"result":"failed"}"#, "application/json"),
            )
            .mount(&server)
            .await;
        let out = p
            .execute(
                "service/unbound",
                "service.restart",
                &json!({"id": "unbound"}),
            )
            .await
            .unwrap();
        assert_eq!(
            out.message.as_deref(),
            Some("Unbound DNS: restart requested")
        );
        assert!(out.refresh);
        p.execute(
            "service/openvpn/1",
            "service.start",
            &json!({"id": "openvpn/1"}),
        )
        .await
        .unwrap();
        let e = p
            .execute(
                "service/configd",
                "service.restart",
                &json!({"id": "configd"}),
            )
            .await
            .unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Failed);
        assert!(e.message.contains("failed"), "{e}");
    }

    #[tokio::test]
    async fn foreign_ids_and_unknown_commands_are_refused() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        for (id, cmd, args) in [
            (
                "service/unbound",
                "service.restart",
                json!({"id": "configd"}),
            ),
            ("service/unbound", "service.restart", json!({})),
            ("service/gone", "service.restart", json!({"id": "gone"})),
            (
                "gateway/WAN_DHCP",
                "service.restart",
                json!({"id": "WAN_DHCP"}),
            ),
            ("service/unbound", "service.stop", json!({"id": "unbound"})),
            ("service/", "service.restart", json!({"id": ""})),
        ] {
            let e = p.execute(id, cmd, &args).await.unwrap_err();
            assert_eq!(
                e.kind,
                scry_core::ProviderErrorKind::InvalidRequest,
                "{id} {cmd}: {e}"
            );
        }
    }

    #[tokio::test]
    async fn status_reports_gateways_and_firmware() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        mock_get(
            &server,
            "/api/core/firmware/status",
            r#"{"status":"update","status_msg":"There are 4 updates available, total download size is 30.1MiB.","product":{"product_version":"25.1.3","product_latest":"25.1.4"},"all_packages":{}}"#,
        )
        .await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        let dhcp = by_id("gateway/WAN_DHCP");
        assert_eq!(dhcp.health, Health::Ok);
        assert_eq!(dhcp.detail.as_deref(), Some("Online · 1.4 ms · 0.0 %"));
        assert_eq!(
            dhcp.url.as_deref(),
            Some(format!("{}/ui/routing/configuration", server.uri()).as_str())
        );
        assert_eq!(by_id("gateway/WAN_LTE").health, Health::Degraded);
        let vpn = by_id("gateway/VPN_GW");
        assert_eq!(vpn.health, Health::Down);
        assert_eq!(vpn.detail.as_deref(), Some("Offline"));
        assert!(
            !checks.iter().any(|c| c.id == "gateway/OLD_GW"),
            "marked down on purpose"
        );
        let fw = by_id("firmware");
        assert_eq!(fw.health, Health::Degraded);
        assert!(
            fw.detail
                .as_deref()
                .unwrap()
                .starts_with("There are 4 updates")
        );
        assert_eq!(checks.len(), 4);
        assert_eq!(p.0.id(), "opnsense.fw");
        // The status asks for the gateways and the firmware only.
        let asked: Vec<String> = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|r| r.url.path().to_owned())
            .collect();
        assert_eq!(asked.len(), 2, "{asked:?}");
        assert!(
            asked
                .iter()
                .all(|p| p == "/api/routes/gateway/status" || p == "/api/core/firmware/status")
        );
        // The search uses the gateways of the poll and asks only for the other lists.
        assert_eq!(p.search(&q("")).await.unwrap().len(), 10);
        let services = server
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .filter(|r| r.url.path() != "/api/core/firmware/status")
            .collect::<Vec<_>>();
        assert_eq!(services.len(), 3, "gateways once, interfaces, services");
        assert!(
            services
                .iter()
                .any(|r| r.url.query() == Some("rowCount=-1")),
            "every service row"
        );
    }

    #[tokio::test]
    async fn a_list_that_fails_once_keeps_its_last_answer() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 10);
        // The services fail; the search keeps them (stale), the rest is current.
        server.reset().await;
        mock_get(
            &server,
            "/api/interfaces/overview/interfacesInfo",
            INTERFACES,
        )
        .await;
        mock_get(&server, "/api/routes/gateway/status", GATEWAYS).await;
        Mock::given(method("GET"))
            .and(path("/api/core/service/search"))
            .respond_with(ResponseTemplate::new(400).set_body_string("bad request"))
            .mount(&server)
            .await;
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 10);
        let stale = |id: &str| {
            items
                .iter()
                .find(|i| i.id == id)
                .unwrap()
                .badges
                .iter()
                .any(|b| b.text == "stale")
        };
        assert!(stale("service/unbound"));
        assert!(!stale("interface/wan"));
        assert!(!stale("gateway/WAN_DHCP"));
    }

    #[tokio::test]
    async fn gateways_and_the_last_firmware_check_stay_when_the_firmware_status_fails() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        Mock::given(method("GET"))
            .and(path("/api/core/firmware/status"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                r#"{"status":"update","status_msg":"4 updates"}"#,
                "application/json",
            ))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/core/firmware/status"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let first = p.0.poll().await.unwrap();
        let fw = |checks: &[Check]| checks.iter().find(|c| c.id == "firmware").map(|c| c.health);
        assert_eq!(fw(&first), Some(Health::Degraded));
        let second = p.0.poll().await.unwrap();
        assert_eq!(fw(&second), Some(Health::Degraded), "the last answer");
        assert!(second.iter().any(|c| c.id == "list/firmware"));
        assert!(second.iter().any(|c| c.id == "gateway/VPN_GW"));
        // Without the gateways, the firmware still answers: the gateways of before.
        server.reset().await;
        mock_get(&server, "/api/core/firmware/status", r#"{"status":"none"}"#).await;
        let third = p.0.poll().await.unwrap();
        assert!(third.iter().any(|c| c.id == "list/gateways"));
        assert_eq!(
            third
                .iter()
                .find(|c| c.id == "gateway/VPN_GW")
                .map(|c| c.health),
            Some(Health::Down)
        );
    }

    #[tokio::test]
    async fn firmware_states() {
        let (server, p) = setup(false).await;
        let auth = p.0.authorization().await.unwrap();
        for (body, health, detail) in [
            (
                r#"{"status":"none","status_msg":"There are no updates available on the selected mirror.","product":{"product_version":"25.1.4","product_latest":"25.1.4"}}"#,
                Health::Ok,
                "25.1.4 · up to date",
            ),
            (
                r#"{"product":{"product_version":"25.1.3","product_latest":"25.1.4"}}"#,
                Health::Degraded,
                "25.1.3 → 25.1.4",
            ),
            (
                r#"{"status":"error","status_msg":"Could not connect to the mirror."}"#,
                Health::Unknown,
                "Could not connect to the mirror.",
            ),
            ("{}", Health::Ok, "up to date"),
        ] {
            server.reset().await;
            mock_get(&server, "/api/core/firmware/status", body).await;
            let c = p.0.firmware_check(&auth).await.unwrap();
            assert_eq!(c.health, health, "{body}");
            assert_eq!(c.detail.as_deref(), Some(detail));
        }
    }

    #[tokio::test]
    async fn an_account_without_the_firmware_privilege_still_reports_gateways() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        Mock::given(method("GET"))
            .and(path("/api/core/firmware/status"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks.len(), 4);
        assert_eq!(
            checks.iter().find(|c| c.id == "firmware").unwrap().health,
            Health::Unknown
        );
    }

    #[tokio::test]
    async fn rejected_keys_are_reported_without_the_secret() {
        let (server, p) = setup(false).await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_string(format!("bad credentials {KEY}:{SECRET} {BASIC}")),
            )
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        for s in [KEY, SECRET, BASIC] {
            assert!(!e.message.contains(s), "{}", e.message);
        }
        // The rejected key is not sent again at once: the poll answers with the rejection.
        let sent = server.received_requests().await.unwrap().len();
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(e.message.contains("as soon as the API key changes"), "{e}");
        assert_eq!(server.received_requests().await.unwrap().len(), sent);
        let (server, p) = setup(false).await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500).set_body_string(format!("crash {SECRET}")))
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable);
        assert!(!format!("{e:?}").contains(SECRET));
    }

    #[tokio::test]
    async fn search_keeps_the_last_lists_while_the_firewall_fails() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 10);
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(502))
            .mount(&server)
            .await;
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        assert_eq!(p.search(&q("")).await.unwrap().len(), 10, "the last lists");
        assert!(p.0.poll().await.is_err());
    }

    #[tokio::test]
    async fn a_slow_firewall_is_reported_as_unavailable() {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store.write("k", &SecretString::new(KEY), None).unwrap();
        store.write("s", &SecretString::new(SECRET), None).unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german: false,
        };
        let toml = format!(
            "[[integrations.opnsense]]\nname = \"fw\"\nurl = \"{}\"\napi_key = \"credman:k\"\napi_secret = \"credman:s\"\ntimeout = \"1s\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .opnsense
            .remove(0);
        let p = OpnsenseProvider(Opnsense::new(cfg, ctx).unwrap());
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(GATEWAYS, "application/json")
                    .set_delay(Duration::from_secs(5)),
            )
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable, "{e}");
    }

    /// A rejected key goes out once for several searches and polls, not again on every one
    /// (P5v2-M2); after the wait, or with a new value in the Credential Manager, it is tried
    /// again.
    #[tokio::test]
    async fn a_rejected_key_is_sent_once_until_the_wait_ends_or_it_changes() {
        let (server, p) = setup(false).await;
        Mock::given(wiremock::matchers::any())
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        for _ in 0..5 {
            let e = p.search(&q("")).await.unwrap_err();
            assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized, "{e}");
            assert!(p.0.poll().await.is_err());
        }
        let e = p.search(&q("")).await.unwrap_err();
        assert!(e.message.contains("as soon as the API key changes"), "{e}");
        let first = server.received_requests().await.unwrap().len();
        assert!((1..=3).contains(&first), "{first} requests in one attempt");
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
            .write("scry/opn-key", &SecretString::new("opn-key-0003"), None)
            .unwrap();
        assert!(p.search(&q("")).await.is_err());
        assert!(server.received_requests().await.unwrap().len() > second);
    }
}
