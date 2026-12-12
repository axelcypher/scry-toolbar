//! Argo CD: the applications of an instance with their sync and health state.
//!
//! One request (`/api/v1/applications`) lists every application the account may see, with only
//! the fields Scry reads (`fields=`: no resource trees, no history); it is cached briefly, so
//! typing does not ask the server on every key. Results open the application
//! in the web interface and its repository; actions sync (`POST …/applications/<name>/sync`,
//! without pruning) and refresh (`GET …/applications/<name>?refresh=normal`, which compares with
//! Git again). Both change the server's state and are refused in read-only mode.
//! Status: one check per application from its health, its sync state and its last operation.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use scry_common::redact;
use scry_config::integrations::ArgoCdConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, ActionOutcome, Badge, Icon, Item, Preview, Provider, ProviderError,
    ProviderInfo, Query, Risk, Tone,
};
use scry_net::{Http, Method, NetError, RequestBuilder, header};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use crate::common::{self, Cache, Credential, Ctx, Kind, SignInGuard};

pub const KIND: Kind = Kind {
    key: "argocd",
    label: "Argo CD",
    keyword: "argo",
    icon: "git",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(30),
    inventory_ttl: Duration::from_secs(15),
    actions: true,
};

/// Namespace of an application when the server names none (Argo CD's own).
pub const DEFAULT_NAMESPACE: &str = "argocd";

/// The fields of the application list Scry reads. Without them Argo CD sends every application
/// with its resource tree and sync history, several megabytes on a larger instance.
pub const LIST_FIELDS: &str = "items.metadata.name,items.metadata.namespace,items.spec.project,\
items.spec.destination,items.spec.source,items.spec.sources,items.status.sync.status,\
items.status.sync.revision,items.status.health,items.status.operationState.phase,\
items.status.operationState.message";
/// Longest operation message kept in a check.
const MAX_MESSAGE_CHARS: usize = 200;

const SYNC: &str = "sync";
const REFRESH: &str = "refresh";

// --- The API's shapes (only the fields Scry reads; everything but the name is optional) ---

#[derive(Debug, Deserialize)]
struct List {
    /// `null` when there is no application.
    items: Option<Vec<RawApp>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawApp {
    metadata: Meta,
    spec: Option<Spec>,
    status: Option<Status>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Meta {
    name: String,
    namespace: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Spec {
    project: Option<String>,
    destination: Option<Destination>,
    source: Option<Source>,
    /// Applications with several sources.
    sources: Option<Vec<Source>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Source {
    #[serde(rename = "repoURL")]
    repo_url: Option<String>,
    path: Option<String>,
    chart: Option<String>,
    target_revision: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Destination {
    namespace: Option<String>,
    server: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Status {
    sync: Option<SyncStatus>,
    health: Option<HealthStatus>,
    operation_state: Option<OperationState>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SyncStatus {
    status: Option<String>,
    revision: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct HealthStatus {
    status: Option<String>,
    message: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct OperationState {
    phase: Option<String>,
    message: Option<String>,
}

fn non_empty(s: Option<String>) -> Option<String> {
    s.filter(|s| !s.trim().is_empty())
}

/// An Argo CD application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Application {
    pub name: String,
    /// Namespace of the Application resource, if the server names it.
    pub namespace: Option<String>,
    pub project: Option<String>,
    /// The namespace it deploys to.
    pub dest_namespace: Option<String>,
    /// The cluster it deploys to (name, else server address).
    pub dest_cluster: Option<String>,
    pub repo_url: Option<String>,
    /// Path in the repository, or the Helm chart.
    pub path: Option<String>,
    pub target_revision: Option<String>,
    /// `Synced`, `OutOfSync` or `Unknown`.
    pub sync: Option<String>,
    /// The revision it is synced to.
    pub revision: Option<String>,
    /// `Healthy`, `Progressing`, `Degraded`, `Suspended`, `Missing` or `Unknown`.
    pub health: Option<String>,
    pub health_message: Option<String>,
    /// Phase of the last operation: `Running`, `Succeeded`, `Failed`, `Error`, `Terminating`.
    pub operation: Option<String>,
    pub operation_message: Option<String>,
}

impl Application {
    fn from_raw(r: RawApp) -> Option<Self> {
        if r.metadata.name.is_empty() {
            return None;
        }
        let spec = r.spec.unwrap_or_default();
        let source = spec
            .source
            .or_else(|| spec.sources.and_then(|s| s.into_iter().next()))
            .unwrap_or_default();
        let dest = spec.destination.unwrap_or_default();
        let status = r.status.unwrap_or_default();
        let sync = status.sync.unwrap_or_default();
        let health = status.health.unwrap_or_default();
        let op = status.operation_state.unwrap_or_default();
        Some(Self {
            name: r.metadata.name,
            namespace: non_empty(r.metadata.namespace),
            project: non_empty(spec.project),
            dest_namespace: non_empty(dest.namespace),
            dest_cluster: non_empty(dest.name).or_else(|| non_empty(dest.server)),
            repo_url: non_empty(source.repo_url),
            path: non_empty(source.path).or_else(|| non_empty(source.chart)),
            target_revision: non_empty(source.target_revision),
            sync: non_empty(sync.status),
            revision: non_empty(sync.revision),
            health: non_empty(health.status),
            health_message: non_empty(health.message),
            operation: non_empty(op.phase),
            operation_message: non_empty(op.message),
        })
    }

    /// The namespace of the Application resource, `argocd` when the server names none.
    pub fn namespace_or_default(&self) -> &str {
        self.namespace.as_deref().unwrap_or(DEFAULT_NAMESPACE)
    }

    pub fn id(&self) -> String {
        format!("{}/{}", self.namespace_or_default(), self.name)
    }

    /// The repository as a web address: http(s) only, without user info and `.git`.
    pub fn repo_web_url(&self) -> Option<String> {
        let mut u = Url::parse(self.repo_url.as_deref()?.trim()).ok()?;
        if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() {
            return None;
        }
        u.set_username("").ok()?;
        u.set_password(None).ok()?;
        let path = u.path().trim_end_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path).to_owned();
        u.set_path(&path);
        u.set_query(None);
        u.set_fragment(None);
        Some(u.to_string())
    }

    /// "Synced · Healthy".
    fn summary(&self) -> String {
        format!(
            "{} · {}",
            self.sync.as_deref().unwrap_or("Unknown"),
            self.health.as_deref().unwrap_or("Unknown")
        )
    }

    /// The health of the application and why: degraded or missing resources are down; a failed
    /// operation, a difference to Git or a rollout in progress are degraded (the hub reports
    /// them only once they persist); healthy (or suspended on purpose) and synced is ok.
    pub fn status(&self, ctx: &Ctx) -> (Health, String) {
        let health = self.health.as_deref().unwrap_or("Unknown");
        let sync = self.sync.as_deref().unwrap_or("Unknown");
        let summary = self.summary();
        if matches!(health, "Degraded" | "Missing") {
            let detail = match &self.health_message {
                Some(m) => format!("{summary}: {}", redact::truncate(m, MAX_MESSAGE_CHARS)),
                None => summary,
            };
            return (Health::Down, detail);
        }
        if matches!(self.operation.as_deref(), Some("Failed" | "Error")) {
            let what = ctx.tr("Sync fehlgeschlagen", "sync failed");
            let detail = match &self.operation_message {
                Some(m) => format!("{what}: {}", redact::truncate(m, MAX_MESSAGE_CHARS)),
                None => what.to_owned(),
            };
            return (Health::Degraded, detail);
        }
        if sync == "OutOfSync" || health == "Progressing" {
            return (Health::Degraded, summary);
        }
        match (health, sync) {
            ("Healthy" | "Suspended", "Synced") => (Health::Ok, summary),
            _ => (Health::Unknown, summary),
        }
    }
}

/// An Argo CD instance: search provider and status source.
pub struct ArgoCd {
    cfg: ArgoCdConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Vec<Application>>,
    /// A token Argo CD rejected is not sent on every search and poll.
    guard: SignInGuard,
}

impl std::fmt::Debug for ArgoCd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArgoCd")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl ArgoCd {
    pub fn new(cfg: ArgoCdConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            guard: SignInGuard::new(Credential::Token),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// Adds the API token (`Authorization: Bearer <token>`); returns it for
    /// [`SignInGuard::note`]. `Err` with the remembered rejection while Argo CD's last refusal of
    /// the token is recent.
    async fn auth(
        &self,
        builder: RequestBuilder,
    ) -> Result<(RequestBuilder, SecretString), ProviderError> {
        let token = self
            .ctx
            .credential(&self.cfg, "token", self.cfg.token.as_ref())
            .await?;
        // The bare token as well: an error message may echo it without the scheme.
        self.http.set_secret("argocd-token", token.expose());
        self.guard.check(&token, &self.ctx)?;
        let value = SecretString::new(format!("Bearer {}", token.expose()));
        let builder = self.http.secret_header(
            builder.header(header::ACCEPT, "application/json"),
            "Authorization",
            value.expose(),
        )?;
        Ok((builder, token))
    }

    /// `<base>/<prefix>/<segments…>`, each segment percent-encoded.
    fn url(&self, prefix: &str, segments: &[&str]) -> Result<Url, NetError> {
        let mut url = self.http.url(prefix)?;
        url.path_segments_mut()
            .map_err(|()| NetError::Config("the Argo CD address cannot take a path".to_owned()))?
            .extend(segments);
        Ok(url)
    }

    /// Every application the account may see (cached).
    pub async fn applications(&self) -> Result<Arc<Vec<Application>>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    async fn fetch(&self, http: &Http) -> Result<Vec<Application>, ProviderError> {
        let mut url = http.url("api/v1/applications")?;
        url.query_pairs_mut().append_pair("fields", LIST_FIELDS);
        let (req, token) = self.auth(http.request_url(Method::GET, url)).await?;
        let list: List = self.guard.note(&token, http.json(req).await)?;
        Ok(list
            .items
            .unwrap_or_default()
            .into_iter()
            .filter_map(Application::from_raw)
            .collect())
    }

    /// The application in the web interface.
    fn ui_url(&self, app: &Application) -> String {
        self.url("applications", &[app.namespace_or_default(), &app.name])
            .map(String::from)
            .unwrap_or_else(|_| self.cfg.url.to_string())
    }

    fn item(&self, app: &Application) -> Item {
        let ctx = &self.ctx;
        let parts: Vec<&str> = [
            app.project.as_deref(),
            app.dest_namespace.as_deref(),
            Some(app.sync.as_deref().unwrap_or("Unknown")),
            Some(app.health.as_deref().unwrap_or("Unknown")),
        ]
        .into_iter()
        .flatten()
        .collect();
        let sync = app.sync.as_deref().unwrap_or("Unknown");
        let health = app.health.as_deref().unwrap_or("Unknown");
        let sync_tone = match sync {
            "Synced" => Tone::Ok,
            "OutOfSync" => Tone::Warning,
            _ => Tone::Neutral,
        };
        let health_tone = match health {
            "Healthy" => Tone::Ok,
            "Progressing" => Tone::Info,
            "Degraded" | "Missing" => Tone::Error,
            _ => Tone::Neutral,
        };
        let args = json!({"name": app.name, "namespace": app.namespace});
        let mut item = Item::new(app.id(), app.name.clone())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin(KIND.icon.to_owned()))
            .badge(Badge::new(sync, sync_tone))
            .badge(Badge::new(health, health_tone))
            .action(Action::new(
                "open",
                ctx.tr("In Argo CD öffnen", "Open in Argo CD"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.ui_url(app),
                },
            ))
            .action(
                Action::invoke(SYNC, "Sync", Risk::Change, args.clone())
                    .with_icon(Icon::Builtin("git".to_owned())),
            )
            // A refresh annotates the application on the server: a change, if a harmless one.
            .action(
                Action::invoke(
                    REFRESH,
                    ctx.tr("Mit Git vergleichen (Refresh)", "Refresh from Git"),
                    Risk::Change,
                    args,
                )
                .with_icon(Icon::Builtin("refresh".to_owned())),
            );
        match app.operation.as_deref() {
            Some("Running") => {
                item = item.badge(Badge::new(ctx.tr("Sync läuft", "syncing"), Tone::Info));
            }
            Some("Failed" | "Error") => {
                item = item.badge(Badge::new(
                    ctx.tr("Sync fehlgeschlagen", "sync failed"),
                    Tone::Error,
                ));
            }
            _ => {}
        }
        if let Some(repo) = app.repo_web_url() {
            item = item.action(Action::new(
                "open-repo",
                ctx.tr("Repository öffnen", "Open repository"),
                Risk::Safe,
                ActionKind::Open { target: repo },
            ));
        }
        item = item.action(Action::copy(
            "copy-name",
            ctx.tr("Namen kopieren", "Copy name"),
            app.name.clone(),
        ));
        for k in [&app.project, &app.dest_namespace, &app.path]
            .into_iter()
            .flatten()
        {
            item = item.keyword(k.clone());
        }
        let mut rows = Vec::new();
        let mut row = |key: &str, value: Option<&str>| {
            if let Some(v) = value {
                rows.push((key.to_owned(), v.to_owned()));
            }
        };
        row(ctx.tr("Projekt", "Project"), app.project.as_deref());
        row("Namespace", Some(app.namespace_or_default()));
        row(
            ctx.tr("Ziel-Cluster", "Cluster"),
            app.dest_cluster.as_deref(),
        );
        row(
            ctx.tr("Ziel-Namespace", "Target namespace"),
            app.dest_namespace.as_deref(),
        );
        row("Repository", app.repo_url.as_deref());
        row(ctx.tr("Pfad", "Path"), app.path.as_deref());
        row("Revision", app.target_revision.as_deref());
        row("Sync", Some(sync));
        let synced_to = app.revision.as_deref().map(|r| r.get(..7).unwrap_or(r));
        row(ctx.tr("Stand", "Synced to"), synced_to);
        row("Health", Some(health));
        row(
            ctx.tr("Hinweis", "Health message"),
            app.health_message.as_deref(),
        );
        row(
            ctx.tr("Letzte Operation", "Last operation"),
            app.operation.as_deref(),
        );
        row(
            ctx.tr("Meldung", "Message"),
            app.operation_message.as_deref(),
        );
        item.preview(Preview::Table(rows))
    }

    /// The application an action is for, checked against the inventory.
    async fn application(&self, item_id: &str, args: &Value) -> Result<Application, ProviderError> {
        let apps = self.applications().await?;
        let app = apps
            .iter()
            .find(|a| a.id() == item_id)
            .cloned()
            .ok_or_else(|| ProviderError::invalid(format!("{item_id} is no longer in Argo CD")))?;
        let matches = args.get("name").and_then(Value::as_str) == Some(app.name.as_str())
            && args.get("namespace").and_then(Value::as_str) == app.namespace.as_deref();
        if !matches {
            return Err(ProviderError::invalid(
                "the action does not belong to this application",
            ));
        }
        Ok(app)
    }
}

/// The search provider of an Argo CD instance.
#[derive(Debug, Clone)]
pub struct ArgoCdProvider(pub Arc<ArgoCd>);

#[async_trait]
impl Provider for ArgoCdProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let a = &self.0;
        let apps = a.applications().await?;
        let items = apps.iter().map(|app| a.item(app)).collect();
        Ok(common::mark_stale(items, a.cache.stale(), &a.ctx))
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let a = &self.0;
        if command != SYNC && command != REFRESH {
            return Err(ProviderError::invalid(format!(
                "unknown action {command:?}"
            )));
        }
        let app = a.application(item_id, args).await?;
        let de = a.ctx.german;
        let msg = if command == SYNC {
            let url = a.url("api/v1/applications", &[&app.name, "sync"])?;
            // Applications outside Argo CD's own namespace are named with their namespace.
            let mut body = json!({"prune": false});
            if let Some(ns) = &app.namespace {
                body["appNamespace"] = json!(ns);
            }
            let (req, token) = a
                .auth(a.http.request_url(Method::POST, url).json(&body))
                .await?;
            a.guard.note(&token, a.http.send(req).await)?;
            if de {
                format!("{}: Sync angefordert", app.name)
            } else {
                format!("{}: sync requested", app.name)
            }
        } else {
            let mut url = a.url("api/v1/applications", &[&app.name])?;
            {
                let mut q = url.query_pairs_mut();
                q.append_pair("refresh", "normal");
                if let Some(ns) = &app.namespace {
                    q.append_pair("appNamespace", ns);
                }
            }
            let (req, token) = a.auth(a.http.request_url(Method::GET, url)).await?;
            a.guard.note(&token, a.http.send(req).await)?;
            if de {
                format!("{}: Aktualisierung angefordert", app.name)
            } else {
                format!("{}: refresh requested", app.name)
            }
        };
        a.cache.invalidate();
        Ok(ActionOutcome::message(msg).refreshed())
    }
}

#[async_trait]
impl StatusSource for ArgoCd {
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
        let apps = self.cache.get_fresh(|| self.fetch(&self.check)).await?;
        Ok(apps
            .iter()
            .map(|app| {
                let (health, detail) = app.status(&self.ctx);
                Check::new(app.id(), app.name.clone(), health)
                    .detail(detail)
                    .url(self.ui_url(app))
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{body_json, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const APPS: &str = r#"{"metadata":{"resourceVersion":"123"},"items":[
        {"metadata":{"name":"immich","namespace":"argocd","uid":"x"},
         "spec":{"project":"default","destination":{"namespace":"apps","server":"https://kubernetes.default.svc"},
                 "source":{"repoURL":"https://git.example.internal/homelab/apps.git","path":"immich","targetRevision":"main"}},
         "status":{"sync":{"status":"Synced","revision":"0123456789abcdef"},"health":{"status":"Healthy"},
                   "operationState":{"phase":"Succeeded","message":"successfully synced"},"resources":[]}},
        {"metadata":{"name":"paperless","namespace":"team"},
         "spec":{"project":"docs","destination":{"namespace":"paperless"},
                 "source":{"repoURL":"git@git.example.internal:homelab/apps.git","path":"paperless"}},
         "status":{"sync":{"status":"OutOfSync"},"health":{"status":"Healthy"}}},
        {"metadata":{"name":"grafana"},
         "spec":{"sources":[{"repoURL":"https://charts.example.internal","chart":"grafana","targetRevision":"8.0.0"}]},
         "status":{"sync":{"status":"Synced"},"health":{"status":"Degraded","message":"Deployment grafana has 0 ready pods"}}},
        {"metadata":{"name":"loki","namespace":"argocd"},
         "status":{"sync":{"status":"Synced"},"health":{"status":"Progressing"}}},
        {"metadata":{"name":"vault","namespace":"argocd"},
         "status":{"sync":{"status":"Synced"},"health":{"status":"Healthy"},
                   "operationState":{"phase":"Failed","message":"one or more objects failed to apply"}}},
        {"metadata":{"name":"old","namespace":"argocd"},"status":{"health":{"status":"Missing"}}},
        {"metadata":{"name":"paused","namespace":"argocd"},
         "status":{"sync":{"status":"Synced"},"health":{"status":"Suspended"}}},
        {"metadata":{"name":"new","namespace":"argocd"},"spec":null,"status":null},
        {"metadata":{"namespace":"argocd"}}
    ]}"#;

    /// An instance at `<server><base>` with the token `abc-123` (unless `token` is false) and
    /// the further keys `extra`.
    async fn instance(
        german: bool,
        base: &str,
        token: bool,
        extra: &str,
    ) -> (MockServer, ArgoCdProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        if token {
            store
                .write("scry/argo", &SecretString::new("abc-123"), None)
                .unwrap();
        }
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let toml = format!(
            "[[integrations.argocd]]\nname = \"gitops\"\nurl = \"{}{base}\"\ntoken = \"credman:scry/argo\"\n{extra}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .argocd
            .remove(0);
        (server, ArgoCdProvider(ArgoCd::new(cfg, ctx).unwrap()))
    }

    async fn setup(german: bool) -> (MockServer, ArgoCdProvider) {
        instance(german, "", true, "").await
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("argo {text}"),
            text: text.into(),
            keyword: Some("argo".into()),
            generation: 1,
        }
    }

    async fn mock_apps(server: &MockServer) {
        Mock::given(method("GET"))
            .and(path("/api/v1/applications"))
            .and(query_param("fields", LIST_FIELDS))
            .and(header("Authorization", "Bearer abc-123"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(APPS, "application/json"))
            .mount(server)
            .await;
    }

    fn action_ids(item: &Item) -> Vec<&str> {
        item.actions.iter().map(|a| a.id.as_str()).collect()
    }

    #[tokio::test]
    async fn lists_applications_with_sync_and_health() {
        let (server, p) = setup(true).await;
        mock_apps(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "argocd/immich",
                "team/paperless",
                "argocd/grafana",
                "argocd/loki",
                "argocd/vault",
                "argocd/old",
                "argocd/paused",
                "argocd/new"
            ],
            "the application without a name is left out"
        );
        let immich = &items[0];
        assert_eq!(immich.title, "immich");
        assert_eq!(
            immich.subtitle.as_deref(),
            Some("default · apps · Synced · Healthy")
        );
        assert_eq!(
            immich.badges,
            [
                Badge::new("Synced", Tone::Ok),
                Badge::new("Healthy", Tone::Ok)
            ]
        );
        assert_eq!(
            action_ids(immich),
            ["open", "sync", "refresh", "open-repo", "copy-name"]
        );
        assert_eq!(immich.actions[0].risk, Risk::Safe);
        assert_eq!(immich.actions[1].risk, Risk::Change);
        assert_eq!(immich.actions[2].risk, Risk::Change, "a refresh writes too");
        let base = server.uri();
        assert!(matches!(
            &immich.actions[0].kind,
            ActionKind::Open { target } if *target == format!("{base}/applications/argocd/immich")
        ));
        assert!(matches!(
            &immich.actions[3].kind,
            ActionKind::Open { target } if target == "https://git.example.internal/homelab/apps"
        ));

        let paperless = &items[1];
        assert_eq!(paperless.badges[0], Badge::new("OutOfSync", Tone::Warning));
        assert_eq!(
            action_ids(paperless),
            ["open", "sync", "refresh", "copy-name"],
            "an ssh repository has no web address"
        );
        assert!(matches!(
            &paperless.actions[0].kind,
            ActionKind::Open { target } if target.ends_with("/applications/team/paperless")
        ));
        let grafana = &items[2];
        assert_eq!(grafana.subtitle.as_deref(), Some("Synced · Degraded"));
        assert!(matches!(
            &grafana.actions[0].kind,
            ActionKind::Open { target } if target.ends_with("/applications/argocd/grafana")
        ));
        assert!(
            grafana.keywords.contains(&"grafana".to_owned()),
            "the chart"
        );
        assert_eq!(items[4].badges[2].text, "Sync fehlgeschlagen");
        assert_eq!(items[7].subtitle.as_deref(), Some("Unknown · Unknown"));

        // Cached: a second search does not ask again.
        let _ = p.search(&q("immich")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
        assert_eq!(p.info().keyword.as_deref(), Some("argo"));
        assert!(p.info().remote);
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn no_applications_is_an_empty_list() {
        let (server, p) = setup(false).await;
        Mock::given(method("GET"))
            .and(path("/api/v1/applications"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(r#"{"metadata":{},"items":null}"#, "application/json"),
            )
            .mount(&server)
            .await;
        assert!(p.search(&q("")).await.unwrap().is_empty());
        assert!(p.0.poll().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn sync_and_refresh_reach_the_application() {
        let (server, p) = setup(false).await;
        mock_apps(&server).await;
        Mock::given(method("POST"))
            .and(path("/api/v1/applications/immich/sync"))
            .and(header("Authorization", "Bearer abc-123"))
            .and(body_json(json!({"prune": false, "appNamespace": "argocd"})))
            .respond_with(ResponseTemplate::new(200).set_body_raw("{}", "application/json"))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/v1/applications/grafana/sync"))
            .and(body_json(json!({"prune": false})))
            .respond_with(ResponseTemplate::new(200).set_body_raw("{}", "application/json"))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/applications/paperless"))
            .and(query_param("refresh", "normal"))
            .and(query_param("appNamespace", "team"))
            .and(header("Authorization", "Bearer abc-123"))
            .respond_with(ResponseTemplate::new(200).set_body_raw("{}", "application/json"))
            .expect(1)
            .mount(&server)
            .await;
        let out = p
            .execute(
                "argocd/immich",
                "sync",
                &json!({"name": "immich", "namespace": "argocd"}),
            )
            .await
            .unwrap();
        assert_eq!(out.message.as_deref(), Some("immich: sync requested"));
        assert!(out.refresh);
        // Without a namespace in the list, none is sent.
        p.execute(
            "argocd/grafana",
            "sync",
            &json!({"name": "grafana", "namespace": null}),
        )
        .await
        .unwrap();
        let out = p
            .execute(
                "team/paperless",
                "refresh",
                &json!({"name": "paperless", "namespace": "team"}),
            )
            .await
            .unwrap();
        assert_eq!(out.message.as_deref(), Some("paperless: refresh requested"));
        assert!(out.refresh);
    }

    #[tokio::test]
    async fn foreign_names_and_unknown_commands_are_refused() {
        let (server, p) = setup(false).await;
        mock_apps(&server).await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        for (id, cmd, args) in [
            (
                "argocd/immich",
                "sync",
                json!({"name": "loki", "namespace": "argocd"}),
            ),
            (
                "argocd/immich",
                "sync",
                json!({"name": "immich", "namespace": "team"}),
            ),
            ("argocd/immich", "sync", json!({})),
            (
                "argocd/gone",
                "sync",
                json!({"name": "gone", "namespace": "argocd"}),
            ),
            (
                "team/immich",
                "sync",
                json!({"name": "immich", "namespace": "team"}),
            ),
            (
                "argocd/immich",
                "delete",
                json!({"name": "immich", "namespace": "argocd"}),
            ),
            (
                "argocd/immich",
                "rollback",
                json!({"name": "immich", "namespace": "argocd"}),
            ),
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
    async fn status_follows_health_sync_and_the_last_operation() {
        let (server, p) = setup(false).await;
        mock_apps(&server).await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        let immich = by_id("argocd/immich");
        assert_eq!(immich.health, Health::Ok);
        assert_eq!(immich.detail.as_deref(), Some("Synced · Healthy"));
        assert!(
            immich
                .url
                .as_deref()
                .unwrap()
                .ends_with("/applications/argocd/immich")
        );
        assert_eq!(
            by_id("team/paperless").health,
            Health::Degraded,
            "OutOfSync"
        );
        let grafana = by_id("argocd/grafana");
        assert_eq!(grafana.health, Health::Down);
        assert_eq!(
            grafana.detail.as_deref(),
            Some("Synced · Degraded: Deployment grafana has 0 ready pods")
        );
        assert_eq!(by_id("argocd/loki").health, Health::Degraded, "Progressing");
        let vault = by_id("argocd/vault");
        assert_eq!(vault.health, Health::Degraded);
        assert_eq!(
            vault.detail.as_deref(),
            Some("sync failed: one or more objects failed to apply")
        );
        assert_eq!(by_id("argocd/old").health, Health::Down, "Missing");
        assert_eq!(
            by_id("argocd/paused").health,
            Health::Ok,
            "suspended on purpose"
        );
        assert_eq!(by_id("argocd/new").health, Health::Unknown);
        assert_eq!(checks.len(), 8);
        // Every poll asks the server again.
        let _ = p.0.poll().await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
    }

    #[test]
    fn repository_addresses_lose_credentials_and_the_git_suffix() {
        let app = |repo: &str| Application {
            name: "a".into(),
            namespace: None,
            project: None,
            dest_namespace: None,
            dest_cluster: None,
            repo_url: Some(repo.into()),
            path: None,
            target_revision: None,
            sync: None,
            revision: None,
            health: None,
            health_message: None,
            operation: None,
            operation_message: None,
        };
        assert_eq!(
            app("https://user:pass@git.example.internal/org/repo.git/").repo_web_url(),
            Some("https://git.example.internal/org/repo".to_owned())
        );
        assert_eq!(
            app("ssh://git@git.example.internal/org/repo").repo_web_url(),
            None
        );
        assert_eq!(app("not a url").repo_web_url(), None);
    }

    #[tokio::test]
    async fn rejected_tokens_are_reported_without_the_secret() {
        let (server, p) = setup(false).await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_string(r#"{"error":"invalid token abc-123","code":16}"#),
            )
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(!e.message.contains("abc-123"), "{}", e.message);
        let e = p.0.poll().await.unwrap_err();
        assert!(!e.message.contains("abc-123"), "{}", e.message);
    }

    #[tokio::test]
    async fn links_and_requests_keep_a_base_path() {
        let (server, p) = instance(false, "/argo/", true, "").await;
        Mock::given(method("GET"))
            .and(path("/argo/api/v1/applications"))
            .and(header("Authorization", "Bearer abc-123"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(APPS, "application/json"))
            .mount(&server)
            .await;
        let items = p.search(&q("")).await.unwrap();
        let expected = format!("{}/argo/applications/argocd/immich", server.uri());
        assert!(matches!(
            &items[0].actions[0].kind,
            ActionKind::Open { target } if *target == expected
        ));
    }

    #[tokio::test]
    async fn a_missing_token_asks_nothing() {
        let (server, p) = instance(false, "", false, "").await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(p.0.poll().await.is_err());
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_slow_server_is_reported_as_unavailable() {
        let (server, p) = instance(false, "", true, "timeout = \"1s\"\n").await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(APPS, "application/json")
                    .set_delay(Duration::from_secs(5)),
            )
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable, "{e}");
    }

    #[tokio::test]
    async fn search_keeps_the_last_list_while_the_server_fails_but_the_status_does_not() {
        let (server, p) = setup(false).await;
        mock_apps(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 8);
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        // Past the time to live: the list is fetched again, which fails.
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        assert_eq!(p.search(&q("")).await.unwrap().len(), 8, "the last list");
        assert!(!server.received_requests().await.unwrap().is_empty());
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable);
    }
}
