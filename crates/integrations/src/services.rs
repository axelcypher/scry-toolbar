//! Service catalogue: the web applications of `[[integrations.services]]` as results, with an
//! HTTP health check each.
//!
//! All entries form one provider (`services`, keyword `web`): a catalogue is searched as a
//! whole. Each entry with an enabled health check is a check of one status source.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use scry_config::integrations::ServiceConfig;
use scry_core::{
    Action, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query, Tone,
};
use scry_net::Http;
use scry_status::{Check, Health, StatusSource};

use crate::common::{self, Ctx, Kind};

pub const KIND: Kind = Kind {
    key: "services",
    label: "Web",
    keyword: "web",
    icon: "globe",
    timeout: Duration::from_secs(8),
    poll: Duration::from_secs(60),
    inventory_ttl: Duration::from_secs(0),
    actions: false,
};

/// A health check that answers slower than this counts as degraded.
const SLOW: Duration = Duration::from_secs(3);

/// The catalogue as a search provider.
pub struct Services {
    entries: Vec<ServiceConfig>,
    ctx: Ctx,
    status: Option<Arc<scry_status::Hub>>,
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Services")
            .field("entries", &self.entries.len())
            .finish_non_exhaustive()
    }
}

impl Services {
    /// `status` lets results show the health their check reported.
    pub fn new(
        entries: Vec<ServiceConfig>,
        ctx: Ctx,
        status: Option<Arc<scry_status::Hub>>,
    ) -> Self {
        Self {
            entries: entries.into_iter().filter(|e| e.enabled).collect(),
            ctx,
            status,
        }
    }

    fn health_of(&self, name: &str) -> Option<(Health, Option<String>)> {
        let hub = self.status.as_ref()?;
        let snap = hub.snapshot();
        let source = snap
            .sources
            .iter()
            .find(|s| s.id == format!("{}.{name}", KIND.key))?;
        source.checks.first().map(|c| (c.health, c.detail.clone()))
    }

    fn item(&self, s: &ServiceConfig) -> Item {
        let de = self.ctx.german;
        let url = s.url.to_string();
        let mut item = Item::new(s.name.clone(), s.name.clone())
            .subtitle(s.description.clone().unwrap_or_else(|| url.clone()))
            .icon(match &s.icon {
                Some(i) if i.starts_with("https://") => Icon::Url(i.clone()),
                _ => Icon::Builtin(KIND.icon.to_owned()),
            })
            .action(Action::open(url.clone()))
            .action(Action::copy(
                "copy-url",
                self.ctx.tr("Adresse kopieren", "Copy address"),
                url.clone(),
            ));
        for a in &s.aliases {
            item = item.keyword(a.clone());
        }
        for t in &s.tags {
            item = item.keyword(t.clone());
        }
        item = item.keyword(url.clone());
        let mut rows = vec![(self.ctx.tr("Adresse", "Address").to_owned(), url)];
        if !s.tags.is_empty() {
            rows.push(("Tags".to_owned(), s.tags.join(", ")));
        }
        if let Some((health, detail)) = self.health_of(&s.name) {
            let (text, tone) = match health {
                Health::Ok => (self.ctx.tr("erreichbar", "up"), Tone::Ok),
                Health::Degraded => (self.ctx.tr("langsam", "slow"), Tone::Warning),
                Health::Down => (self.ctx.tr("nicht erreichbar", "down"), Tone::Error),
                Health::Unknown => (self.ctx.tr("unbekannt", "unknown"), Tone::Neutral),
            };
            item = item.badge(Badge::new(text, tone));
            if let Some(d) = detail {
                rows.push((if de { "Prüfung" } else { "Check" }.to_owned(), d));
            }
        }
        item.preview(Preview::Table(rows))
    }
}

#[async_trait]
impl Provider for Services {
    fn info(&self) -> ProviderInfo {
        // The catalogue lives in the configuration: searching it needs no network.
        ProviderInfo::local(KIND.key, self.ctx.tr("Webanwendungen", "Web applications"))
            .keyword(KIND.keyword)
            .weight(1.2)
            .icon(Icon::Builtin(KIND.icon.to_owned()))
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        Ok(self.entries.iter().map(|s| self.item(s)).collect())
    }
}

/// The health check of one service.
pub struct ServiceHealth {
    entry: ServiceConfig,
    http: Http,
    ctx: Ctx,
}

impl std::fmt::Debug for ServiceHealth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceHealth")
            .field("name", &self.entry.name)
            .finish_non_exhaustive()
    }
}

impl ServiceHealth {
    /// `None` when the entry has no (enabled) health check.
    pub fn new(entry: &ServiceConfig, ctx: Ctx) -> Result<Option<Self>, ProviderError> {
        if !entry.enabled || !entry.health.enabled {
            return Ok(None);
        }
        let http = common::check_http(&KIND, &scry_config::Integration::common(entry), &entry.url)?;
        Ok(Some(Self {
            entry: entry.clone(),
            http,
            ctx,
        }))
    }

    fn healthy(&self, status: u16) -> bool {
        let expect = &self.entry.health.expect_status;
        if expect.is_empty() {
            (200..400).contains(&status)
        } else {
            expect.contains(&status)
        }
    }
}

#[async_trait]
impl StatusSource for ServiceHealth {
    fn id(&self) -> String {
        common::provider_id(&KIND, &self.entry.name)
    }

    fn name(&self) -> String {
        self.entry.name.clone()
    }

    fn interval(&self) -> Duration {
        common::poll_interval(&KIND, &scry_config::Integration::common(&self.entry))
    }

    async fn poll(&self) -> Result<Vec<Check>, ProviderError> {
        let path = self.entry.health.path.as_deref().unwrap_or("/");
        let started = tokio::time::Instant::now();
        let check = |h: Health| {
            Check::new("http", self.entry.name.clone(), h).url(self.entry.url.to_string())
        };
        let result = self.http.send(self.http.get(path)?).await;
        let elapsed = started.elapsed();
        let ms = elapsed.as_millis();
        Ok(vec![match result {
            Ok(r) if self.healthy(r.status().as_u16()) => {
                let h = if elapsed > SLOW {
                    Health::Degraded
                } else {
                    Health::Ok
                };
                check(h).detail(format!("HTTP {} · {ms} ms", r.status().as_u16()))
            }
            Ok(r) => check(Health::Down).detail(format!(
                "{} HTTP {}",
                self.ctx.tr("unerwartet:", "unexpected:"),
                r.status().as_u16()
            )),
            // An error status is an answer: the service is up but unhappy.
            Err(e) if e.http_status().is_some_and(|s| self.healthy(s)) => check(Health::Ok),
            Err(e) => check(Health::Down).detail(e.to_string()),
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{MemoryStore, Secrets};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn ctx() -> Ctx {
        Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: true,
        }
    }

    fn entries(toml: &str) -> Vec<ServiceConfig> {
        scry_config::load_str(toml).config.integrations.services
    }

    #[tokio::test]
    async fn catalogue_entries_are_results() {
        let list = entries(
            "[[integrations.services]]\nname = \"photos\"\nurl = \"https://photos.example.internal\"\naliases = [\"immich\"]\ntags = [\"media\"]\ndescription = \"Fotos\"\n\
             [[integrations.services]]\nname = \"off\"\nurl = \"https://off.example.internal\"\nenabled = false\n",
        );
        let p = Services::new(list, ctx(), None);
        let q = Query {
            raw: "web ".into(),
            text: String::new(),
            keyword: Some("web".into()),
            generation: 1,
        };
        let items = p.search(&q).await.unwrap();
        assert_eq!(items.len(), 1, "disabled entries are left out");
        let it = &items[0];
        assert_eq!(it.title, "photos");
        assert_eq!(it.subtitle.as_deref(), Some("Fotos"));
        assert!(
            it.keywords.contains(&"immich".to_owned()) && it.keywords.contains(&"media".to_owned())
        );
        assert_eq!(it.actions[0].id, "open");
        assert_eq!(it.actions[1].id, "copy-url");
        assert!(!p.info().remote, "the catalogue needs no network to search");
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    async fn health(server: &MockServer, extra: &str) -> ServiceHealth {
        let list = entries(&format!(
            "[[integrations.services]]\nname = \"app\"\nurl = \"{}\"\n{extra}",
            server.uri()
        ));
        ServiceHealth::new(&list[0], ctx()).unwrap().unwrap()
    }

    #[tokio::test]
    async fn health_checks_follow_the_expected_status() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/alive"))
            .respond_with(ResponseTemplate::new(204))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/login"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/broken"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;

        let ok = health(&server, "health = { path = \"/alive\" }\n").await;
        let c = ok.poll().await.unwrap();
        assert_eq!(c[0].health, Health::Ok);
        assert!(c[0].detail.as_deref().unwrap().starts_with("HTTP 204"));
        assert_eq!(ok.id(), "services.app");

        // A login page answering 401 is up, when the entry says so.
        let login = health(
            &server,
            "health = { path = \"/login\", expect_status = [401] }\n",
        )
        .await;
        assert_eq!(login.poll().await.unwrap()[0].health, Health::Ok);
        let strict = health(&server, "health = { path = \"/login\" }\n").await;
        assert_eq!(strict.poll().await.unwrap()[0].health, Health::Down);

        let broken = health(&server, "health = { path = \"/broken\" }\n").await;
        let c = broken.poll().await.unwrap();
        assert_eq!(c[0].health, Health::Down);
        assert!(
            c[0].detail.as_deref().unwrap().contains("503"),
            "{:?}",
            c[0].detail
        );
    }

    #[tokio::test]
    async fn unreachable_services_are_down_and_disabled_checks_absent() {
        let list = entries(
            "[[integrations.services]]\nname = \"gone\"\nurl = \"http://127.0.0.1:9\"\ntimeout = \"1s\"\n\
             [[integrations.services]]\nname = \"quiet\"\nurl = \"https://q.example.internal\"\nhealth = { enabled = false }\n",
        );
        let gone = ServiceHealth::new(&list[0], ctx()).unwrap().unwrap();
        assert_eq!(gone.poll().await.unwrap()[0].health, Health::Down);
        assert!(ServiceHealth::new(&list[1], ctx()).unwrap().is_none());
    }
}
