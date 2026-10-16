//! Docker: the containers of one host, through a read-only socket proxy (Docker Engine API).
//!
//! `GET /containers/json?all=1` lists the containers; it is cached briefly. The paths carry no
//! API version: the fields read here are the same in every version, and a fixed version would
//! stop working once an engine drops it. The access is read only, so there is no action that
//! changes a container: results open the logs (with `logs_url`) and copy the name or id.
//! Status: containers that are unhealthy (degraded: they run, but their health check fails, as
//! Komodo reports an unhealthy stack), restarting or dead (down), and one check with how many
//! run.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use scry_config::integrations::DockerConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query,
    Risk, Tone,
};
use scry_net::Http;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;

use crate::common::{self, Cache, Ctx, Kind, nullable, present};

pub const KIND: Kind = Kind {
    key: "docker",
    label: "Docker",
    keyword: "dk",
    icon: "container",
    timeout: Duration::from_secs(8),
    poll: Duration::from_secs(30),
    inventory_ttl: Duration::from_secs(10),
    actions: false,
};

const PROJECT_LABEL: &str = "com.docker.compose.project";
const SERVICE_LABEL: &str = "com.docker.compose.service";

/// One entry of `GET /containers/json`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Container {
    #[serde(deserialize_with = "nullable")]
    pub id: String,
    /// With a leading `/` (`/photos_server`).
    #[serde(deserialize_with = "nullable")]
    pub names: Vec<String>,
    pub image: Option<String>,
    /// `running`, `exited`, `restarting`, `paused`, `dead`, `created`, `removing`.
    pub state: Option<String>,
    /// For people: `Up 3 hours (healthy)`, `Exited (0) 2 days ago`.
    pub status: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub labels: BTreeMap<String, String>,
}

/// The result of a container's health check, as its status shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerHealth {
    Healthy,
    Unhealthy,
    Starting,
}

impl Container {
    /// The name without the leading `/`; the short id when it has none.
    pub fn name(&self) -> &str {
        // Legacy links add names like `/other/alias`; the own name has a single slash.
        let own = self
            .names
            .iter()
            .find(|n| !n.trim_start_matches('/').contains('/'))
            .or_else(|| self.names.first())
            .map(|n| n.trim_start_matches('/'))
            .filter(|n| !n.is_empty());
        own.unwrap_or_else(|| self.short_id())
    }

    /// The first 12 characters of the id, as `docker ps` shows it.
    pub fn short_id(&self) -> &str {
        self.id.get(..12).unwrap_or(&self.id)
    }

    /// The state in lower case; `unknown` when it is missing.
    fn state(&self) -> String {
        present(self.state.as_deref())
            .unwrap_or("unknown")
            .to_ascii_lowercase()
    }

    pub fn health(&self) -> Option<ContainerHealth> {
        let s = self.status.as_deref()?.to_ascii_lowercase();
        if s.contains("(unhealthy)") {
            Some(ContainerHealth::Unhealthy)
        } else if s.contains("(health: starting)") {
            Some(ContainerHealth::Starting)
        } else if s.contains("(healthy)") {
            Some(ContainerHealth::Healthy)
        } else {
            None
        }
    }

    pub fn project(&self) -> Option<&str> {
        present(self.labels.get(PROJECT_LABEL).map(String::as_str))
    }

    pub fn service(&self) -> Option<&str> {
        present(self.labels.get(SERVICE_LABEL).map(String::as_str))
    }

    /// The image, with a bare digest shortened (`sha256:0123456789ab`).
    fn image_label(&self) -> Option<String> {
        let image = present(self.image.as_deref())?;
        Some(match image.strip_prefix("sha256:") {
            Some(digest) => format!("sha256:{}", digest.get(..12).unwrap_or(digest)),
            None => image.to_owned(),
        })
    }

    /// How bad it is, if it is a problem at all: restarting or dead is down, a running
    /// container whose health check fails is degraded (it still answers, perhaps not fully).
    /// Stopped containers are none: they are stopped on purpose.
    fn problem(&self) -> Option<Health> {
        match (self.state().as_str(), self.health()) {
            ("restarting" | "dead", _) => Some(Health::Down),
            (_, Some(ContainerHealth::Unhealthy)) => Some(Health::Degraded),
            _ => None,
        }
    }
}

/// The parts of `GET /info` that are used.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct EngineInfo {
    /// Host name of the engine.
    pub name: Option<String>,
    pub server_version: Option<String>,
    pub containers: Option<u64>,
    pub containers_running: Option<u64>,
}

/// Percent-encodes everything but the unreserved characters of RFC 3986, so a value fits into
/// any part of a URL.
fn encode(value: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Every container with an id.
async fn fetch(http: &Http) -> Result<Vec<Container>, ProviderError> {
    let mut list: Vec<Container> = http.get_json("containers/json?all=1").await?;
    list.retain(|c| !c.id.is_empty());
    Ok(list)
}

/// A Docker host: search provider and status source.
pub struct Docker {
    cfg: DockerConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Vec<Container>>,
}

impl std::fmt::Debug for Docker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Docker")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Docker {
    pub fn new(cfg: DockerConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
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

    /// Every container, stopped ones included (cached).
    pub async fn containers(&self) -> Result<Arc<Vec<Container>>, ProviderError> {
        self.cache.get(|| fetch(&self.http)).await
    }

    /// The engine's counts (not cached; only the status asks, once).
    pub async fn info(&self) -> Result<EngineInfo, ProviderError> {
        Ok(self.check.get_json("info").await?)
    }

    /// The logs page of a container: `logs_url` with `{name}`, `{short_id}` and `{id}` filled in
    /// (Dozzle links use the 12-character short id).
    fn logs_url(&self, c: &Container) -> Option<String> {
        let template = self.cfg.logs_url.as_deref()?;
        let filled = template
            .replace("{name}", &encode(c.name()))
            .replace("{short_id}", &encode(c.short_id()))
            .replace("{id}", &encode(&c.id));
        url::Url::parse(&filled)
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .map(|u| u.to_string())
    }

    fn badge(&self, c: &Container) -> Badge {
        let state = c.state();
        let (de, en, tone) = match (state.as_str(), c.health()) {
            ("running", Some(ContainerHealth::Unhealthy)) => {
                ("ungesund", "unhealthy", Tone::Warning)
            }
            ("running", Some(ContainerHealth::Starting)) => ("startet", "starting", Tone::Info),
            ("running", Some(ContainerHealth::Healthy)) => ("gesund", "healthy", Tone::Ok),
            ("running", None) => ("läuft", "running", Tone::Ok),
            ("restarting", _) => ("startet neu", "restarting", Tone::Error),
            ("paused", _) => ("pausiert", "paused", Tone::Warning),
            ("exited", _) => ("beendet", "exited", Tone::Neutral),
            ("created", _) => ("erstellt", "created", Tone::Neutral),
            ("removing", _) => ("wird entfernt", "removing", Tone::Info),
            ("dead", _) => ("tot", "dead", Tone::Error),
            (other, _) => (other, other, Tone::Neutral),
        };
        Badge::new(self.ctx.tr(de, en), tone)
    }

    fn item(&self, c: &Container) -> Item {
        let ctx = &self.ctx;
        let name = c.name();
        let image = c.image_label();
        let mut parts = Vec::new();
        if let Some(p) = c.project() {
            parts.push(p.to_owned());
        }
        if let Some(i) = &image {
            parts.push(i.clone());
        }
        if let Some(s) = present(c.status.as_deref()) {
            parts.push(s.to_owned());
        }
        let mut item = Item::new(format!("container/{name}"), name)
            .icon(Icon::Builtin(KIND.icon.to_owned()))
            .badge(self.badge(c));
        if !parts.is_empty() {
            item = item.subtitle(parts.join(" · "));
        }
        if let Some(p) = c.project() {
            item = item.keyword(p.to_owned());
        }
        if let Some(s) = c.service() {
            item = item.keyword(s.to_owned());
        }
        if let Some(i) = present(c.image.as_deref()) {
            item = item.keyword(i.to_owned());
        }
        if let Some(url) = self.logs_url(c) {
            item = item.action(Action::new(
                "logs",
                ctx.tr("Logs öffnen", "Open logs"),
                Risk::Safe,
                ActionKind::Open { target: url },
            ));
        }
        item = item
            .action(Action::copy(
                "copy-name",
                ctx.tr("Namen kopieren", "Copy name"),
                name.to_owned(),
            ))
            .action(
                Action::copy("copy-id", ctx.tr("ID kopieren", "Copy ID"), c.id.clone())
                    // Ctrl+C belongs to the first copy action.
                    .with_shortcut("Ctrl+Shift+C"),
            );
        let mut rows = vec![
            ("Name".to_owned(), name.to_owned()),
            ("ID".to_owned(), c.short_id().to_owned()),
            (ctx.tr("Zustand", "State").to_owned(), self.badge(c).text),
        ];
        if let Some(s) = present(c.status.as_deref()) {
            rows.push(("Status".to_owned(), s.to_owned()));
        }
        if let Some(i) = present(c.image.as_deref()) {
            rows.push(("Image".to_owned(), i.to_owned()));
        }
        if let Some(p) = c.project() {
            rows.push((
                ctx.tr("Compose-Projekt", "Compose project").to_owned(),
                p.to_owned(),
            ));
        }
        if let Some(s) = c.service() {
            rows.push(("Service".to_owned(), s.to_owned()));
        }
        item.preview(Preview::Table(rows))
    }
}

/// The search provider of a Docker host.
#[derive(Debug, Clone)]
pub struct DockerProvider(pub Arc<Docker>);

#[async_trait]
impl Provider for DockerProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let d = &self.0;
        let containers = d.containers().await?;
        let items = containers.iter().map(|c| d.item(c)).collect();
        Ok(common::mark_stale(items, d.cache.stale(), &d.ctx))
    }

    // No `execute`: the socket proxy is read only, so there is nothing to invoke.
}

#[async_trait]
impl StatusSource for Docker {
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
        // The status asks now (once, without retries); the search keeps the last answer.
        let (containers, info) =
            tokio::join!(self.cache.get_fresh(|| fetch(&self.check)), self.info());
        let containers = containers?;
        let ctx = &self.ctx;
        // The engine's counts; the list's when the proxy does not allow `/info`.
        let counted = || {
            let total = containers.len() as u64;
            let running = containers.iter().filter(|c| c.state() == "running").count() as u64;
            (running, total)
        };
        let (running, total) = match info {
            Ok(EngineInfo {
                containers: Some(total),
                containers_running: Some(running),
                ..
            }) => (running, total),
            Ok(_) => counted(),
            Err(e) => {
                tracing::debug!(error = %e, "engine info not available; counting the list");
                counted()
            }
        };
        let mut out = vec![
            Check::new("containers", ctx.tr("Container", "Containers"), Health::Ok)
                .detail(format!("{running}/{total} {}", ctx.tr("laufen", "running"))),
        ];
        for c in containers.iter() {
            let Some(health) = c.problem() else {
                continue;
            };
            let detail =
                present(c.status.as_deref()).map_or_else(|| self.badge(c).text, str::to_owned);
            // By name: a recreated container keeps its history.
            let mut check =
                Check::new(format!("container/{}", c.name()), c.name(), health).detail(detail);
            if let Some(url) = self.logs_url(c) {
                check = check.url(url);
            }
            out.push(check);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{MemoryStore, Secrets};
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const ID_PHOTOS: &str = "3f2a9c1b7d4e5f60718293a4b5c6d7e8f90123456789abcdef0123456789abcd";

    const CONTAINERS: &str = r#"[
        {"Id":"3f2a9c1b7d4e5f60718293a4b5c6d7e8f90123456789abcdef0123456789abcd","Names":["/photos_server"],"Image":"ghcr.io/example/photos-server:release","State":"running","Status":"Up 3 hours (healthy)",
         "Labels":{"com.docker.compose.project":"photos","com.docker.compose.service":"server"},"Ports":[],"Mounts":[]},
        {"Id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","Names":["/photos_ml"],"Image":"ghcr.io/example/photos-ml:release","State":"running","Status":"Up 3 hours (unhealthy)",
         "Labels":{"com.docker.compose.project":"photos","com.docker.compose.service":"ml"}},
        {"Id":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc","Names":["/wiki"],"Image":"sha256:0123456789abcdef0123456789abcdef","State":"exited","Status":"Exited (0) 2 days ago","Labels":null},
        {"Id":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd","Names":["/looping"],"Image":"example/app:1","State":"restarting","Status":"Restarting (1) 5 seconds ago","Labels":{}},
        {"Id":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee","Names":["/web/db","/gone"],"Image":"postgres:16","State":"dead","Status":"Dead"},
        {"Id":"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff","Names":["/new"],"Image":"redis:7","State":"running","Status":"Up 5 seconds (health: starting)"},
        {"Id":"","Names":["/broken"]}
    ]"#;

    async fn setup(german: bool, logs_url: Option<&str>) -> (MockServer, DockerProvider) {
        let server = MockServer::start().await;
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german,
        };
        let logs = logs_url.map_or_else(String::new, |u| format!("logs_url = \"{u}\"\n"));
        let toml = format!(
            "[[integrations.docker]]\nname = \"docker-01\"\nurl = \"{}\"\n{logs}",
            server.uri()
        );
        let l = scry_config::load_str(&toml);
        let cfg = l.config.integrations.docker.clone();
        assert_eq!(cfg.len(), 1, "{:#?}", l.diagnostics);
        let cfg = cfg.into_iter().next().unwrap();
        (server, DockerProvider(Docker::new(cfg, ctx).unwrap()))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("dk {text}"),
            text: text.into(),
            keyword: Some("dk".into()),
            generation: 1,
        }
    }

    async fn mock_containers(server: &MockServer) {
        Mock::given(method("GET"))
            .and(path("/containers/json"))
            .and(query_param("all", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(CONTAINERS, "application/json"))
            .mount(server)
            .await;
    }

    fn action_ids(item: &Item) -> Vec<&str> {
        item.actions.iter().map(|a| a.id.as_str()).collect()
    }

    #[tokio::test]
    async fn lists_containers_with_badges_keywords_and_read_only_actions() {
        let (server, p) = setup(true, Some("https://logs.example.internal/container/{id}")).await;
        mock_containers(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let titles: Vec<_> = items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "photos_server",
                "photos_ml",
                "wiki",
                "looping",
                "gone",
                "new"
            ],
            "without the slash, without containers lacking an id"
        );
        let photos = &items[0];
        assert_eq!(photos.id, "container/photos_server");
        assert_eq!(
            photos.subtitle.as_deref(),
            Some("photos · ghcr.io/example/photos-server:release · Up 3 hours (healthy)")
        );
        assert_eq!(photos.badges[0].text, "gesund");
        assert_eq!(photos.badges[0].tone, Tone::Ok);
        for k in ["photos", "server", "ghcr.io/example/photos-server:release"] {
            assert!(photos.keywords.contains(&k.to_owned()), "{k}");
        }
        assert_eq!(action_ids(photos), ["logs", "copy-name", "copy-id"]);
        assert!(matches!(
            &photos.actions[0].kind,
            ActionKind::Open { target } if target == &format!("https://logs.example.internal/container/{ID_PHOTOS}")
        ));
        assert!(matches!(
            &photos.actions[1].kind,
            ActionKind::Copy { text } if text == "photos_server"
        ));
        assert!(matches!(
            &photos.actions[2].kind,
            ActionKind::Copy { text } if text == ID_PHOTOS
        ));
        // Read only: nothing but safe actions, nothing to invoke.
        for item in &items {
            assert!(
                item.actions
                    .iter()
                    .all(|a| a.risk == Risk::Safe && !matches!(a.kind, ActionKind::Invoke { .. })),
                "{}",
                item.title
            );
        }

        let badge = |i: usize| (items[i].badges[0].text.as_str(), items[i].badges[0].tone);
        assert_eq!(badge(1), ("ungesund", Tone::Warning));
        assert_eq!(badge(2), ("beendet", Tone::Neutral));
        assert_eq!(badge(3), ("startet neu", Tone::Error));
        assert_eq!(badge(4), ("tot", Tone::Error));
        assert_eq!(badge(5), ("startet", Tone::Info));
        // No compose labels; a bare digest is shortened.
        assert_eq!(
            items[2].subtitle.as_deref(),
            Some("sha256:0123456789ab · Exited (0) 2 days ago")
        );
        assert_eq!(
            items[2].keywords,
            ["sha256:0123456789abcdef0123456789abcdef"]
        );

        assert_eq!(p.info().keyword.as_deref(), Some("dk"));
        assert_eq!(p.info().id, "docker.docker-01");
        // Cached: a second search does not ask again.
        let _ = p.search(&q("photos")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn logs_url_placeholders_are_filled_in_encoded() {
        let (_server, p) = setup(
            false,
            Some("https://logs.example.internal/c/{name}?id={id}&n={name}"),
        )
        .await;
        let c = Container {
            id: "ab cd/ef".into(),
            names: vec!["/my app&ä".into()],
            ..Container::default()
        };
        assert_eq!(
            p.0.logs_url(&c).as_deref(),
            Some(
                "https://logs.example.internal/c/my%20app%26%C3%A4?id=ab%20cd%2Fef&n=my%20app%26%C3%A4"
            )
        );
        assert_eq!(encode("a-b_c.d~e"), "a-b_c.d~e");
        // Dozzle links use the short id.
        let (_server, dozzle) = setup(
            false,
            Some("https://logs.example.internal/container/{short_id}"),
        )
        .await;
        let long = Container {
            id: "0123456789abcdef0123456789abcdef".into(),
            names: vec!["/web".into()],
            ..Container::default()
        };
        assert_eq!(
            dozzle.0.logs_url(&long).as_deref(),
            Some("https://logs.example.internal/container/0123456789ab")
        );
        assert_eq!(
            encode("{id}"),
            "%7Bid%7D",
            "a filled-in value is not filled in again"
        );
    }

    #[tokio::test]
    async fn without_logs_url_there_is_no_logs_action() {
        let (server, p) = setup(false, None).await;
        mock_containers(&server).await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(action_ids(&items[0]), ["copy-name", "copy-id"]);
        assert_eq!(items[0].badges[0].text, "healthy");
        assert_eq!(items[0].actions[0].shortcut.as_deref(), Some("Ctrl+C"));
    }

    #[tokio::test]
    async fn status_reports_problem_containers_and_how_many_run() {
        let (server, p) = setup(true, Some("https://logs.example.internal/n/{name}")).await;
        mock_containers(&server).await;
        Mock::given(method("GET"))
            .and(path("/info"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                r#"{"Name":"docker-01","ServerVersion":"27.3.1","Containers":6,"ContainersRunning":3,"ContainersPaused":0,"ContainersStopped":3}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "containers",
                "container/photos_ml",
                "container/looping",
                "container/gone"
            ],
            "healthy, starting and stopped containers are no checks"
        );
        assert_eq!(checks[0].title, "Container");
        assert_eq!(checks[0].health, Health::Ok);
        assert_eq!(checks[0].detail.as_deref(), Some("3/6 laufen"));
        assert_eq!(checks[1].health, Health::Degraded, "unhealthy, but running");
        assert!(checks[2..].iter().all(|c| c.health == Health::Down));
        assert_eq!(checks[1].detail.as_deref(), Some("Up 3 hours (unhealthy)"));
        assert_eq!(
            checks[1].url.as_deref(),
            Some("https://logs.example.internal/n/photos_ml")
        );
        assert_eq!(p.0.id(), "docker.docker-01");
        assert_eq!(p.0.name(), "Docker docker-01");
        // A poll always asks again.
        let _ = p.0.poll().await.unwrap();
        let reqs = server.received_requests().await.unwrap();
        assert_eq!(
            reqs.iter()
                .filter(|r| r.url.path() == "/containers/json")
                .count(),
            2
        );
    }

    #[tokio::test]
    async fn without_info_the_list_is_counted() {
        let (server, p) = setup(false, None).await;
        mock_containers(&server).await;
        // A proxy with INFO=0 forbids it.
        Mock::given(method("GET"))
            .and(path("/info"))
            .respond_with(ResponseTemplate::new(403).set_body_string("Forbidden"))
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks[0].title, "Containers");
        assert_eq!(checks[0].detail.as_deref(), Some("3/6 running"));
    }

    #[tokio::test]
    async fn a_forbidden_list_is_an_authorization_error() {
        let (server, p) = setup(false, None).await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403).set_body_string("Forbidden"))
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(p.0.poll().await.is_err());
    }

    #[tokio::test]
    async fn nothing_can_be_invoked() {
        let (server, p) = setup(false, None).await;
        let e = p
            .execute(
                "container/photos_server",
                "container.stop",
                &serde_json::json!({}),
            )
            .await
            .unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unsupported);
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[test]
    fn containers_are_read_tolerantly() {
        let list: Vec<Container> = serde_json::from_str(
            r#"[{"Id":"abc","Names":null,"Labels":null,"State":null,"NewField":[1]},
                {"Id":"0123456789abcdef","Names":["/x"],"State":"RUNNING","Status":"Up 1 minute (Unhealthy)"}]"#,
        )
        .unwrap();
        assert_eq!(list[0].name(), "abc", "the short id without names");
        assert_eq!(list[0].state(), "unknown");
        assert_eq!(list[0].problem(), None);
        assert_eq!(list[1].short_id(), "0123456789ab");
        assert_eq!(list[1].health(), Some(ContainerHealth::Unhealthy));
        assert_eq!(list[1].problem(), Some(Health::Degraded));
        let info: EngineInfo = serde_json::from_str(r#"{"Name":"h","Containers":2}"#).unwrap();
        assert_eq!(info.containers, Some(2));
        assert_eq!(info.containers_running, None);
    }

    #[test]
    fn build_registers_provider_and_status_source() {
        let toml =
            "[[integrations.docker]]\nname = \"docker-01\"\nurl = \"http://127.0.0.1:2375\"\n";
        let cfg = scry_config::load_str(toml).config.integrations;
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let built = crate::build(&cfg, &ctx, None);
        let ids: Vec<_> = built.providers.iter().map(|p| p.info().id).collect();
        assert_eq!(ids, ["docker.docker-01"]);
        let sources: Vec<_> = built.sources.iter().map(|s| s.id()).collect();
        assert_eq!(sources, ["docker.docker-01"]);
    }
}
