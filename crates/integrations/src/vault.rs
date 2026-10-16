//! HashiCorp Vault: the seal state of a server, from `GET /v1/sys/health` (no token needed).
//!
//! Vault answers the health endpoint with a status code per state: 200 active, 429 standby,
//! 472 disaster-recovery secondary, 473 performance standby, 501 not initialised, 503 sealed.
//! Scry asks it to answer 200 in every state (`standbyok`, `sealedcode`, … in the query) and
//! reads the state from the JSON body, so no state looks like a failed request; should a server
//! (or a proxy in front of it) still answer with one of these codes, the code decides.
//! Search: the server as one result that opens its web interface. Status: sealed is down, not
//! initialised is degraded, active and every kind of standby are ok.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use scry_config::integrations::VaultServerConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query,
    Risk, Tone,
};
use scry_net::{Http, header};
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;

use crate::common::{self, Cache, Ctx, Kind};

pub const KIND: Kind = Kind {
    key: "vault",
    label: "Vault",
    keyword: "vault",
    icon: "key",
    timeout: Duration::from_secs(5),
    poll: Duration::from_secs(30),
    inventory_ttl: Duration::from_secs(15),
    actions: false,
};

/// The health request: every state answers 200, the body says which one it is.
const HEALTH_PATH: &str = "v1/sys/health?standbyok=true&perfstandbyok=true&sealedcode=200&uninitcode=200&drsecondarycode=200&performancestandbycode=200";

/// The body of `sys/health` (only the fields Scry reads).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct RawHealth {
    initialized: Option<bool>,
    sealed: Option<bool>,
    standby: Option<bool>,
    performance_standby: Option<bool>,
    /// `disabled`, `primary`, `secondary`, `bootstrapping`, …
    replication_dr_mode: Option<String>,
    version: Option<String>,
    cluster_name: Option<String>,
}

/// The state of a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seal {
    Active,
    Standby,
    PerformanceStandby,
    /// A disaster-recovery secondary: replicates, answers no requests.
    DrSecondary,
    NotInitialized,
    Sealed,
}

impl Seal {
    /// The state a health status code stands for (Vault's defaults).
    pub fn from_status(code: u16) -> Option<Self> {
        Some(match code {
            200 => Self::Active,
            429 => Self::Standby,
            472 => Self::DrSecondary,
            473 => Self::PerformanceStandby,
            501 => Self::NotInitialized,
            503 => Self::Sealed,
            _ => return None,
        })
    }

    fn from_body(h: &RawHealth) -> Self {
        if h.initialized == Some(false) {
            Self::NotInitialized
        } else if h.sealed == Some(true) {
            Self::Sealed
        } else if h.replication_dr_mode.as_deref() == Some("secondary") {
            Self::DrSecondary
        } else if h.performance_standby == Some(true) {
            Self::PerformanceStandby
        } else if h.standby == Some(true) {
            Self::Standby
        } else {
            Self::Active
        }
    }

    /// Sealed is down, not initialised degraded; active and standby servers are fine.
    pub fn health(self) -> Health {
        match self {
            Self::Sealed => Health::Down,
            Self::NotInitialized => Health::Degraded,
            Self::Active | Self::Standby | Self::PerformanceStandby | Self::DrSecondary => {
                Health::Ok
            }
        }
    }

    fn text(self, ctx: &Ctx) -> &'static str {
        match self {
            Self::Active => ctx.tr("aktiv", "active"),
            Self::Standby => ctx.tr("Standby", "standby"),
            Self::PerformanceStandby => ctx.tr("Performance-Standby", "performance standby"),
            Self::DrSecondary => ctx.tr("DR-Secondary", "DR secondary"),
            Self::NotInitialized => ctx.tr("nicht initialisiert", "not initialised"),
            Self::Sealed => ctx.tr("versiegelt", "sealed"),
        }
    }

    fn tone(self) -> Tone {
        match self {
            Self::Active => Tone::Ok,
            Self::Standby | Self::PerformanceStandby | Self::DrSecondary => Tone::Info,
            Self::NotInitialized => Tone::Warning,
            Self::Sealed => Tone::Error,
        }
    }
}

/// What the server said about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub seal: Seal,
    pub version: Option<String>,
    pub cluster: Option<String>,
}

/// A Vault server: search provider and status source.
pub struct VaultServer {
    cfg: VaultServerConfig,
    /// Without retries: a sealed or absent server should show at once.
    http: Http,
    ctx: Ctx,
    cache: Cache<State>,
}

impl std::fmt::Debug for VaultServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultServer")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl VaultServer {
    pub fn new(cfg: VaultServerConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let http = common::check_http(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// The seal state (cached briefly for the search).
    pub async fn state(&self) -> Result<Arc<State>, ProviderError> {
        self.cache.get(|| self.fetch()).await
    }

    async fn fetch(&self) -> Result<State, ProviderError> {
        let req = self
            .http
            .get(HEALTH_PATH)?
            .header(header::ACCEPT, "application/json");
        match self.http.json::<RawHealth>(req).await {
            Ok(h) => Ok(State {
                seal: Seal::from_body(&h),
                version: h.version.filter(|v| !v.trim().is_empty()),
                cluster: h.cluster_name.filter(|v| !v.trim().is_empty()),
            }),
            // A server that ignores the query still names its state by the code.
            Err(e) => match e.http_status().and_then(Seal::from_status) {
                Some(seal) if seal != Seal::Active => Ok(State {
                    seal,
                    version: None,
                    cluster: None,
                }),
                _ => Err(e.into()),
            },
        }
    }

    /// The web interface (`<url>/ui/`).
    fn ui_url(&self) -> String {
        self.http
            .url("ui/")
            .map(String::from)
            .unwrap_or_else(|_| self.cfg.url.to_string())
    }

    fn title(&self) -> String {
        common::display_name(&KIND, &self.cfg.name)
    }

    fn item(&self, state: Option<&State>) -> Item {
        let ctx = &self.ctx;
        let url = self.cfg.url.to_string();
        let mut parts = vec![url.clone()];
        let mut rows = vec![(ctx.tr("Adresse", "Address").to_owned(), url.clone())];
        let mut item = Item::new("server", self.title())
            .icon(Icon::Builtin(KIND.icon.to_owned()))
            .action(Action::new(
                "open",
                ctx.tr("Vault öffnen", "Open Vault"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.ui_url(),
                },
            ))
            .action(Action::copy(
                "copy-url",
                ctx.tr("Adresse kopieren", "Copy address"),
                url,
            ))
            .keyword("vault")
            .keyword("seal");
        match state {
            Some(s) => {
                item = item.badge(Badge::new(s.seal.text(ctx), s.seal.tone()));
                rows.push(("Status".to_owned(), s.seal.text(ctx).to_owned()));
                if let Some(v) = &s.version {
                    parts.push(format!("v{}", v.trim_start_matches('v')));
                    rows.push(("Version".to_owned(), v.clone()));
                }
                if let Some(c) = &s.cluster {
                    item = item.keyword(c.clone());
                    rows.push(("Cluster".to_owned(), c.clone()));
                }
            }
            None => {
                item = item.badge(Badge::new(
                    ctx.tr("nicht erreichbar", "unreachable"),
                    Tone::Error,
                ));
            }
        }
        item.subtitle(parts.join(" · "))
            .preview(Preview::Table(rows))
    }
}

/// The search provider of a Vault server.
#[derive(Debug, Clone)]
pub struct VaultProvider(pub Arc<VaultServer>);

#[async_trait]
impl Provider for VaultProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let v = &self.0;
        // The server stays a result while it cannot be asked: its web interface is the place
        // to look then.
        let state = match v.state().await {
            Ok(s) => Some(s),
            Err(e) => {
                tracing::debug!(error = %e, "Vault health not available");
                None
            }
        };
        let stale = state.is_some() && v.cache.stale();
        Ok(common::mark_stale(
            vec![v.item(state.as_deref())],
            stale,
            &v.ctx,
        ))
    }
}

#[async_trait]
impl StatusSource for VaultServer {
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
        // The status asks now; the search keeps the last answer (marked stale).
        let s = self.cache.get_fresh(|| self.fetch()).await?;
        let mut detail = s.seal.text(&self.ctx).to_owned();
        if let Some(v) = &s.version {
            detail.push_str(&format!(" · v{}", v.trim_start_matches('v')));
        }
        let title = s.cluster.clone().unwrap_or_else(|| self.title());
        Ok(vec![
            Check::new("seal", title, s.seal.health())
                .detail(detail)
                .url(self.ui_url()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{MemoryStore, Secrets};
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn health(initialized: bool, sealed: bool, standby: bool, extra: &str) -> String {
        format!(
            r#"{{"initialized":{initialized},"sealed":{sealed},"standby":{standby},"performance_standby":false,
                "replication_performance_mode":"disabled","replication_dr_mode":"disabled",
                "server_time_utc":1700000000,"version":"1.17.2","cluster_name":"vault-cluster-1"{extra}}}"#
        )
    }

    async fn setup(german: bool, extra: &str) -> (MockServer, VaultProvider) {
        let server = MockServer::start().await;
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german,
        };
        let toml = format!(
            "[[integrations.vault]]\nname = \"main\"\nurl = \"{}\"\n{extra}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .vault
            .remove(0);
        (server, VaultProvider(VaultServer::new(cfg, ctx).unwrap()))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("vault {text}"),
            text: text.into(),
            keyword: Some("vault".into()),
            generation: 1,
        }
    }

    async fn answer(server: &MockServer, status: u16, body: &str) {
        server.reset().await;
        Mock::given(method("GET"))
            .and(path("/v1/sys/health"))
            .and(query_param("standbyok", "true"))
            .and(query_param("sealedcode", "200"))
            .and(query_param("uninitcode", "200"))
            .respond_with(ResponseTemplate::new(status).set_body_raw(body, "application/json"))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn the_server_is_one_result_with_its_seal_state() {
        let (server, p) = setup(true, "").await;
        answer(&server, 200, &health(true, false, false, "")).await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.title, "Vault main");
        assert_eq!(item.badges, [Badge::new("aktiv", Tone::Ok)]);
        assert_eq!(
            item.subtitle.as_deref(),
            Some(format!("{}/ · v1.17.2", server.uri()).as_str())
        );
        assert!(matches!(
            &item.actions[0].kind,
            ActionKind::Open { target } if *target == format!("{}/ui/", server.uri())
        ));
        assert!(item.actions.iter().all(|a| a.risk == Risk::Safe));
        assert!(item.keywords.contains(&"vault-cluster-1".to_owned()));
        // No token is sent: the health endpoint needs none.
        let reqs = server.received_requests().await.unwrap();
        assert!(reqs[0].headers.get("authorization").is_none());
        assert!(reqs[0].headers.get("x-vault-token").is_none());
        assert_eq!(p.info().keyword.as_deref(), Some("vault"));
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn status_maps_every_state() {
        let (server, p) = setup(false, "").await;
        let cases = [
            (
                health(true, false, false, ""),
                Health::Ok,
                "active · v1.17.2",
            ),
            (
                health(true, false, true, ""),
                Health::Ok,
                "standby · v1.17.2",
            ),
            (
                health(true, false, true, "").replace(
                    "\"performance_standby\":false",
                    "\"performance_standby\":true",
                ),
                Health::Ok,
                "performance standby · v1.17.2",
            ),
            (
                health(true, false, true, "").replace(
                    "\"replication_dr_mode\":\"disabled\"",
                    "\"replication_dr_mode\":\"secondary\"",
                ),
                Health::Ok,
                "DR secondary · v1.17.2",
            ),
            (
                health(true, true, true, ""),
                Health::Down,
                "sealed · v1.17.2",
            ),
            (
                health(false, true, true, ""),
                Health::Degraded,
                "not initialised · v1.17.2",
            ),
        ];
        for (body, expected, detail) in cases {
            answer(&server, 200, &body).await;
            let checks = p.0.poll().await.unwrap();
            assert_eq!(checks.len(), 1);
            assert_eq!(checks[0].health, expected, "{detail}");
            assert_eq!(checks[0].detail.as_deref(), Some(detail));
            assert_eq!(checks[0].title, "vault-cluster-1");
            assert_eq!(
                checks[0].url.as_deref(),
                Some(format!("{}/ui/", server.uri()).as_str())
            );
        }
    }

    #[tokio::test]
    async fn health_codes_decide_when_the_query_is_ignored() {
        let (server, p) = setup(false, "").await;
        for (code, expected) in [
            (503, Health::Down),
            (501, Health::Degraded),
            (429, Health::Ok),
            (472, Health::Ok),
            (473, Health::Ok),
        ] {
            answer(&server, code, r#"{"errors":[]}"#).await;
            let checks = p.0.poll().await.unwrap();
            assert_eq!(checks[0].health, expected, "HTTP {code}");
            assert_eq!(checks[0].title, "Vault main");
        }
        // Anything else is a failed poll, not a state.
        answer(&server, 500, "internal error").await;
        assert!(p.0.poll().await.is_err());
        answer(&server, 404, "").await;
        assert!(p.0.poll().await.is_err());
        answer(&server, 200, "not json").await;
        assert!(p.0.poll().await.is_err());
    }

    #[tokio::test]
    async fn an_unreachable_server_stays_a_result_but_fails_the_poll() {
        let (server, p) = setup(false, "timeout = \"1s\"\n").await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(health(true, false, false, ""), "application/json")
                    .set_delay(Duration::from_secs(5)),
            )
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable, "{e}");
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items[0].badges[0].text, "unreachable");
        assert_eq!(items[0].actions[0].id, "open");
    }

    #[tokio::test]
    async fn search_keeps_the_last_state_while_the_server_fails() {
        let (server, p) = setup(false, "").await;
        answer(&server, 200, &health(true, false, false, "")).await;
        assert_eq!(p.search(&q("")).await.unwrap()[0].badges[0].text, "active");
        answer(&server, 500, "").await;
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        assert_eq!(
            p.search(&q("")).await.unwrap()[0].badges[0].text,
            "active",
            "the last state"
        );
        assert!(p.0.poll().await.is_err(), "the status is never stale");
        let item = &p.search(&q("")).await.unwrap()[0];
        assert_eq!(item.badges[0].text, "active");
        assert!(
            item.badges.iter().any(|b| b.text == "stale"),
            "{:?}",
            item.badges
        );
    }

    #[test]
    fn status_codes() {
        assert_eq!(Seal::from_status(503), Some(Seal::Sealed));
        assert_eq!(Seal::from_status(418), None);
        assert_eq!(Seal::Standby.health(), Health::Ok);
    }
}
