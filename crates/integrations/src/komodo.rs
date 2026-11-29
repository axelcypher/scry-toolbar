//! Komodo: servers, stacks, deployments and procedures of a Komodo core.
//!
//! The API takes `POST /read` and `POST /execute` with `{"type": <request>, "params": {…}}` and
//! answers without an envelope. The four lists are fetched at once and cached briefly, so typing
//! does not ask Komodo on every key; a list that cannot be read is left out and reported, the
//! others stay usable. Actions deploy, start, restart, stop and pull stacks and deployments and
//! run procedures; deploying what runs recreates its containers and asks first like a restart.
//! Status: servers that are not ok, stacks and deployments that are unhealthy (degraded, as a
//! Docker container whose health check fails), restarting or dead (down), failed procedures and
//! lists that could not be read. Stopped stacks are no problem: they are stopped on purpose.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use scry_config::integrations::KomodoConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, ActionOutcome, Badge, Icon, Item, Preview, Provider, ProviderError,
    ProviderInfo, Query, Risk, Tone,
};
use scry_net::{Http, RequestBuilder};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::common::{
    self, AnsweredParts, Cache, Credential, Ctx, Kind, SignInGuard, nullable, present,
};

pub const KIND: Kind = Kind {
    key: "komodo",
    label: "Komodo",
    keyword: "ko",
    icon: "box",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(30),
    inventory_ttl: Duration::from_secs(15),
    actions: true,
};

/// Longest error text of a server shown in a check.
const MAX_ERROR_CHARS: usize = 160;

/// The name of a resource, or its id when it has none.
fn label<'a>(name: &'a str, id: &'a str) -> &'a str {
    if name.trim().is_empty() { id } else { name }
}

/// A state in lower case (`NotOk` → `notok`); `unknown` when it is missing.
fn state_of(state: Option<&str>) -> String {
    state
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_ascii_lowercase()
}

/// A server with a Komodo periphery (`ListServers`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Server {
    #[serde(deserialize_with = "nullable")]
    pub id: String,
    #[serde(deserialize_with = "nullable")]
    pub name: String,
    /// Tag ids.
    #[serde(deserialize_with = "nullable")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "nullable")]
    pub info: ServerInfo,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ServerInfo {
    /// `Ok`, `NotOk` or `Disabled`.
    pub state: Option<String>,
    /// Version of the periphery.
    pub version: Option<String>,
    pub region: Option<String>,
    /// Why the periphery cannot be reached: a text or `{"error": …}`.
    pub err: Option<Value>,
}

impl ServerInfo {
    fn error_text(&self) -> Option<String> {
        let text = match self.err.as_ref()? {
            Value::String(s) => s.as_str(),
            Value::Object(o) => o.get("error").and_then(Value::as_str)?,
            _ => return None,
        };
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        Some(match text.char_indices().nth(MAX_ERROR_CHARS) {
            Some((at, _)) => format!("{}…", &text[..at]),
            None => text.to_owned(),
        })
    }
}

/// A Docker Compose stack (`ListStacks`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Stack {
    #[serde(deserialize_with = "nullable")]
    pub id: String,
    #[serde(deserialize_with = "nullable")]
    pub name: String,
    /// Tag ids.
    #[serde(deserialize_with = "nullable")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "nullable")]
    pub info: StackInfo,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct StackInfo {
    pub server_id: Option<String>,
    /// `running`, `down`, `stopped`, `deploying`, `restarting`, `unhealthy`, `paused`,
    /// `created`, `removing`, `dead` or `unknown`.
    pub state: Option<String>,
    /// Short summary, e.g. `running(3)`.
    pub status: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub services: Vec<StackService>,
    /// `owner/repo` of a stack from a Git repository.
    pub repo: Option<String>,
    pub branch: Option<String>,
    pub repo_link: Option<String>,
    /// The commit that is deployed.
    pub deployed_hash: Option<String>,
    /// The newest commit of the branch.
    pub latest_hash: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct StackService {
    #[serde(deserialize_with = "nullable")]
    pub service: String,
    pub image: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub update_available: bool,
}

impl Stack {
    /// The commit of the branch differs from the deployed one.
    fn behind(&self) -> bool {
        match (
            present(self.info.deployed_hash.as_deref()),
            present(self.info.latest_hash.as_deref()),
        ) {
            (Some(deployed), Some(latest)) => deployed != latest,
            _ => false,
        }
    }

    fn update_available(&self) -> bool {
        self.info.services.iter().any(|s| s.update_available)
    }

    /// The repository page, if it is a web address.
    fn repo_link(&self) -> Option<String> {
        let link = present(self.info.repo_link.as_deref())?;
        url::Url::parse(link)
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .map(|u| u.to_string())
    }
}

/// A single container deployment (`ListDeployments`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Deployment {
    #[serde(deserialize_with = "nullable")]
    pub id: String,
    #[serde(deserialize_with = "nullable")]
    pub name: String,
    /// Tag ids.
    #[serde(deserialize_with = "nullable")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "nullable")]
    pub info: DeploymentInfo,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct DeploymentInfo {
    /// `running`, `exited`, `not_deployed`, `restarting`, `paused`, `dead`, `unknown`, …
    pub state: Option<String>,
    /// The container's status, e.g. `Up 3 hours`.
    pub status: Option<String>,
    pub image: Option<String>,
    pub server_id: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub update_available: bool,
}

/// A procedure (`ListProcedures`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Procedure {
    #[serde(deserialize_with = "nullable")]
    pub id: String,
    #[serde(deserialize_with = "nullable")]
    pub name: String,
    /// Tag ids.
    #[serde(deserialize_with = "nullable")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "nullable")]
    pub info: ProcedureInfo,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ProcedureInfo {
    /// `Ok`, `Running`, `Failed` or `Unknown`.
    pub state: Option<String>,
    /// Unix time in milliseconds.
    pub last_run_at: Option<i64>,
}

/// The four read requests of an inventory; each is also its part in [`Inventory::parts`].
const LIST_SERVERS: &str = "ListServers";
const LIST_STACKS: &str = "ListStacks";
const LIST_DEPLOYMENTS: &str = "ListDeployments";
const LIST_PROCEDURES: &str = "ListProcedures";

/// Everything Komodo lists.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inventory {
    pub servers: Vec<Server>,
    pub stacks: Vec<Stack>,
    pub deployments: Vec<Deployment>,
    pub procedures: Vec<Procedure>,
    /// Lists that could not be read: the request (`ListStacks`) and why.
    pub failed: Vec<(&'static str, String)>,
    /// When each list last answered (by request), and which ones are taken over.
    pub parts: AnsweredParts,
}

impl Inventory {
    /// Takes the lists that could not be read from `previous` (see `kubernetes::Inventory`):
    /// a list that fails once does not make its resources and their problems vanish. A list is
    /// taken over only while its last real answer is younger than `limit`; its resources are
    /// stale in the search.
    fn carry_over(&mut self, previous: &Inventory, limit: Duration) {
        for (request, _) in &self.failed {
            if !self.parts.carry(&previous.parts, request, limit) {
                continue;
            }
            match *request {
                LIST_SERVERS => self.servers = previous.servers.clone(),
                LIST_STACKS => self.stacks = previous.stacks.clone(),
                LIST_DEPLOYMENTS => self.deployments = previous.deployments.clone(),
                LIST_PROCEDURES => self.procedures = previous.procedures.clone(),
                _ => {}
            }
        }
    }

    fn server_name(&self, id: Option<&str>) -> Option<&str> {
        let id = present(id)?;
        self.servers
            .iter()
            .find(|s| s.id == id)
            .map(|s| label(&s.name, &s.id))
    }

    /// The id and name of the resource an item stands for (`stack/<id>`, …).
    /// The resource of an item: its id, name and state (in lower case).
    fn find(&self, target: Target, item_id: &str) -> Option<(&str, &str, String)> {
        let id = item_id.strip_prefix(target.key())?.strip_prefix('/')?;
        let pick = |rid: &'_ str| !id.is_empty() && rid == id;
        match target {
            Target::Stack => self.stacks.iter().find(|s| pick(&s.id)).map(|s| {
                (
                    s.id.as_str(),
                    label(&s.name, &s.id),
                    state_of(s.info.state.as_deref()),
                )
            }),
            Target::Deployment => self.deployments.iter().find(|d| pick(&d.id)).map(|d| {
                (
                    d.id.as_str(),
                    label(&d.name, &d.id),
                    state_of(d.info.state.as_deref()),
                )
            }),
            Target::Procedure => self.procedures.iter().find(|p| pick(&p.id)).map(|p| {
                (
                    p.id.as_str(),
                    label(&p.name, &p.id),
                    state_of(p.info.state.as_deref()),
                )
            }),
        }
    }
}

/// The kind of resource a command runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Stack,
    Deployment,
    Procedure,
}

impl Target {
    /// Prefix of the item id and name of the request parameter.
    fn key(self) -> &'static str {
        match self {
            Self::Stack => "stack",
            Self::Deployment => "deployment",
            Self::Procedure => "procedure",
        }
    }
}

/// An execution: the action id, Komodo's request type, labels, risk and the states it fits.
struct Command {
    id: &'static str,
    request: &'static str,
    target: Target,
    de: &'static str,
    en: &'static str,
    risk: Risk,
    /// States (in lower case) in which it is offered.
    when: &'static [&'static str],
    /// States in which it interrupts what runs and is therefore dangerous.
    dangerous_in: &'static [&'static str],
}

impl Command {
    /// The risk in a state: deploying a running stack recreates its containers.
    fn risk_in(&self, state: &str) -> Risk {
        if self.dangerous_in.contains(&state) {
            Risk::Dangerous
        } else {
            self.risk
        }
    }
}

const COMMANDS: &[Command] = &[
    Command {
        id: "stack.deploy",
        request: "DeployStack",
        target: Target::Stack,
        de: "Deployen",
        en: "Deploy",
        risk: Risk::Change,
        when: &[
            "running",
            "unhealthy",
            "restarting",
            "paused",
            "down",
            "stopped",
            "created",
            "dead",
        ],
        dangerous_in: &["running", "unhealthy", "restarting", "paused"],
    },
    Command {
        id: "stack.start",
        request: "StartStack",
        target: Target::Stack,
        de: "Starten",
        en: "Start",
        risk: Risk::Change,
        when: &["down", "stopped", "created"],
        dangerous_in: &[],
    },
    Command {
        id: "stack.restart",
        request: "RestartStack",
        target: Target::Stack,
        de: "Neu starten",
        en: "Restart",
        risk: Risk::Dangerous,
        when: &["running", "unhealthy", "restarting"],
        dangerous_in: &[],
    },
    Command {
        id: "stack.stop",
        request: "StopStack",
        target: Target::Stack,
        de: "Stoppen",
        en: "Stop",
        risk: Risk::Dangerous,
        when: &["running", "unhealthy", "restarting", "paused"],
        dangerous_in: &[],
    },
    Command {
        id: "stack.pull",
        request: "PullStack",
        target: Target::Stack,
        de: "Images ziehen",
        en: "Pull images",
        risk: Risk::Change,
        when: &["running", "unhealthy"],
        dangerous_in: &[],
    },
    Command {
        id: "deployment.deploy",
        request: "Deploy",
        target: Target::Deployment,
        de: "Deployen",
        en: "Deploy",
        risk: Risk::Change,
        when: &[
            "running",
            "exited",
            "not_deployed",
            "restarting",
            "paused",
            "created",
            "dead",
        ],
        dangerous_in: &["running", "restarting", "paused"],
    },
    Command {
        id: "deployment.start",
        request: "StartDeployment",
        target: Target::Deployment,
        de: "Starten",
        en: "Start",
        risk: Risk::Change,
        when: &["exited", "created"],
        dangerous_in: &[],
    },
    Command {
        id: "deployment.restart",
        request: "RestartDeployment",
        target: Target::Deployment,
        de: "Neu starten",
        en: "Restart",
        risk: Risk::Dangerous,
        when: &["running", "restarting"],
        dangerous_in: &[],
    },
    Command {
        id: "deployment.stop",
        request: "StopDeployment",
        target: Target::Deployment,
        de: "Stoppen",
        en: "Stop",
        risk: Risk::Dangerous,
        when: &["running", "restarting", "paused"],
        dangerous_in: &[],
    },
    // A procedure may stop or destroy anything; what it does is not known here.
    Command {
        id: "procedure.run",
        request: "RunProcedure",
        target: Target::Procedure,
        de: "Ausführen",
        en: "Run",
        risk: Risk::Dangerous,
        when: &["ok", "failed", "unknown"],
        dangerous_in: &[],
    },
];

/// The API key and secret for one round of requests.
struct Keys {
    key: SecretString,
    secret: SecretString,
    /// Both, for the sign-in guard.
    both: SecretString,
}

/// A Komodo core: search provider and status source.
pub struct Komodo {
    cfg: KomodoConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Inventory>,
    /// An API key Komodo rejected is not sent on every search and poll.
    guard: SignInGuard,
}

impl std::fmt::Debug for Komodo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Komodo")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Komodo {
    pub fn new(cfg: KomodoConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            guard: SignInGuard::new(Credential::Key),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// Key and secret. `Err` with the remembered rejection while Komodo's last refusal of them
    /// is recent.
    async fn keys(&self) -> Result<Keys, ProviderError> {
        let key = self
            .ctx
            .credential(&self.cfg, "api_key", self.cfg.api_key.as_ref())
            .await?;
        let secret = self
            .ctx
            .credential(&self.cfg, "api_secret", self.cfg.api_secret.as_ref())
            .await?;
        let both = SecretString::new(format!(
            "{}
{}",
            key.expose(),
            secret.expose()
        ));
        self.guard.check(&both, &self.ctx)?;
        Ok(Keys { key, secret, both })
    }

    /// `POST <path>` with the API key and the body `{"type": <request>, "params": <params>}`.
    fn request(
        &self,
        http: &Http,
        keys: &Keys,
        path: &str,
        request: &str,
        params: Value,
    ) -> Result<RequestBuilder, ProviderError> {
        let builder = http
            .post(path)?
            .json(&json!({ "type": request, "params": params }));
        let builder = http.secret_header(builder, "X-Api-Key", keys.key.expose())?;
        Ok(http.secret_header(builder, "X-Api-Secret", keys.secret.expose())?)
    }

    async fn read<T: DeserializeOwned>(
        &self,
        http: &Http,
        keys: &Keys,
        request: &str,
    ) -> Result<T, ProviderError> {
        let req = self.request(http, keys, "read", request, json!({}))?;
        Ok(self.guard.note(&keys.both, http.json(req).await)?)
    }

    /// Servers, stacks, deployments and procedures (cached).
    pub async fn inventory(&self) -> Result<Arc<Inventory>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    /// The four lists. One that fails is left out and noted in [`Inventory::failed`]; only when
    /// all four fail (no answer, rejected keys) is the whole fetch an error.
    async fn fetch(&self, http: &Http) -> Result<Inventory, ProviderError> {
        let keys = self.keys().await?;
        let (servers, stacks, deployments, procedures) = tokio::join!(
            self.read::<Vec<Server>>(http, &keys, LIST_SERVERS),
            self.read::<Vec<Stack>>(http, &keys, LIST_STACKS),
            self.read::<Vec<Deployment>>(http, &keys, LIST_DEPLOYMENTS),
            self.read::<Vec<Procedure>>(http, &keys, LIST_PROCEDURES),
        );
        let mut failed: Vec<(&'static str, ProviderError)> = Vec::new();
        let mut parts = AnsweredParts::default();
        let mut inv = Inventory {
            servers: part(LIST_SERVERS, servers, &mut failed, &mut parts),
            stacks: part(LIST_STACKS, stacks, &mut failed, &mut parts),
            deployments: part(LIST_DEPLOYMENTS, deployments, &mut failed, &mut parts),
            procedures: part(LIST_PROCEDURES, procedures, &mut failed, &mut parts),
            failed: Vec::new(),
            parts,
        };
        if failed.len() == 4 {
            let (_, e) = failed.swap_remove(0);
            return Err(e);
        }
        for (request, e) in &failed {
            tracing::debug!(request, error = %e, "Komodo list not readable; the last answer is kept");
        }
        inv.failed = failed.into_iter().map(|(r, e)| (r, e.message)).collect();
        if let Some(previous) = self.cache.last() {
            inv.carry_over(&previous, self.cache.max_age());
        }
        // Without an id nothing can be opened or run.
        inv.servers.retain(|r| !r.id.is_empty());
        inv.stacks.retain(|r| !r.id.is_empty());
        inv.deployments.retain(|r| !r.id.is_empty());
        inv.procedures.retain(|r| !r.id.is_empty());
        Ok(inv)
    }

    /// The page of a resource in the web interface: `<url>/<section>/<id>`.
    fn ui_url(&self, section: &str, id: &str) -> String {
        let mut url = self.cfg.url.as_url().clone();
        url.set_query(None);
        url.set_fragment(None);
        if let Ok(mut segments) = url.path_segments_mut() {
            segments.pop_if_empty().extend([section, id]);
        }
        url.to_string()
    }

    /// The text and tone of a state (in lower case).
    fn state_badge(&self, state: &str) -> Badge {
        let (de, en, tone) = match state {
            "running" => ("läuft", "running", Tone::Ok),
            "ok" => ("ok", "ok", Tone::Ok),
            "deploying" => ("wird deployt", "deploying", Tone::Info),
            "removing" => ("wird entfernt", "removing", Tone::Info),
            "unhealthy" => ("ungesund", "unhealthy", Tone::Warning),
            "restarting" => ("startet neu", "restarting", Tone::Error),
            "paused" => ("pausiert", "paused", Tone::Warning),
            "stopped" => ("gestoppt", "stopped", Tone::Neutral),
            "down" => ("heruntergefahren", "down", Tone::Neutral),
            "exited" => ("beendet", "exited", Tone::Neutral),
            "created" => ("erstellt", "created", Tone::Neutral),
            "not_deployed" => ("nicht deployt", "not deployed", Tone::Neutral),
            "dead" => ("tot", "dead", Tone::Error),
            "notok" => ("gestört", "not ok", Tone::Error),
            "disabled" => ("deaktiviert", "disabled", Tone::Neutral),
            "failed" => ("fehlgeschlagen", "failed", Tone::Error),
            "unknown" => ("unbekannt", "unknown", Tone::Neutral),
            other => (other, other, Tone::Neutral),
        };
        Badge::new(self.ctx.tr(de, en), tone)
    }

    /// The fields every result has: title, icon, the link into Komodo and the state.
    fn base_item(&self, target: &str, section: &str, id: &str, name: &str, state: &str) -> Item {
        Item::new(format!("{target}/{id}"), label(name, id))
            .action(Action::new(
                "open",
                self.ctx.tr("In Komodo öffnen", "Open in Komodo"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.ui_url(section, id),
                },
            ))
            .badge(self.state_badge(state))
    }

    /// Adds the commands that fit the state, then "copy id".
    fn with_commands(&self, mut item: Item, target: Target, id: &str, state: &str) -> Item {
        for c in COMMANDS
            .iter()
            .filter(|c| c.target == target && c.when.contains(&state))
        {
            // The state goes along: the risk was decided for it (see `execute`).
            item = item.action(Action::invoke(
                c.id,
                self.ctx.tr(c.de, c.en),
                c.risk_in(state),
                json!({ "id": id, "state": state }),
            ));
        }
        item.action(Action::copy(
            "copy-id",
            self.ctx.tr("ID kopieren", "Copy ID"),
            id.to_owned(),
        ))
    }

    fn server_item(&self, s: &Server) -> Item {
        let ctx = &self.ctx;
        let state = state_of(s.info.state.as_deref());
        let mut parts = vec!["Server".to_owned()];
        if let Some(v) = present(s.info.version.as_deref()) {
            parts.push(format!("v{}", v.trim_start_matches('v')));
        }
        if let Some(r) = present(s.info.region.as_deref()) {
            parts.push(r.to_owned());
        }
        let mut rows = vec![
            (ctx.tr("Typ", "Type").to_owned(), "Server".to_owned()),
            (
                ctx.tr("Zustand", "State").to_owned(),
                self.state_badge(&state).text,
            ),
        ];
        if let Some(v) = present(s.info.version.as_deref()) {
            rows.push(("Version".to_owned(), v.to_owned()));
        }
        if let Some(r) = present(s.info.region.as_deref()) {
            rows.push(("Region".to_owned(), r.to_owned()));
        }
        if let Some(e) = s.info.error_text() {
            rows.push((ctx.tr("Fehler", "Error").to_owned(), e));
        }
        let item = self
            .base_item("server", "servers", &s.id, &s.name, &state)
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("server".to_owned()));
        item.action(Action::copy(
            "copy-id",
            ctx.tr("ID kopieren", "Copy ID"),
            s.id.clone(),
        ))
        .preview(Preview::Table(rows))
    }

    fn stack_item(&self, inv: &Inventory, s: &Stack) -> Item {
        let ctx = &self.ctx;
        let state = state_of(s.info.state.as_deref());
        let server = inv.server_name(s.info.server_id.as_deref());
        let mut parts = vec!["Stack".to_owned()];
        if let Some(n) = server {
            parts.push(n.to_owned());
        }
        parts.push(
            present(s.info.status.as_deref())
                .map_or_else(|| self.state_badge(&state).text, str::to_owned),
        );
        let mut item = self
            .base_item("stack", "stacks", &s.id, &s.name, &state)
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("box".to_owned()));
        if s.behind() {
            item = item.badge(Badge::new(
                ctx.tr("nicht deployt", "not deployed"),
                Tone::Warning,
            ));
        }
        if s.update_available() {
            item = item.badge(Badge::new("Update", Tone::Info));
        }
        if let Some(n) = server {
            item = item.keyword(n.to_owned());
        }
        for svc in &s.info.services {
            if !svc.service.is_empty() {
                item = item.keyword(svc.service.clone());
            }
            if let Some(image) = present(svc.image.as_deref()) {
                item = item.keyword(image.to_owned());
            }
        }
        if let Some(r) = present(s.info.repo.as_deref()) {
            item = item.keyword(r.to_owned());
        }
        if let Some(link) = s.repo_link() {
            item = item.action(Action::new(
                "open-repo",
                ctx.tr("Repository öffnen", "Open repository"),
                Risk::Safe,
                ActionKind::Open { target: link },
            ));
        }
        let mut rows = vec![(ctx.tr("Typ", "Type").to_owned(), "Stack".to_owned())];
        if let Some(n) = server {
            rows.push(("Server".to_owned(), n.to_owned()));
        }
        rows.push((
            ctx.tr("Zustand", "State").to_owned(),
            self.state_badge(&state).text,
        ));
        if let Some(st) = present(s.info.status.as_deref()) {
            rows.push(("Status".to_owned(), st.to_owned()));
        }
        if let Some(r) = present(s.info.repo.as_deref()) {
            let text = match present(s.info.branch.as_deref()) {
                Some(b) => format!("{r} @ {b}"),
                None => r.to_owned(),
            };
            rows.push(("Repository".to_owned(), text));
        }
        if let Some(h) = present(s.info.deployed_hash.as_deref()) {
            rows.push((ctx.tr("Deployt", "Deployed").to_owned(), h.to_owned()));
        }
        if let Some(h) = present(s.info.latest_hash.as_deref()) {
            rows.push((ctx.tr("Neuester Stand", "Latest").to_owned(), h.to_owned()));
        }
        let services: Vec<&str> = s
            .info
            .services
            .iter()
            .map(|svc| svc.service.as_str())
            .filter(|n| !n.is_empty())
            .collect();
        if !services.is_empty() {
            rows.push((
                ctx.tr("Dienste", "Services").to_owned(),
                services.join(", "),
            ));
        }
        let updates: Vec<&str> = s
            .info
            .services
            .iter()
            .filter(|svc| svc.update_available)
            .map(|svc| svc.service.as_str())
            .collect();
        if !updates.is_empty() {
            rows.push(("Updates".to_owned(), updates.join(", ")));
        }
        self.with_commands(item, Target::Stack, &s.id, &state)
            .preview(Preview::Table(rows))
    }

    fn deployment_item(&self, inv: &Inventory, d: &Deployment) -> Item {
        let ctx = &self.ctx;
        let state = state_of(d.info.state.as_deref());
        let server = inv.server_name(d.info.server_id.as_deref());
        let mut parts = vec!["Deployment".to_owned()];
        if let Some(n) = server {
            parts.push(n.to_owned());
        }
        parts.push(
            present(d.info.status.as_deref())
                .map_or_else(|| self.state_badge(&state).text, str::to_owned),
        );
        let mut item = self
            .base_item("deployment", "deployments", &d.id, &d.name, &state)
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("container".to_owned()));
        if d.info.update_available {
            item = item.badge(Badge::new("Update", Tone::Info));
        }
        if let Some(n) = server {
            item = item.keyword(n.to_owned());
        }
        if let Some(image) = present(d.info.image.as_deref()) {
            item = item.keyword(image.to_owned());
        }
        let mut rows = vec![(ctx.tr("Typ", "Type").to_owned(), "Deployment".to_owned())];
        if let Some(n) = server {
            rows.push(("Server".to_owned(), n.to_owned()));
        }
        rows.push((
            ctx.tr("Zustand", "State").to_owned(),
            self.state_badge(&state).text,
        ));
        if let Some(st) = present(d.info.status.as_deref()) {
            rows.push(("Status".to_owned(), st.to_owned()));
        }
        if let Some(image) = present(d.info.image.as_deref()) {
            rows.push(("Image".to_owned(), image.to_owned()));
        }
        self.with_commands(item, Target::Deployment, &d.id, &state)
            .preview(Preview::Table(rows))
    }

    fn procedure_item(&self, p: &Procedure, now_ms: i64) -> Item {
        let ctx = &self.ctx;
        let state = state_of(p.info.state.as_deref());
        let kind = ctx.tr("Prozedur", "Procedure");
        let last = p
            .info
            .last_run_at
            .filter(|t| *t > 0)
            .map(|t| ago(t, now_ms, ctx.german));
        let mut parts = vec![kind.to_owned()];
        if let Some(l) = &last {
            parts.push(format!("{} {l}", ctx.tr("zuletzt", "last run")));
        }
        let item = self
            .base_item("procedure", "procedures", &p.id, &p.name, &state)
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("play".to_owned()));
        let mut rows = vec![
            (ctx.tr("Typ", "Type").to_owned(), kind.to_owned()),
            (
                ctx.tr("Zustand", "State").to_owned(),
                self.state_badge(&state).text,
            ),
        ];
        if let Some(l) = last {
            rows.push((ctx.tr("Letzter Lauf", "Last run").to_owned(), l));
        }
        self.with_commands(item, Target::Procedure, &p.id, &state)
            .preview(Preview::Table(rows))
    }
}

/// The list of one part of the inventory, or nothing when it failed (noted in `failed`).
fn part<T>(
    request: &'static str,
    list: Result<Vec<T>, ProviderError>,
    failed: &mut Vec<(&'static str, ProviderError)>,
    parts: &mut AnsweredParts,
) -> Vec<T> {
    match list {
        Ok(list) => {
            parts.answered(request);
            list
        }
        Err(e) => {
            failed.push((request, e));
            Vec::new()
        }
    }
}

/// Now as Unix time in milliseconds.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// How long ago a Unix time in milliseconds was: "vor 5 min" / "5 min ago".
fn ago(at_ms: i64, now_ms: i64, german: bool) -> String {
    let secs = now_ms.saturating_sub(at_ms).max(0) / 1000;
    let amount = match secs {
        s if s < 60 => return (if german { "gerade eben" } else { "just now" }).to_owned(),
        s if s < 3600 => format!("{} min", s / 60),
        s if s < 86_400 => format!("{} h", s / 3600),
        s if german => format!("{} T", s / 86_400),
        s => format!("{} d", s / 86_400),
    };
    if german {
        format!("vor {amount}")
    } else {
        format!("{amount} ago")
    }
}

/// The search provider of a Komodo core.
#[derive(Debug, Clone)]
pub struct KomodoProvider(pub Arc<Komodo>);

#[async_trait]
impl Provider for KomodoProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let k = &self.0;
        let inv = k.inventory().await?;
        let now = now_ms();
        let mut out = Vec::with_capacity(
            inv.servers.len() + inv.stacks.len() + inv.deployments.len() + inv.procedures.len(),
        );
        let stale = k.cache.stale();
        // Resources of a list taken over from an earlier answer are stale as well.
        let mark = |request: &str| {
            let stale = stale || inv.parts.is_carried(request);
            move |item: Item| common::mark_stale_one(item, stale, &k.ctx)
        };
        out.extend(
            inv.servers
                .iter()
                .map(|s| k.server_item(s))
                .map(mark(LIST_SERVERS)),
        );
        out.extend(
            inv.stacks
                .iter()
                .map(|s| k.stack_item(&inv, s))
                .map(mark(LIST_STACKS)),
        );
        out.extend(
            inv.deployments
                .iter()
                .map(|d| k.deployment_item(&inv, d))
                .map(mark(LIST_DEPLOYMENTS)),
        );
        out.extend(
            inv.procedures
                .iter()
                .map(|p| k.procedure_item(p, now))
                .map(mark(LIST_PROCEDURES)),
        );
        Ok(out)
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let k = &self.0;
        let c = COMMANDS
            .iter()
            .find(|c| c.id == command)
            .ok_or_else(|| ProviderError::invalid(format!("unknown action {command:?}")))?;
        let inv = k.inventory().await?;
        let (id, name, state) = inv
            .find(c.target, item_id)
            .ok_or_else(|| ProviderError::invalid(format!("{item_id} is no longer in Komodo")))?;
        if args.get("id").and_then(Value::as_str) != Some(id) {
            return Err(ProviderError::invalid(format!(
                "the action does not belong to this {}",
                c.target.key()
            )));
        }
        // The confirmation was asked for the state at the time of the search. A stack that runs
        // by now would be interrupted without the question that state needs.
        let asked = args.get("state").and_then(Value::as_str).unwrap_or(&state);
        if c.risk_in(&state) > c.risk_in(asked) {
            return Err(ProviderError::invalid(if k.ctx.german {
                format!("{name} ist inzwischen {state}; bitte erneut suchen und bestätigen")
            } else {
                format!("{name} is {state} by now; search again and confirm")
            })
            .with_code("state-changed"));
        }
        let mut params = Map::new();
        params.insert(c.target.key().to_owned(), Value::String(id.to_owned()));
        let keys = k.keys().await?;
        let req = k.request(&k.http, &keys, "execute", c.request, Value::Object(params))?;
        k.guard.note(&keys.both, k.http.send(req).await)?;
        k.cache.invalidate();
        let msg = if k.ctx.german {
            format!("{name}: {} angefordert", c.de)
        } else {
            format!("{name}: {} requested", c.en.to_lowercase())
        };
        Ok(ActionOutcome::message(msg).refreshed())
    }
}

#[async_trait]
impl StatusSource for Komodo {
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
        let inv = self.cache.get_fresh(|| self.fetch(&self.check)).await?;
        let ctx = &self.ctx;
        let mut out = Vec::new();
        for (request, error) in &inv.failed {
            let (id, de, en) = match *request {
                LIST_SERVERS => ("servers", "Server", "Servers"),
                LIST_STACKS => ("stacks", "Stacks", "Stacks"),
                LIST_DEPLOYMENTS => ("deployments", "Deployments", "Deployments"),
                _ => ("procedures", "Prozeduren", "Procedures"),
            };
            out.push(
                Check::new(format!("list/{id}"), ctx.tr(de, en), Health::Unknown).detail(format!(
                    "{}: {error}",
                    ctx.tr("nicht lesbar", "not readable")
                )),
            );
        }
        for s in &inv.servers {
            let url = self.ui_url("servers", &s.id);
            let check = |h| Check::new(format!("server/{}", s.id), label(&s.name, &s.id), h);
            match state_of(s.info.state.as_deref()).as_str() {
                "ok" => out.push(check(Health::Ok).url(url)),
                "notok" => out.push(
                    check(Health::Down)
                        .detail(s.info.error_text().unwrap_or_else(|| {
                            ctx.tr("nicht erreichbar", "unreachable").to_owned()
                        }))
                        .url(url),
                ),
                // Disabled on purpose, or not known yet.
                _ => {}
            }
        }
        // Stacks and deployments: what runs is ok, what was stopped is no check at all.
        let workloads = inv
            .stacks
            .iter()
            .map(|s| {
                (
                    "stack",
                    "stacks",
                    &s.id,
                    &s.name,
                    &s.info.state,
                    &s.info.status,
                    &s.info.server_id,
                )
            })
            .chain(inv.deployments.iter().map(|d| {
                (
                    "deployment",
                    "deployments",
                    &d.id,
                    &d.name,
                    &d.info.state,
                    &d.info.status,
                    &d.info.server_id,
                )
            }));
        for (kind, section, id, name, state, status, server) in workloads {
            let state = state_of(state.as_deref());
            let health = match state.as_str() {
                "running" | "deploying" => Health::Ok,
                // Some services run, others do not.
                "unhealthy" => Health::Degraded,
                "restarting" | "dead" => Health::Down,
                _ => continue,
            };
            let mut detail = Vec::new();
            if let Some(n) = inv.server_name(server.as_deref()) {
                detail.push(n.to_owned());
            }
            detail.push(
                present(status.as_deref())
                    .map_or_else(|| self.state_badge(&state).text, str::to_owned),
            );
            out.push(
                Check::new(format!("{kind}/{id}"), label(name, id), health)
                    .detail(detail.join(" · "))
                    .url(self.ui_url(section, id)),
            );
        }
        let now = now_ms();
        for p in &inv.procedures {
            if state_of(p.info.state.as_deref()) != "failed" {
                continue;
            }
            let mut detail = ctx.tr("fehlgeschlagen", "failed").to_owned();
            if let Some(t) = p.info.last_run_at.filter(|t| *t > 0) {
                detail.push_str(&format!(" · {}", ago(t, now, ctx.german)));
            }
            out.push(
                Check::new(
                    format!("procedure/{}", p.id),
                    label(&p.name, &p.id),
                    Health::Degraded,
                )
                .detail(detail)
                .url(self.ui_url("procedures", &p.id)),
            );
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

    const KEY: &str = "K-test-key-0001";
    const SECRET: &str = "S-test-secret-0002";

    const SERVERS: &str = r#"[
        {"id":"srv1","type":"Server","name":"docker-01","tags":["t1"],"info":{"state":"Ok","version":"2.2.0","region":"","err":null,"extra":1}},
        {"id":"srv2","type":"Server","name":"docker-02","tags":[],"info":{"state":"NotOk","version":"","region":null,"err":{"error":"periphery not reachable","trace":[]}}},
        {"id":"srv3","type":"Server","name":"old-box","info":{"state":"Disabled"}}
    ]"#;

    const STACKS: &str = r#"[
        {"id":"stk1","type":"Stack","name":"photos","tags":["t1"],"info":{"server_id":"srv1","state":"running","status":"running(3)",
          "services":[{"service":"server","image":"ghcr.io/example/photos-server:release","update_available":true},{"service":"redis","image":"redis:7","update_available":false}],
          "repo":"example/homelab","branch":"main","repo_link":"https://git.example.internal/example/homelab","deployed_hash":"abc1234","latest_hash":"def5678"}},
        {"id":"stk2","type":"Stack","name":"wiki","tags":null,"info":{"server_id":"srv1","state":"down","status":null,"services":null,"repo_link":"javascript:alert(1)","deployed_hash":null,"latest_hash":"def5678"}},
        {"id":"stk3","type":"Stack","name":"media","info":{"server_id":"srv2","state":"unhealthy","status":"running(1/2)","deployed_hash":"aaa","latest_hash":"aaa"}},
        {"id":"stk4","type":"Stack","name":"broken","info":{"server_id":"srv1","state":"restarting"}},
        {"id":"stk5","type":"Stack","name":"ghost","info":{"state":"dead"}},
        {"id":"stk6","type":"Stack","name":"paused-off","info":{"server_id":"srv1","state":"stopped"}},
        {"id":"","type":"Stack","name":"no-id","info":{"state":"running"}}
    ]"#;

    const DEPLOYMENTS: &str = r#"[
        {"id":"dep1","type":"Deployment","name":"proxy","info":{"state":"running","status":"Up 3 hours","image":"traefik:v3","server_id":"srv1","update_available":true}},
        {"id":"dep2","type":"Deployment","name":"backup","info":{"state":"exited","status":"Exited (0) 2 hours ago","image":"restic:latest","server_id":"srv2","update_available":false}},
        {"id":"dep3","type":"Deployment","name":"fresh","info":{"state":"not_deployed","image":"example/app:1","server_id":"srv1"}},
        {"id":"dep4","type":"Deployment","name":"looping","info":{"state":"restarting","server_id":"srv1"}}
    ]"#;

    const PROCEDURES: &str = r#"[
        {"id":"proc1","type":"Procedure","name":"nightly","info":{"state":"Ok","last_run_at":1700000000000}},
        {"id":"proc2","type":"Procedure","name":"update-all","info":{"state":"Failed","last_run_at":null}},
        {"id":"proc3","type":"Procedure","name":"busy","info":{"state":"Running"}}
    ]"#;

    async fn setup(german: bool) -> (MockServer, KomodoProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/ko-key", &SecretString::new(KEY), None)
            .unwrap();
        store
            .write("scry/ko-secret", &SecretString::new(SECRET), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let toml = format!(
            "[[integrations.komodo]]\nname = \"home\"\nurl = \"{}\"\napi_key = \"credman:scry/ko-key\"\napi_secret = \"credman:scry/ko-secret\"\n",
            server.uri()
        );
        let l = scry_config::load_str(&toml);
        let cfg = l.config.integrations.komodo.clone().remove(0);
        (server, KomodoProvider(Komodo::new(cfg, ctx).unwrap()))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("ko {text}"),
            text: text.into(),
            keyword: Some("ko".into()),
            generation: 1,
        }
    }

    /// Answers `POST /read` for one request type, only with the API key and secret.
    async fn mock_read(server: &MockServer, request: &str, body: &str) {
        Mock::given(method("POST"))
            .and(path("/read"))
            .and(header("X-Api-Key", KEY))
            .and(header("X-Api-Secret", SECRET))
            .and(header("content-type", "application/json"))
            .and(body_json(json!({ "type": request, "params": {} })))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
            .mount(server)
            .await;
    }

    async fn mock_lists(server: &MockServer) {
        mock_read(server, "ListServers", SERVERS).await;
        mock_read(server, "ListStacks", STACKS).await;
        mock_read(server, "ListDeployments", DEPLOYMENTS).await;
        mock_read(server, "ListProcedures", PROCEDURES).await;
    }

    fn action_ids(item: &Item) -> Vec<&str> {
        item.actions.iter().map(|a| a.id.as_str()).collect()
    }

    fn target(item: &Item, action: &str) -> String {
        match &item.find_action(action).unwrap().kind {
            ActionKind::Open { target } => target.clone(),
            other => panic!("not an open action: {other:?}"),
        }
    }

    #[tokio::test]
    async fn lists_every_resource_with_server_names_badges_and_fitting_actions() {
        let (server, p) = setup(true).await;
        mock_lists(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "server/srv1",
                "server/srv2",
                "server/srv3",
                "stack/stk1",
                "stack/stk2",
                "stack/stk3",
                "stack/stk4",
                "stack/stk5",
                "stack/stk6",
                "deployment/dep1",
                "deployment/dep2",
                "deployment/dep3",
                "deployment/dep4",
                "procedure/proc1",
                "procedure/proc2",
                "procedure/proc3",
            ],
            "a resource without id is left out"
        );
        let by_id = |id: &str| items.iter().find(|i| i.id == id).unwrap();

        let photos = by_id("stack/stk1");
        assert_eq!(photos.title, "photos");
        assert_eq!(
            photos.subtitle.as_deref(),
            Some("Stack · docker-01 · running(3)")
        );
        let badges: Vec<_> = photos.badges.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(badges, ["läuft", "nicht deployt", "Update"]);
        assert_eq!(photos.badges[0].tone, Tone::Ok);
        for k in [
            "server",
            "redis",
            "ghcr.io/example/photos-server:release",
            "redis:7",
            "docker-01",
        ] {
            assert!(photos.keywords.contains(&k.to_owned()), "{k}");
        }
        assert_eq!(
            action_ids(photos),
            [
                "open",
                "open-repo",
                "stack.deploy",
                "stack.restart",
                "stack.stop",
                "stack.pull",
                "copy-id"
            ]
        );
        assert_eq!(
            target(photos, "open"),
            format!("{}/stacks/stk1", server.uri())
        );
        assert_eq!(
            target(photos, "open-repo"),
            "https://git.example.internal/example/homelab"
        );
        let risk = |item: &Item, id: &str| item.find_action(id).unwrap().risk;
        assert_eq!(
            risk(photos, "stack.deploy"),
            Risk::Dangerous,
            "deploying what runs recreates its containers"
        );
        assert_eq!(risk(photos, "stack.pull"), Risk::Change);
        assert_eq!(risk(photos, "stack.restart"), Risk::Dangerous);
        assert_eq!(risk(photos, "stack.stop"), Risk::Dangerous);
        assert_eq!(photos.actions[2].title, "Deployen");
        assert!(matches!(
            &photos.find_action("stack.deploy").unwrap().kind,
            ActionKind::Invoke { command, args } if command == "stack.deploy" && args == &json!({"id": "stk1", "state": "running"})
        ));
        assert!(matches!(
            &photos.find_action("copy-id").unwrap().kind,
            ActionKind::Copy { text } if text == "stk1"
        ));

        // Down: deploy or start; no repository link that is not a web address; one hash alone
        // is no difference.
        let wiki = by_id("stack/stk2");
        assert_eq!(
            wiki.subtitle.as_deref(),
            Some("Stack · docker-01 · heruntergefahren")
        );
        assert_eq!(
            action_ids(wiki),
            ["open", "stack.deploy", "stack.start", "copy-id"]
        );
        assert_eq!(risk(wiki, "stack.deploy"), Risk::Change, "nothing runs");
        assert_eq!(wiki.badges.len(), 1);
        let stopped = by_id("stack/stk6");
        assert_eq!(
            action_ids(stopped),
            ["open", "stack.deploy", "stack.start", "copy-id"]
        );
        // Equal hashes: deployed.
        assert_eq!(by_id("stack/stk3").badges.len(), 1);
        assert_eq!(
            by_id("stack/stk3").subtitle.as_deref(),
            Some("Stack · docker-02 · running(1/2)")
        );
        assert_eq!(
            by_id("stack/stk5").subtitle.as_deref(),
            Some("Stack · tot"),
            "no server"
        );

        let proxy = by_id("deployment/dep1");
        assert_eq!(
            proxy.subtitle.as_deref(),
            Some("Deployment · docker-01 · Up 3 hours")
        );
        assert_eq!(proxy.badges[1].text, "Update");
        assert!(proxy.keywords.contains(&"traefik:v3".to_owned()));
        assert_eq!(
            action_ids(proxy),
            [
                "open",
                "deployment.deploy",
                "deployment.restart",
                "deployment.stop",
                "copy-id"
            ]
        );
        assert_eq!(
            target(proxy, "open"),
            format!("{}/deployments/dep1", server.uri())
        );
        assert_eq!(risk(proxy, "deployment.deploy"), Risk::Dangerous);
        assert_eq!(
            action_ids(by_id("deployment/dep2")),
            ["open", "deployment.deploy", "deployment.start", "copy-id"]
        );
        assert_eq!(
            risk(by_id("deployment/dep2"), "deployment.deploy"),
            Risk::Change
        );
        assert_eq!(
            action_ids(by_id("deployment/dep3")),
            ["open", "deployment.deploy", "copy-id"]
        );

        let nightly = by_id("procedure/proc1");
        assert_eq!(action_ids(nightly), ["open", "procedure.run", "copy-id"]);
        assert_eq!(risk(nightly, "procedure.run"), Risk::Dangerous);
        assert!(
            nightly
                .subtitle
                .as_deref()
                .unwrap()
                .starts_with("Prozedur · zuletzt vor "),
            "{:?}",
            nightly.subtitle
        );
        assert_eq!(
            target(nightly, "open"),
            format!("{}/procedures/proc1", server.uri())
        );
        assert_eq!(
            action_ids(by_id("procedure/proc3")),
            ["open", "copy-id"],
            "a running procedure is not started twice"
        );

        let srv = by_id("server/srv1");
        assert_eq!(srv.subtitle.as_deref(), Some("Server · v2.2.0"));
        assert_eq!(srv.badges[0].text, "ok");
        assert_eq!(action_ids(srv), ["open", "copy-id"]);
        assert_eq!(
            target(srv, "open"),
            format!("{}/servers/srv1", server.uri())
        );
        assert_eq!(by_id("server/srv2").badges[0].tone, Tone::Error);
        assert!(matches!(
            &by_id("server/srv2").preview,
            Some(Preview::Table(rows)) if rows.iter().any(|(k, v)| k == "Fehler" && v == "periphery not reachable")
        ));

        assert_eq!(p.info().keyword.as_deref(), Some("ko"));
        assert_eq!(p.info().id, "komodo.home");
        assert!(p.info().remote);
        // Cached: a second search does not ask again.
        let _ = p.search(&q("photos")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 4);
        // Without keyword and text nothing is asked.
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn links_keep_a_base_path() {
        let server = MockServer::start().await;
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let toml = format!(
            "[[integrations.komodo]]\nname = \"sub\"\nurl = \"{}/komodo/\"\napi_key = \"credman:a\"\napi_secret = \"credman:b\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .komodo
            .remove(0);
        let k = Komodo::new(cfg, ctx).unwrap();
        assert_eq!(
            k.ui_url("stacks", "a b"),
            format!("{}/komodo/stacks/a%20b", server.uri())
        );
    }

    #[tokio::test]
    async fn actions_execute_with_the_id_and_refresh() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        let execute = |request: &str, params: Value| {
            Mock::given(method("POST"))
                .and(path("/execute"))
                .and(header("X-Api-Key", KEY))
                .and(header("X-Api-Secret", SECRET))
                .and(body_json(json!({ "type": request, "params": params })))
                .respond_with(
                    ResponseTemplate::new(200)
                        .set_body_raw(r#"{"id":"upd1","status":"InProgress"}"#, "application/json"),
                )
                .expect(1)
        };
        execute("DeployStack", json!({"stack": "stk1"}))
            .mount(&server)
            .await;
        execute("StopDeployment", json!({"deployment": "dep1"}))
            .mount(&server)
            .await;
        execute("RunProcedure", json!({"procedure": "proc2"}))
            .mount(&server)
            .await;

        let out = p
            .execute("stack/stk1", "stack.deploy", &json!({"id": "stk1"}))
            .await
            .unwrap();
        assert_eq!(out.message.as_deref(), Some("photos: deploy requested"));
        assert!(out.refresh);
        let out = p
            .execute("deployment/dep1", "deployment.stop", &json!({"id": "dep1"}))
            .await
            .unwrap();
        assert_eq!(out.message.as_deref(), Some("proxy: stop requested"));
        let out = p
            .execute("procedure/proc2", "procedure.run", &json!({"id": "proc2"}))
            .await
            .unwrap();
        assert_eq!(out.message.as_deref(), Some("update-all: run requested"));

        // The inventory was fetched again after each action (4 lists each, plus 3 actions).
        let reads =
            |reqs: &[wiremock::Request]| reqs.iter().filter(|r| r.url.path() == "/read").count();
        assert_eq!(reads(&server.received_requests().await.unwrap()), 12);

        // Offered while the stack was stopped (a change), running by now (dangerous): refused,
        // so the question a running stack needs is not skipped. Nothing more is deployed.
        let err = p
            .execute(
                "stack/stk1",
                "stack.deploy",
                &json!({"id": "stk1", "state": "stopped"}),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code.as_deref(), Some("state-changed"));
        assert!(
            err.message.contains("photos is running by now"),
            "{}",
            err.message
        );

        // Refused before anything is sent: another resource's id, a resource that is gone,
        // a command of another kind of resource and unknown commands.
        for (item, command, args) in [
            ("stack/stk1", "stack.deploy", json!({"id": "stk2"})),
            ("stack/stk1", "stack.deploy", json!({})),
            ("stack/gone", "stack.deploy", json!({"id": "gone"})),
            ("deployment/dep1", "stack.deploy", json!({"id": "dep1"})),
            ("stack/stk1", "deployment.deploy", json!({"id": "stk1"})),
            ("server/srv1", "stack.deploy", json!({"id": "srv1"})),
            ("stack/stk1", "stack.destroy", json!({"id": "stk1"})),
            ("stack/", "stack.deploy", json!({"id": ""})),
        ] {
            let e = p.execute(item, command, &args).await.unwrap_err();
            assert_eq!(
                e.kind,
                scry_core::ProviderErrorKind::InvalidRequest,
                "{item} {command}: {e}"
            );
        }
        let executes = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path() == "/execute")
            .count();
        assert_eq!(executes, 3, "no further execution was sent");
    }

    #[tokio::test]
    async fn status_reports_servers_running_and_broken_stacks_and_failed_procedures() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        let checks = p.0.poll().await.unwrap();
        let health = |id: &str| {
            checks
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.health)
                .unwrap_or_else(|| panic!("no check {id}"))
        };
        assert_eq!(health("server/srv1"), Health::Ok);
        assert_eq!(health("server/srv2"), Health::Down);
        assert_eq!(health("stack/stk1"), Health::Ok);
        assert_eq!(health("stack/stk3"), Health::Degraded);
        assert_eq!(health("stack/stk4"), Health::Down);
        assert_eq!(health("stack/stk5"), Health::Down);
        assert_eq!(health("deployment/dep1"), Health::Ok);
        assert_eq!(health("deployment/dep4"), Health::Down);
        assert_eq!(health("procedure/proc2"), Health::Degraded);
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        for absent in [
            "server/srv3",
            "stack/stk2",
            "stack/stk6",
            "deployment/dep2",
            "deployment/dep3",
            "procedure/proc1",
            "procedure/proc3",
        ] {
            assert!(!ids.contains(&absent), "{absent} is no check: {ids:?}");
        }
        assert_eq!(checks.len(), 9);
        let detail = |id: &str| {
            checks
                .iter()
                .find(|c| c.id == id)
                .and_then(|c| c.detail.clone())
        };
        assert_eq!(
            detail("server/srv2").as_deref(),
            Some("periphery not reachable")
        );
        assert_eq!(
            detail("stack/stk1").as_deref(),
            Some("docker-01 · running(3)")
        );
        assert_eq!(
            detail("stack/stk4").as_deref(),
            Some("docker-01 · restarting")
        );
        assert_eq!(detail("procedure/proc2").as_deref(), Some("failed"));
        let stk1 = checks.iter().find(|c| c.id == "stack/stk1").unwrap();
        assert_eq!(stk1.title, "photos");
        assert_eq!(
            stk1.url.as_deref(),
            Some(format!("{}/stacks/stk1", server.uri()).as_str())
        );
        assert_eq!(p.0.id(), "komodo.home");
        assert_eq!(p.0.name(), "Komodo home");
        assert_eq!(p.0.interval(), Duration::from_secs(30));

        // A poll always asks again.
        let _ = p.0.poll().await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 8);
    }

    #[tokio::test]
    async fn a_list_that_fails_is_reported_and_the_others_stay() {
        let (server, p) = setup(false).await;
        mock_read(&server, "ListServers", SERVERS).await;
        mock_read(&server, "ListStacks", STACKS).await;
        mock_read(&server, "ListDeployments", DEPLOYMENTS).await;
        Mock::given(method("POST"))
            .and(path("/read"))
            .and(body_json(json!({ "type": "ListProcedures", "params": {} })))
            .respond_with(ResponseTemplate::new(500).set_body_string("procedures unavailable"))
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        let list = checks.iter().find(|c| c.id == "list/procedures").unwrap();
        assert_eq!(list.health, Health::Unknown);
        assert_eq!(list.title, "Procedures");
        assert!(
            list.detail
                .as_deref()
                .unwrap()
                .starts_with("not readable: "),
            "{:?}",
            list.detail
        );
        assert!(
            checks.iter().any(|c| c.id == "stack/stk3"),
            "the stacks stay"
        );
        let items = p.search(&q("")).await.unwrap();
        assert!(items.iter().any(|i| i.id == "stack/stk1"));
        assert!(items.iter().all(|i| !i.id.starts_with("procedure/")));
    }

    #[tokio::test]
    async fn rejected_keys_are_reported_without_the_secret() {
        let (server, p) = setup(false).await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_string(format!("invalid api key {KEY} / {SECRET}")),
            )
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(!e.message.contains(KEY), "{}", e.message);
        assert!(!e.message.contains(SECRET), "{}", e.message);
        let e = p.0.poll().await.unwrap_err();
        assert!(!format!("{e:?}").contains(SECRET));
    }

    #[tokio::test]
    async fn a_missing_secret_asks_nothing() {
        let server = MockServer::start().await;
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let toml = format!(
            "[[integrations.komodo]]\nname = \"x\"\nurl = \"{}\"\napi_key = \"credman:scry/none\"\napi_secret = \"credman:scry/none2\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .komodo
            .remove(0);
        let p = KomodoProvider(Komodo::new(cfg, ctx).unwrap());
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[test]
    fn lists_are_read_tolerantly() {
        let stacks: Vec<Stack> = serde_json::from_str(
            r#"[{"id":"a","name":"x","new_field":{"deep":true}},
                {"id":"b","name":null,"tags":null,"info":null},
                {"id":"c","info":{"services":[{"service":null,"image":null,"update_available":null}],"state":"RUNNING"}}]"#,
        )
        .unwrap();
        assert_eq!(stacks.len(), 3);
        assert_eq!(state_of(stacks[0].info.state.as_deref()), "unknown");
        assert_eq!(label(&stacks[1].name, &stacks[1].id), "b");
        assert_eq!(state_of(stacks[2].info.state.as_deref()), "running");
        assert!(!stacks[2].update_available());
        let servers: Vec<Server> = serde_json::from_str(
            r#"[{"id":"s","name":"n","info":{"state":"NotOk","err":"timeout"}}]"#,
        )
        .unwrap();
        assert_eq!(state_of(servers[0].info.state.as_deref()), "notok");
        assert_eq!(servers[0].info.error_text().as_deref(), Some("timeout"));
        let long = ServerInfo {
            err: Some(Value::String("x".repeat(500))),
            ..ServerInfo::default()
        };
        assert_eq!(
            long.error_text().unwrap().chars().count(),
            MAX_ERROR_CHARS + 1
        );
        let procs: Vec<Procedure> = serde_json::from_str(r#"[{"id":"p"}]"#).unwrap();
        assert_eq!(procs[0].info.last_run_at, None);
    }

    #[test]
    fn times_ago() {
        let now = 1_000_000_000_000;
        assert_eq!(ago(now - 10_000, now, true), "gerade eben");
        assert_eq!(ago(now - 5 * 60_000, now, false), "5 min ago");
        assert_eq!(ago(now - 3 * 3_600_000, now, true), "vor 3 h");
        assert_eq!(ago(now - 2 * 86_400_000, now, true), "vor 2 T");
        assert_eq!(ago(now - 2 * 86_400_000, now, false), "2 d ago");
        assert_eq!(ago(now + 60_000, now, false), "just now", "clock skew");
    }

    #[test]
    fn every_command_has_a_known_target_and_states() {
        for c in COMMANDS {
            assert!(c.id.starts_with(c.target.key()), "{}", c.id);
            assert!(!c.when.is_empty(), "{}", c.id);
            assert!(
                c.when
                    .iter()
                    .all(|s| s.chars().all(|ch| !ch.is_ascii_uppercase())),
                "states are lower case: {}",
                c.id
            );
            assert!(
                c.risk != Risk::Safe,
                "an execution always changes something: {}",
                c.id
            );
            assert!(
                c.dangerous_in.iter().all(|s| c.when.contains(s)),
                "dangerous only where offered: {}",
                c.id
            );
        }
    }

    #[test]
    fn build_registers_provider_and_status_source() {
        let toml = "[[integrations.komodo]]\nname = \"home\"\nurl = \"https://komodo.example.internal\"\napi_key = \"credman:a\"\napi_secret = \"credman:b\"\n\
                    [[integrations.komodo]]\nname = \"off\"\nenabled = false\nurl = \"https://komodo2.example.internal\"\napi_key = \"credman:a\"\napi_secret = \"credman:b\"\n";
        let cfg = scry_config::load_str(toml).config.integrations;
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let built = crate::build(&cfg, &ctx, None);
        let ids: Vec<_> = built.providers.iter().map(|p| p.info().id).collect();
        assert_eq!(ids, ["komodo.home"]);
        let sources: Vec<_> = built.sources.iter().map(|s| s.id()).collect();
        assert_eq!(sources, ["komodo.home"]);
        assert!(built.failed.is_empty());
    }

    /// A stack list that keeps failing is carried (its stacks stale in the search, the other
    /// lists not) only until ten cache times after its last real answer (150 s), however often
    /// it is carried; the gap stays a check of its own.
    #[tokio::test]
    async fn a_failing_list_is_carried_for_its_time_limit_and_marked_stale() {
        let (server, p) = setup(false).await;
        mock_lists(&server).await;
        p.0.poll().await.unwrap();
        server.reset().await;
        mock_read(&server, "ListServers", SERVERS).await;
        mock_read(&server, "ListDeployments", DEPLOYMENTS).await;
        mock_read(&server, "ListProcedures", PROCEDURES).await;
        Mock::given(method("POST"))
            .and(path("/read"))
            .and(body_json(json!({ "type": "ListStacks", "params": {} })))
            .respond_with(ResponseTemplate::new(500).set_body_string("stacks unavailable"))
            .mount(&server)
            .await;
        let stale = |i: &Item| i.badges.iter().any(|b| b.text == "stale");
        for (step, carried) in [(1, true), (2, true), (3, false)] {
            tokio::time::pause();
            tokio::time::advance(Duration::from_secs(60)).await;
            tokio::time::resume();
            let checks = p.0.poll().await.unwrap();
            assert!(checks.iter().any(|c| c.id == "list/stacks"), "{step}");
            assert_eq!(
                checks.iter().any(|c| c.id == "stack/stk3"),
                carried,
                "{step}: {checks:#?}"
            );
            let items = p.search(&q("")).await.unwrap();
            let stacks: Vec<&Item> = items
                .iter()
                .filter(|i| i.id.starts_with("stack/"))
                .collect();
            assert_eq!(!stacks.is_empty(), carried, "{step}");
            assert!(stacks.iter().all(|i| stale(i)), "{step}");
            assert!(
                items
                    .iter()
                    .filter(|i| !i.id.starts_with("stack/"))
                    .all(|i| !stale(i)),
                "{step}: the other lists are current"
            );
        }
    }
}
