//! UniFi Network: the devices and clients of one site, through the official local Integration
//! API (`/proxy/network/integration/v1/…`, header `X-API-KEY`).
//!
//! The configured `site` is matched against the sites' internal reference (`default`), name or
//! id once per inventory. Devices and clients are read page by page (200 per page) and cached
//! briefly, each list on its own. Action: restart a device (`POST …/devices/<id>/actions` with
//! `{"action": "RESTART"}`), which is dangerous: everything behind a switch or access point
//! drops off for a minute. Status: every adopted device; an offline access point or switch is
//! down. A poll asks for the devices only (once, without retries); the clients are left to the
//! search, so a large network is not read in full every minute, and a client list that cannot
//! be read does not touch the devices' checks. A key the console rejects (401) is not sent again
//! on every search ([`SignInGuard`]).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use scry_config::integrations::UnifiConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, ActionOutcome, Badge, Icon, Item, Preview, Provider, ProviderError,
    ProviderInfo, Query, Risk, Tone,
};
use scry_net::{Http, Method, NetError, RequestBuilder, header};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use url::Url;

use crate::common::{self, Cache, Credential, Ctx, Kind, SignInGuard, present};

pub const KIND: Kind = Kind {
    key: "unifi",
    label: "UniFi",
    keyword: "unifi",
    icon: "wifi",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(60),
    inventory_ttl: Duration::from_secs(30),
    actions: true,
};

/// Base path of the Integration API on a UniFi OS console.
const API: &str = "proxy/network/integration/v1";
/// Entries per page (the API's maximum).
const PAGE: usize = 200;
/// Most pages read of one list.
const MAX_PAGES: usize = 25;

const RESTART: &str = "device.restart";

/// One page of a list.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
    #[serde(default)]
    total_count: Option<usize>,
}

/// A site (`/sites`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Site {
    pub id: String,
    /// `default` for the first site; the name in the console's addresses.
    pub internal_reference: Option<String>,
    pub name: Option<String>,
}

impl Site {
    fn matches(&self, wanted: &str) -> bool {
        let wanted = wanted.trim();
        self.id == wanted
            || present(self.internal_reference.as_deref()) == Some(wanted)
            || present(self.name.as_deref()).is_some_and(|n| n.eq_ignore_ascii_case(wanted))
    }

    /// The reference in the web interface's addresses.
    fn reference(&self) -> &str {
        present(self.internal_reference.as_deref()).unwrap_or("default")
    }
}

/// An adopted device (`/sites/<id>/devices`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: Option<String>,
    pub model: Option<String>,
    pub mac_address: Option<String>,
    pub ip_address: Option<String>,
    /// `ONLINE`, `OFFLINE`, `PENDING_ADOPTION`, `UPDATING`, `GETTING_READY`, `ADOPTING`,
    /// `DELETING`, `CONNECTION_INTERRUPTED`, `ISOLATED`.
    pub state: Option<String>,
    /// `switching`, `accessPoint`, … (a list, or an object with these keys).
    pub features: Value,
    pub firmware_version: Option<String>,
}

impl Device {
    fn label(&self) -> &str {
        present(self.name.as_deref())
            .or(present(self.mac_address.as_deref()))
            .unwrap_or(&self.id)
    }

    fn state(&self) -> String {
        present(self.state.as_deref())
            .unwrap_or("UNKNOWN")
            .to_ascii_uppercase()
    }

    fn has_feature(&self, feature: &str) -> bool {
        match &self.features {
            Value::Array(list) => list.iter().any(|f| f.as_str() == Some(feature)),
            Value::Object(map) => map.contains_key(feature),
            _ => false,
        }
    }

    fn is_access_point(&self) -> bool {
        self.has_feature("accessPoint")
    }

    fn kind(&self, ctx: &Ctx) -> &'static str {
        if self.is_access_point() {
            ctx.tr("Access Point", "Access point")
        } else if self.has_feature("switching") {
            "Switch"
        } else {
            ctx.tr("Gerät", "Device")
        }
    }

    /// The health of an adopted device; `None` for one not (or no longer) adopted.
    fn health(&self) -> Option<Health> {
        Some(match self.state().as_str() {
            "ONLINE" => Health::Ok,
            "OFFLINE" | "CONNECTION_INTERRUPTED" => Health::Down,
            "ISOLATED" | "UPDATING" | "GETTING_READY" | "ADOPTING" | "PROVISIONING" => {
                Health::Degraded
            }
            "PENDING_ADOPTION" | "DELETING" => return None,
            _ => Health::Unknown,
        })
    }

    fn state_text(&self, ctx: &Ctx) -> String {
        let state = self.state();
        let text = match state.as_str() {
            "ONLINE" => ctx.tr("online", "online"),
            "OFFLINE" => ctx.tr("offline", "offline"),
            "CONNECTION_INTERRUPTED" => ctx.tr("Verbindung unterbrochen", "connection interrupted"),
            "ISOLATED" => ctx.tr("isoliert", "isolated"),
            "UPDATING" => ctx.tr("wird aktualisiert", "updating"),
            "GETTING_READY" => ctx.tr("startet", "getting ready"),
            "ADOPTING" | "PROVISIONING" => ctx.tr("wird übernommen", "adopting"),
            "PENDING_ADOPTION" => ctx.tr("wartet auf Übernahme", "pending adoption"),
            "DELETING" => ctx.tr("wird entfernt", "deleting"),
            _ => return state.to_ascii_lowercase().replace('_', " "),
        };
        text.to_owned()
    }
}

/// A connected client (`/sites/<id>/clients`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Client {
    pub id: String,
    pub name: Option<String>,
    /// `WIRED`, `WIRELESS`, `VPN`, `TELEPORT`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub ip_address: Option<String>,
    pub mac_address: Option<String>,
    pub uplink_device_id: Option<String>,
}

impl Client {
    fn label(&self) -> &str {
        present(self.name.as_deref())
            .or(present(self.ip_address.as_deref()))
            .or(present(self.mac_address.as_deref()))
            .unwrap_or(&self.id)
    }
}

/// The site and its devices (the clients are cached apart).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inventory {
    pub site: Site,
    pub devices: Vec<Device>,
}

impl Inventory {
    fn device_name(&self, id: Option<&str>) -> Option<&str> {
        let id = present(id)?;
        self.devices.iter().find(|d| d.id == id).map(Device::label)
    }
}

/// A UniFi Network application: search provider and status source.
pub struct Unifi {
    cfg: UnifiConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    /// The site and its devices: asked anew by every poll, served to the search.
    cache: Cache<Inventory>,
    /// The clients of the site, for the search only.
    clients: Cache<Vec<Client>>,
    /// A key the console rejected: not sent again on every search and poll.
    guard: SignInGuard,
}

impl std::fmt::Debug for Unifi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Unifi")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Unifi {
    pub fn new(cfg: UnifiConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            clients: Cache::new(KIND.inventory_ttl),
            guard: SignInGuard::new(Credential::Key),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// The API key; `Err` with the remembered rejection while the console's last refusal of
    /// it is recent (see [`SignInGuard`]).
    async fn key(&self) -> Result<SecretString, ProviderError> {
        let key = self
            .ctx
            .credential(&self.cfg, "api_key", self.cfg.api_key.as_ref())
            .await?;
        self.guard.check(&key, &self.ctx)?;
        Ok(key)
    }

    fn auth(
        &self,
        http: &Http,
        key: &SecretString,
        builder: RequestBuilder,
    ) -> Result<RequestBuilder, NetError> {
        http.secret_header(
            builder.header(header::ACCEPT, "application/json"),
            "X-API-KEY",
            key.expose(),
        )
    }

    /// `<base>/proxy/network/integration/v1/<segments…>`, each segment percent-encoded.
    fn api_url(&self, segments: &[&str]) -> Result<Url, NetError> {
        let mut url = self.http.url(API)?;
        url.path_segments_mut()
            .map_err(|()| NetError::Config("the UniFi address cannot take a path".to_owned()))?
            .extend(segments);
        Ok(url)
    }

    /// Every entry of a list, page by page.
    async fn list<T: DeserializeOwned>(
        &self,
        http: &Http,
        key: &SecretString,
        segments: &[&str],
    ) -> Result<Vec<T>, NetError> {
        let mut out = Vec::new();
        for page in 0..MAX_PAGES {
            let mut url = self.api_url(segments)?;
            url.query_pairs_mut()
                .append_pair("offset", &(page * PAGE).to_string())
                .append_pair("limit", &PAGE.to_string());
            let req = self.auth(http, key, http.request_url(Method::GET, url))?;
            let p: Page<T> = self.guard.note(key, http.json(req).await)?;
            let n = p.data.len();
            out.extend(p.data);
            if n < PAGE || p.total_count.is_some_and(|t| out.len() >= t) {
                break;
            }
        }
        Ok(out)
    }

    /// The site and its devices (cached; every poll asks anew).
    pub async fn inventory(&self) -> Result<Arc<Inventory>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    async fn fetch(&self, http: &Http) -> Result<Inventory, ProviderError> {
        let key = self.key().await?;
        let sites: Vec<Site> = self.list(http, &key, &["sites"]).await?;
        let site = sites
            .into_iter()
            .find(|s| !s.id.is_empty() && s.matches(&self.cfg.site))
            .ok_or_else(|| {
                ProviderError::config(format!(
                    "UniFi has no site {:?} (the first site is \"default\")",
                    self.cfg.site
                ))
            })?;
        let mut devices: Vec<Device> = self
            .list(http, &key, &["sites", site.id.as_str(), "devices"])
            .await?;
        devices.retain(|d| !d.id.is_empty());
        Ok(Inventory { site, devices })
    }

    /// The clients of the site (cached, for the search).
    pub async fn clients(&self, site: &Site) -> Result<Arc<Vec<Client>>, ProviderError> {
        self.clients
            .get(|| async {
                let key = self.key().await?;
                let mut list: Vec<Client> = self
                    .list(&self.http, &key, &["sites", site.id.as_str(), "clients"])
                    .await?;
                list.retain(|c| !c.id.is_empty());
                Ok(list)
            })
            .await
    }

    /// A page of the Network application: `<url>/network/<site>/<section>`.
    fn page(&self, site: &Site, section: &str) -> String {
        let mut url = self.cfg.url.as_url().clone();
        url.set_query(None);
        url.set_fragment(None);
        if let Ok(mut segments) = url.path_segments_mut() {
            segments
                .pop_if_empty()
                .extend(["network", site.reference(), section]);
        }
        url.to_string()
    }

    fn open(&self, target: String) -> Action {
        Action::new(
            "open",
            self.ctx.tr("In UniFi öffnen", "Open in UniFi"),
            Risk::Safe,
            ActionKind::Open { target },
        )
    }

    fn copies(&self, mut item: Item, ip: Option<&str>, mac: Option<&str>) -> Item {
        if let Some(ip) = present(ip) {
            item = item.keyword(ip.to_owned()).action(Action::copy(
                "copy-ip",
                self.ctx.tr("IP-Adresse kopieren", "Copy IP address"),
                ip.to_owned(),
            ));
        }
        if let Some(mac) = present(mac) {
            item = item.keyword(mac.to_owned()).action(Action::copy(
                "copy-mac",
                self.ctx.tr("MAC-Adresse kopieren", "Copy MAC address"),
                mac.to_owned(),
            ));
        }
        item
    }

    fn device_item(&self, inv: &Inventory, d: &Device) -> Item {
        let ctx = &self.ctx;
        let state = d.state_text(ctx);
        let mut parts = vec![d.kind(ctx).to_owned()];
        parts.extend(present(d.model.as_deref()).map(str::to_owned));
        parts.extend(present(d.ip_address.as_deref()).map(str::to_owned));
        let tone = match d.health() {
            Some(Health::Ok) => Tone::Ok,
            Some(Health::Degraded) => Tone::Warning,
            Some(Health::Down) => Tone::Error,
            _ => Tone::Neutral,
        };
        let mut item = Item::new(format!("device/{}", d.id), d.label())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin(
                if d.is_access_point() {
                    "wifi"
                } else {
                    "network"
                }
                .to_owned(),
            ))
            .badge(Badge::new(state.clone(), tone))
            .action(self.open(self.page(&inv.site, "devices")));
        if let Some(m) = present(d.model.as_deref()) {
            item = item.keyword(m.to_owned());
        }
        if d.state() == "ONLINE" {
            item = item.action(Action::invoke(
                RESTART,
                ctx.tr("Neu starten", "Restart"),
                Risk::Dangerous,
                json!({ "id": d.id }),
            ));
        }
        let item = self.copies(item, d.ip_address.as_deref(), d.mac_address.as_deref());
        let mut rows = vec![(ctx.tr("Typ", "Type").to_owned(), d.kind(ctx).to_owned())];
        let mut row = |k: &str, v: Option<&str>| {
            if let Some(v) = present(v) {
                rows.push((k.to_owned(), v.to_owned()));
            }
        };
        row(ctx.tr("Modell", "Model"), d.model.as_deref());
        row(ctx.tr("Zustand", "State"), Some(&state));
        row("IP", d.ip_address.as_deref());
        row("MAC", d.mac_address.as_deref());
        row("Firmware", d.firmware_version.as_deref());
        item.preview(Preview::Table(rows))
    }

    fn client_item(&self, inv: &Inventory, c: &Client) -> Item {
        let ctx = &self.ctx;
        let kind = match present(c.kind.as_deref())
            .map(str::to_ascii_uppercase)
            .as_deref()
        {
            Some("WIRED") => ctx.tr("kabelgebunden", "wired").to_owned(),
            Some("WIRELESS") => ctx.tr("WLAN", "wireless").to_owned(),
            Some("VPN") => "VPN".to_owned(),
            Some("TELEPORT") => "Teleport".to_owned(),
            Some(other) => other.to_ascii_lowercase(),
            None => String::new(),
        };
        let uplink = inv.device_name(c.uplink_device_id.as_deref());
        let mut parts = vec![ctx.tr("Client", "Client").to_owned()];
        if !kind.is_empty() {
            parts.push(kind.clone());
        }
        parts.extend(present(c.ip_address.as_deref()).map(str::to_owned));
        if let Some(u) = uplink {
            parts.push(format!("{} {u}", ctx.tr("über", "via")));
        }
        let mut item = Item::new(format!("client/{}", c.id), c.label())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("monitor".to_owned()))
            .action(self.open(self.page(&inv.site, "clients")));
        if let Some(u) = uplink {
            item = item.keyword(u.to_owned());
        }
        let item = self.copies(item, c.ip_address.as_deref(), c.mac_address.as_deref());
        let mut rows = Vec::new();
        let mut row = |k: &str, v: Option<&str>| {
            if let Some(v) = present(v) {
                rows.push((k.to_owned(), v.to_owned()));
            }
        };
        row(ctx.tr("Verbindung", "Connection"), Some(&kind));
        row("IP", c.ip_address.as_deref());
        row("MAC", c.mac_address.as_deref());
        row(ctx.tr("Verbunden über", "Connected via"), uplink);
        item.preview(Preview::Table(rows))
    }
}

/// The search provider of a UniFi Network application.
#[derive(Debug, Clone)]
pub struct UnifiProvider(pub Arc<Unifi>);

#[async_trait]
impl Provider for UnifiProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let u = &self.0;
        let inv = u.inventory().await?;
        // A client list that cannot be read leaves the devices.
        let clients = match u.clients(&inv.site).await {
            Ok(c) => Some(c),
            Err(e) => {
                tracing::debug!(error = %e, "UniFi clients not readable");
                None
            }
        };
        // A list whose last fetch (or poll) failed shows what the console said before; the
        // other is fresh.
        let mut out = common::mark_stale(
            inv.devices.iter().map(|d| u.device_item(&inv, d)).collect(),
            u.cache.stale(),
            &u.ctx,
        );
        if let Some(clients) = &clients {
            out.extend(common::mark_stale(
                clients.iter().map(|c| u.client_item(&inv, c)).collect(),
                u.clients.stale(),
                &u.ctx,
            ));
        }
        Ok(out)
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let u = &self.0;
        if command != RESTART {
            return Err(ProviderError::invalid(format!(
                "unknown action {command:?}"
            )));
        }
        let inv = u.inventory().await?;
        let d = item_id
            .strip_prefix("device/")
            .and_then(|id| inv.devices.iter().find(|d| d.id == id))
            .ok_or_else(|| ProviderError::invalid(format!("{item_id} is no longer in UniFi")))?;
        if args.get("id").and_then(Value::as_str) != Some(d.id.as_str()) {
            return Err(ProviderError::invalid(
                "the action does not belong to this device",
            ));
        }
        let key = u.key().await?;
        let url = u.api_url(&["sites", &inv.site.id, "devices", &d.id, "actions"])?;
        let req = u.auth(
            &u.http,
            &key,
            u.http
                .request_url(Method::POST, url)
                .json(&json!({ "action": "RESTART" })),
        )?;
        u.guard.note(&key, u.http.send(req).await)?;
        u.cache.invalidate();
        let msg = if u.ctx.german {
            format!("{}: Neustart angefordert", d.label())
        } else {
            format!("{}: restart requested", d.label())
        };
        Ok(ActionOutcome::message(msg).refreshed())
    }
}

#[async_trait]
impl StatusSource for Unifi {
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
        // The status asks now for the devices (once, without retries); the search keeps the
        // last answer.
        let inv = self.cache.get_fresh(|| self.fetch(&self.check)).await?;
        let ctx = &self.ctx;
        let url = self.page(&inv.site, "devices");
        let mut out = Vec::new();
        for d in &inv.devices {
            let Some(health) = d.health() else { continue };
            let mut detail = vec![d.kind(ctx).to_owned(), d.state_text(ctx)];
            if health == Health::Ok
                && let Some(ip) = present(d.ip_address.as_deref())
            {
                detail.push(ip.to_owned());
            }
            out.push(
                Check::new(format!("device/{}", d.id), d.label(), health)
                    .detail(detail.join(" · "))
                    .url(url.clone()),
            );
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{body_json, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const KEY: &str = "unifi-api-key-0001";

    const SITES: &str = r#"{"offset":0,"limit":200,"count":2,"totalCount":2,"data":[
        {"id":"88f7af54-98f8-306a-a1c7-c9349722b1f6","internalReference":"default","name":"Default"},
        {"id":"0b1c2d3e-0000-0000-0000-000000000002","internalReference":"lab","name":"Lab"}
    ]}"#;
    const SITE: &str = "88f7af54-98f8-306a-a1c7-c9349722b1f6";

    const DEVICES: &str = r#"{"offset":0,"limit":200,"count":4,"totalCount":4,"data":[
        {"id":"dev-gw","name":"Gateway","model":"UCG Ultra","macAddress":"00:00:5e:00:53:10","ipAddress":"192.0.2.1","state":"ONLINE","features":["switching"],"interfaces":["ports"]},
        {"id":"dev-ap1","name":"AP Living room","model":"U6 Pro","macAddress":"00:00:5e:00:53:11","ipAddress":"192.0.2.11","state":"ONLINE","features":["accessPoint"],"interfaces":["radios"]},
        {"id":"dev-ap2","name":"AP Garden","model":"U6 Mesh","macAddress":"00:00:5e:00:53:12","ipAddress":"192.0.2.12","state":"OFFLINE","features":{"accessPoint":{}}},
        {"id":"dev-new","name":"","model":"USW Flex Mini","macAddress":"00:00:5e:00:53:13","state":"PENDING_ADOPTION","features":["switching"]},
        {"id":"dev-upd","name":"Switch office","model":"USW Lite 8","state":"UPDATING","features":["switching"]}
    ]}"#;

    const CLIENTS: &str = r#"{"offset":0,"limit":200,"count":2,"totalCount":2,"data":[
        {"id":"cl-1","name":"laptop","type":"WIRELESS","ipAddress":"192.0.2.50","macAddress":"00:00:5e:00:53:50","connectedAt":"2026-10-15T08:00:00Z","uplinkDeviceId":"dev-ap1"},
        {"id":"cl-2","name":null,"type":"WIRED","ipAddress":"192.0.2.60","macAddress":"00:00:5e:00:53:60"}
    ]}"#;

    async fn instance(german: bool, site: &str) -> (MockServer, UnifiProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/unifi", &SecretString::new(KEY), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let toml = format!(
            "[[integrations.unifi]]\nname = \"net\"\nurl = \"{}\"\napi_key = \"credman:scry/unifi\"\n{site}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .unifi
            .remove(0);
        (server, UnifiProvider(Unifi::new(cfg, ctx).unwrap()))
    }

    async fn setup(german: bool) -> (MockServer, UnifiProvider) {
        instance(german, "").await
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("unifi {text}"),
            text: text.into(),
            keyword: Some("unifi".into()),
            generation: 1,
        }
    }

    async fn mock_get(server: &MockServer, p: &str, body: &str) {
        Mock::given(method("GET"))
            .and(path(format!("/proxy/network/integration/v1/{p}")))
            .and(header("X-API-KEY", KEY))
            .and(query_param("limit", "200"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
            .mount(server)
            .await;
    }

    async fn mock_lists(server: &MockServer) {
        mock_get(server, "sites", SITES).await;
        mock_get(server, &format!("sites/{SITE}/devices"), DEVICES).await;
        mock_get(server, &format!("sites/{SITE}/clients"), CLIENTS).await;
    }

    fn action_ids(item: &Item) -> Vec<&str> {
        item.actions.iter().map(|a| a.id.as_str()).collect()
    }

    #[tokio::test]
    async fn lists_devices_and_clients_of_the_site() {
        let (server, p) = setup(true).await;
        mock_lists(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "device/dev-gw",
                "device/dev-ap1",
                "device/dev-ap2",
                "device/dev-new",
                "device/dev-upd",
                "client/cl-1",
                "client/cl-2"
            ]
        );
        let by_id = |id: &str| items.iter().find(|i| i.id == id).unwrap();
        let ap = by_id("device/dev-ap1");
        assert_eq!(ap.title, "AP Living room");
        assert_eq!(
            ap.subtitle.as_deref(),
            Some("Access Point · U6 Pro · 192.0.2.11")
        );
        assert_eq!(ap.badges, [Badge::new("online", Tone::Ok)]);
        assert_eq!(
            action_ids(ap),
            ["open", "device.restart", "copy-ip", "copy-mac"]
        );
        assert_eq!(ap.actions[1].risk, Risk::Dangerous);
        assert!(matches!(
            &ap.actions[0].kind,
            ActionKind::Open { target } if *target == format!("{}/network/default/devices", server.uri())
        ));
        let garden = by_id("device/dev-ap2");
        assert_eq!(
            action_ids(garden),
            ["open", "copy-ip", "copy-mac"],
            "offline: no restart"
        );
        assert_eq!(garden.badges[0].tone, Tone::Error);
        assert_eq!(by_id("device/dev-new").title, "00:00:5e:00:53:13");
        assert_eq!(
            by_id("device/dev-gw").subtitle.as_deref(),
            Some("Switch · UCG Ultra · 192.0.2.1")
        );

        let laptop = by_id("client/cl-1");
        assert_eq!(
            laptop.subtitle.as_deref(),
            Some("Client · WLAN · 192.0.2.50 · über AP Living room")
        );
        assert_eq!(action_ids(laptop), ["open", "copy-ip", "copy-mac"]);
        assert!(matches!(
            &laptop.actions[0].kind,
            ActionKind::Open { target } if target.ends_with("/network/default/clients")
        ));
        assert_eq!(by_id("client/cl-2").title, "192.0.2.60");

        assert_eq!(p.info().keyword.as_deref(), Some("unifi"));
        let _ = p.search(&q("ap")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 3, "cached");
    }

    #[tokio::test]
    async fn the_site_is_found_by_reference_name_or_id() {
        for site in [
            "site = \"lab\"\n",
            "site = \"Lab\"\n",
            "site = \"0b1c2d3e-0000-0000-0000-000000000002\"\n",
        ] {
            let (server, p) = instance(false, site).await;
            mock_get(&server, "sites", SITES).await;
            mock_get(
                &server,
                "sites/0b1c2d3e-0000-0000-0000-000000000002/devices",
                DEVICES,
            )
            .await;
            mock_get(
                &server,
                "sites/0b1c2d3e-0000-0000-0000-000000000002/clients",
                CLIENTS,
            )
            .await;
            let items = p.search(&q("")).await.unwrap();
            assert_eq!(items.len(), 7, "{site}");
            assert!(matches!(
                &items[0].actions[0].kind,
                ActionKind::Open { target } if target.ends_with("/network/lab/devices")
            ));
        }
        let (server, p) = instance(false, "site = \"nowhere\"\n").await;
        mock_get(&server, "sites", SITES).await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Config);
        assert!(e.message.contains("nowhere"), "{e}");
    }

    #[tokio::test]
    async fn long_lists_are_read_page_by_page() {
        let (server, p) = setup(false).await;
        mock_get(&server, "sites", SITES).await;
        mock_get(
            &server,
            &format!("sites/{SITE}/devices"),
            r#"{"data":[],"totalCount":0}"#,
        )
        .await;
        let client = |i: usize| json!({"id": format!("cl-{i}"), "name": format!("host-{i}")});
        let first: Vec<Value> = (0..200).map(client).collect();
        let second: Vec<Value> = (200..250).map(client).collect();
        for (offset, data) in [("0", first), ("200", second)] {
            Mock::given(method("GET"))
                .and(path(format!(
                    "/proxy/network/integration/v1/sites/{SITE}/clients"
                )))
                .and(query_param("offset", offset))
                .respond_with(ResponseTemplate::new(200).set_body_json(
                    json!({"offset": offset, "limit": 200, "totalCount": 250, "data": data}),
                ))
                .expect(1)
                .mount(&server)
                .await;
        }
        assert_eq!(p.search(&q("")).await.unwrap().len(), 250);
    }

    #[tokio::test]
    async fn restart_posts_the_action_to_the_device() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        Mock::given(method("POST"))
            .and(path(format!(
                "/proxy/network/integration/v1/sites/{SITE}/devices/dev-ap1/actions"
            )))
            .and(header("X-API-KEY", KEY))
            .and(body_json(json!({"action": "RESTART"})))
            .respond_with(ResponseTemplate::new(200).set_body_raw("{}", "application/json"))
            .expect(1)
            .mount(&server)
            .await;
        let out = p
            .execute("device/dev-ap1", RESTART, &json!({"id": "dev-ap1"}))
            .await
            .unwrap();
        assert_eq!(
            out.message.as_deref(),
            Some("AP Living room: restart requested")
        );
        assert!(out.refresh);
        for (id, cmd, args) in [
            ("device/dev-ap1", RESTART, json!({"id": "dev-gw"})),
            ("device/dev-ap1", RESTART, json!({})),
            ("device/gone", RESTART, json!({"id": "gone"})),
            ("client/cl-1", RESTART, json!({"id": "cl-1"})),
            ("device/dev-ap1", "device.adopt", json!({"id": "dev-ap1"})),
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
    async fn status_reports_adopted_devices() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        assert_eq!(by_id("device/dev-gw").health, Health::Ok);
        assert_eq!(
            by_id("device/dev-ap1").detail.as_deref(),
            Some("Access point · online · 192.0.2.11")
        );
        let garden = by_id("device/dev-ap2");
        assert_eq!(garden.health, Health::Down);
        assert_eq!(garden.detail.as_deref(), Some("Access point · offline"));
        assert_eq!(by_id("device/dev-upd").health, Health::Degraded);
        assert!(
            !checks.iter().any(|c| c.id == "device/dev-new"),
            "not adopted"
        );
        assert_eq!(checks.len(), 4);
        assert_eq!(p.0.id(), "unifi.net");
        // The status asks for the site and its devices, not for the clients.
        let asked: Vec<String> = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|r| r.url.path().to_owned())
            .collect();
        assert_eq!(asked.len(), 2, "{asked:?}");
        assert!(asked.iter().all(|p| !p.ends_with("/clients")));
    }

    #[tokio::test]
    async fn a_client_list_that_fails_leaves_the_devices() {
        let (server, p) = setup(false).await;
        mock_get(&server, "sites", SITES).await;
        mock_get(&server, &format!("sites/{SITE}/devices"), DEVICES).await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/proxy/network/integration/v1/sites/{SITE}/clients"
            )))
            .respond_with(ResponseTemplate::new(400))
            .mount(&server)
            .await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 5, "the devices");
        assert!(items.iter().all(|i| i.id.starts_with("device/")));
        assert_eq!(p.0.poll().await.unwrap().len(), 4);
    }

    /// Only the list that shows an old answer is stale: clients that fail after an answer are
    /// marked, the devices read anew are not; a failed poll marks the devices only.
    #[tokio::test]
    async fn only_the_list_with_an_old_answer_is_stale() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 7);
        server.reset().await;
        mock_get(&server, "sites", SITES).await;
        mock_get(&server, &format!("sites/{SITE}/devices"), DEVICES).await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/proxy/network/integration/v1/sites/{SITE}/clients"
            )))
            .respond_with(ResponseTemplate::new(502))
            .mount(&server)
            .await;
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        let stale = |i: &Item| i.badges.iter().any(|b| b.text == "stale");
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 7, "the clients of before");
        for i in &items {
            assert_eq!(stale(i), i.id.starts_with("client/"), "{}", i.id);
        }
        // The poll cannot read the devices: now they are stale, the clients still are.
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        assert!(p.0.poll().await.is_err());
        let items = p.search(&q("")).await.unwrap();
        assert!(items.iter().all(stale));
        // Devices read anew, clients still failing: the devices are fresh again.
        server.reset().await;
        mock_get(&server, "sites", SITES).await;
        mock_get(&server, &format!("sites/{SITE}/devices"), DEVICES).await;
        assert!(p.0.poll().await.is_ok());
        let items = p.search(&q("")).await.unwrap();
        for i in &items {
            assert_eq!(stale(i), i.id.starts_with("client/"), "{}", i.id);
        }
    }

    #[tokio::test]
    async fn rejected_keys_and_failures_are_reported_without_the_secret() {
        let (server, p) = setup(false).await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401).set_body_string(format!("invalid key {KEY}")))
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(!e.message.contains(KEY), "{}", e.message);
        // The rejected key is not sent again at once: the poll answers with the rejection.
        let sent = server.received_requests().await.unwrap().len();
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(e.message.contains("as soon as the API key changes"), "{e}");
        assert_eq!(server.received_requests().await.unwrap().len(), sent);
        let (server, p) = setup(false).await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503).set_body_string(format!("down {KEY}")))
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable);
        assert!(!format!("{e:?}").contains(KEY));
    }

    #[tokio::test]
    async fn search_keeps_the_last_lists_while_the_console_fails() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 7);
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(502))
            .mount(&server)
            .await;
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        assert_eq!(p.search(&q("")).await.unwrap().len(), 7, "the last lists");
        assert!(p.0.poll().await.is_err());
    }

    #[tokio::test]
    async fn a_slow_console_is_reported_as_unavailable() {
        let (server, p) = instance(false, "timeout = \"1s\"\n").await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(SITES, "application/json")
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
            .respond_with(ResponseTemplate::new(401).set_body_string("invalid key"))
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
            .write("scry/unifi", &SecretString::new("unifi-key-0003"), None)
            .unwrap();
        assert!(p.search(&q("")).await.is_err());
        assert!(server.received_requests().await.unwrap().len() > second);
    }
}
