//! Proxmox VE: nodes, VMs, containers and storage of a cluster.
//!
//! One request (`/cluster/resources`) lists everything; it is cached briefly, so typing does not
//! ask the cluster on every key. Actions go to `/nodes/<node>/<qemu|lxc>/<vmid>/status/<cmd>`.
//! Status: nodes (online, CPU and memory load), storage (usage), guests whose high availability
//! failed and guests that high availability should run but that do not run.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use scry_config::integrations::ProxmoxConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, ActionOutcome, Badge, Icon, Item, Preview, Provider, ProviderError,
    ProviderInfo, Query, Risk, Tone,
};
use scry_net::{Http, RequestBuilder};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::common::{self, Cache, Credential, Ctx, Envelope, Kind, SignInGuard};

pub const KIND: Kind = Kind {
    key: "proxmox",
    label: "Proxmox",
    keyword: "px",
    icon: "server",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(30),
    inventory_ttl: Duration::from_secs(15),
    actions: true,
};

/// Storage use from which the storage counts as degraded.
const STORAGE_WARN: f64 = 0.9;
/// CPU and memory load of a node from which it counts as degraded (as Glances does by default).
const NODE_LOAD_WARN: f64 = 0.9;

/// One entry of `/cluster/resources`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Resource {
    /// `qemu/100`, `lxc/101`, `node/pve1`, `storage/pve1/local`.
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default)]
    pub vmid: Option<u32>,
    #[serde(default)]
    pub name: Option<String>,
    /// `running`, `stopped`, `paused`, `online`, `offline`, `available`, …
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub template: Option<u8>,
    #[serde(default)]
    pub storage: Option<String>,
    #[serde(default)]
    pub cpu: Option<f64>,
    #[serde(default)]
    pub maxcpu: Option<f64>,
    #[serde(default)]
    pub mem: Option<u64>,
    #[serde(default)]
    pub maxmem: Option<u64>,
    #[serde(default)]
    pub disk: Option<u64>,
    #[serde(default)]
    pub maxdisk: Option<u64>,
    #[serde(default)]
    pub uptime: Option<u64>,
    /// Semicolon-separated tags.
    #[serde(default)]
    pub tags: Option<String>,
    /// High-availability state (`started`, `error`, `fence`, …).
    #[serde(default)]
    pub hastate: Option<String>,
    #[serde(default)]
    pub lock: Option<String>,
}

impl Resource {
    fn is_guest(&self) -> bool {
        matches!(self.kind.as_str(), "qemu" | "lxc")
    }

    fn label(&self, ctx: &Ctx) -> String {
        match (self.kind.as_str(), &self.name, self.vmid) {
            ("qemu" | "lxc", Some(n), _) => n.clone(),
            ("qemu", None, Some(id)) => format!("VM {id}"),
            ("lxc", None, Some(id)) => format!("{} {id}", ctx.tr("Container", "Container")),
            ("node", _, _) => self.node.clone().unwrap_or_else(|| self.id.clone()),
            ("storage", _, _) => self.storage.clone().unwrap_or_else(|| self.id.clone()),
            _ => self.name.clone().unwrap_or_else(|| self.id.clone()),
        }
    }

    fn tags(&self) -> Vec<String> {
        self.tags
            .as_deref()
            .unwrap_or("")
            .split([';', ',', ' '])
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

/// A command of a guest: the API path segment, the action id, labels and risk.
struct GuestCommand {
    cmd: &'static str,
    id: &'static str,
    de: &'static str,
    en: &'static str,
    risk: Risk,
    /// The guest states it applies to.
    when: &'static [&'static str],
}

const GUEST_COMMANDS: &[GuestCommand] = &[
    GuestCommand {
        cmd: "start",
        id: "vm.start",
        de: "Starten",
        en: "Start",
        risk: Risk::Change,
        when: &["stopped"],
    },
    GuestCommand {
        cmd: "resume",
        id: "vm.resume",
        de: "Fortsetzen",
        en: "Resume",
        risk: Risk::Change,
        when: &["paused"],
    },
    GuestCommand {
        cmd: "shutdown",
        id: "vm.shutdown",
        de: "Herunterfahren",
        en: "Shut down",
        risk: Risk::Dangerous,
        when: &["running", "paused"],
    },
    GuestCommand {
        cmd: "reboot",
        id: "vm.reboot",
        de: "Neu starten",
        en: "Reboot",
        risk: Risk::Dangerous,
        when: &["running"],
    },
    GuestCommand {
        cmd: "stop",
        id: "vm.stop",
        de: "Hart stoppen",
        en: "Stop (hard)",
        risk: Risk::Dangerous,
        when: &["running", "paused"],
    },
];

/// A Proxmox VE cluster: search provider and status source.
pub struct Proxmox {
    cfg: ProxmoxConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Vec<Resource>>,
    /// A token Proxmox rejected is not sent on every search and poll.
    guard: SignInGuard,
}

impl std::fmt::Debug for Proxmox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Proxmox")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Proxmox {
    pub fn new(cfg: ProxmoxConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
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

    /// Adds the API token (`PVEAPIToken=<id>=<secret>`); returns the secret for
    /// [`SignInGuard::note`]. `Err` with the remembered rejection while Proxmox's last refusal of
    /// the token is recent.
    async fn auth(
        &self,
        builder: RequestBuilder,
    ) -> Result<(RequestBuilder, SecretString), ProviderError> {
        let secret = self
            .ctx
            .credential(&self.cfg, "token_secret", self.cfg.token_secret.as_ref())
            .await?;
        // The bare secret is removed from errors too, not only the whole header.
        self.http
            .set_secret("proxmox-token-secret", secret.expose());
        self.guard.check(&secret, &self.ctx)?;
        let token_id = self
            .ctx
            .credential_text(&self.cfg, "token_id", self.cfg.token_id.as_deref())
            .await?;
        let value = format!("PVEAPIToken={token_id}={}", secret.expose());
        Ok((
            self.http.secret_header(builder, "Authorization", &value)?,
            secret,
        ))
    }

    /// Everything in the cluster (cached).
    pub async fn resources(&self) -> Result<Arc<Vec<Resource>>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    async fn fetch(&self, http: &Http) -> Result<Vec<Resource>, ProviderError> {
        let (req, secret) = self.auth(http.get("api2/json/cluster/resources")?).await?;
        let env: Envelope<Vec<Resource>> = self.guard.note(&secret, http.json(req).await)?;
        Ok(env.data)
    }

    /// The web interface, at a resource if given.
    fn ui_url(&self, r: Option<&Resource>) -> String {
        let base = self.cfg.url.to_string();
        let base = base.trim_end_matches('/');
        match r {
            // Deep link of the Proxmox UI: `#v1:0:=<id>`.
            Some(r) => format!("{base}/#v1:0:={}", r.id.replace('/', "%2F")),
            None => format!("{base}/"),
        }
    }

    /// The noVNC / xterm.js console of a guest or the shell of a node.
    fn console_url(&self, r: &Resource) -> Option<String> {
        let base = self.cfg.url.to_string();
        let base = base.trim_end_matches('/');
        let node = r.node.as_deref()?;
        let mut u = url::Url::parse(&format!("{base}/")).ok()?;
        {
            let mut q = u.query_pairs_mut();
            match r.kind.as_str() {
                "qemu" => {
                    q.append_pair("console", "kvm").append_pair("novnc", "1");
                }
                "lxc" => {
                    q.append_pair("console", "lxc").append_pair("xtermjs", "1");
                }
                "node" => {
                    q.append_pair("console", "shell")
                        .append_pair("xtermjs", "1");
                }
                _ => return None,
            }
            if let Some(id) = r.vmid {
                q.append_pair("vmid", &id.to_string());
            }
            if let Some(name) = &r.name {
                q.append_pair("vmname", name);
            }
            q.append_pair("node", node).append_pair("resize", "off");
        }
        Some(u.to_string())
    }

    fn status_badge(&self, r: &Resource) -> Option<Badge> {
        let s = r.status.as_deref()?;
        let tone = match s {
            "running" | "online" | "available" => Tone::Ok,
            "paused" | "suspended" => Tone::Warning,
            "offline" | "unknown" => Tone::Error,
            _ => Tone::Neutral,
        };
        let text = match (s, self.ctx.german) {
            ("running", true) => "läuft",
            ("stopped", true) => "gestoppt",
            ("paused", true) => "pausiert",
            ("online", true) => "online",
            ("offline", true) => "offline",
            ("available", true) => "verfügbar",
            (other, _) => other,
        };
        Some(Badge::new(text, tone))
    }

    fn item(&self, r: &Resource) -> Item {
        let ctx = &self.ctx;
        let de = ctx.german;
        let label = r.label(ctx);
        let what = match r.kind.as_str() {
            "qemu" => format!("VM {}", r.vmid.unwrap_or(0)),
            "lxc" => format!("CT {}", r.vmid.unwrap_or(0)),
            "node" => ctx.tr("Knoten", "Node").to_owned(),
            "storage" => ctx.tr("Speicher", "Storage").to_owned(),
            other => other.to_owned(),
        };
        let mut parts = vec![what];
        if r.kind != "node"
            && let Some(n) = &r.node
        {
            parts.push(n.clone());
        }
        if let (Some(used), Some(max)) = (r.mem.or(r.disk), r.maxmem.or(r.maxdisk))
            && max > 0
        {
            parts.push(format!(
                "{} / {}",
                common::bytes(used, de),
                common::bytes(max, de)
            ));
        }
        let icon = match r.kind.as_str() {
            "qemu" => "vm",
            "lxc" => "container",
            "storage" => "database",
            _ => "server",
        };
        let mut item = Item::new(r.id.clone(), label.clone())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin(icon.to_owned()))
            .action(Action::new(
                "open",
                ctx.tr("In Proxmox öffnen", "Open in Proxmox"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.ui_url(Some(r)),
                },
            ));
        if let Some(b) = self.status_badge(r) {
            item = item.badge(b);
        }
        if r.template == Some(1) {
            item = item.badge(Badge::new(ctx.tr("Vorlage", "template"), Tone::Neutral));
        }
        if let Some(id) = r.vmid {
            item = item.keyword(id.to_string());
        }
        if let Some(n) = &r.node {
            item = item.keyword(n.clone());
        }
        for t in r.tags() {
            item = item.keyword(t);
        }
        if let Some(url) = self.console_url(r)
            && (r.kind == "node" || r.status.as_deref() == Some("running"))
        {
            item = item.action(Action::new(
                "console",
                ctx.tr("Konsole", "Console"),
                Risk::Safe,
                ActionKind::Open { target: url },
            ));
        }
        if r.is_guest() && r.template != Some(1) && r.lock.is_none() {
            let status = r.status.as_deref().unwrap_or("");
            for c in GUEST_COMMANDS.iter().filter(|c| c.when.contains(&status)) {
                item = item.action(Action::invoke(
                    c.id,
                    if de { c.de } else { c.en },
                    c.risk,
                    json!({ "node": r.node, "kind": r.kind, "vmid": r.vmid }),
                ));
            }
        }
        if let Some(id) = r.vmid {
            item = item.action(Action::copy(
                "copy-id",
                ctx.tr("ID kopieren", "Copy ID"),
                id.to_string(),
            ));
        }
        let mut rows = vec![(ctx.tr("Typ", "Type").to_owned(), r.kind.clone())];
        if let Some(n) = &r.node {
            rows.push((ctx.tr("Knoten", "Node").to_owned(), n.clone()));
        }
        if let Some(s) = &r.status {
            rows.push(("Status".to_owned(), s.clone()));
        }
        if let (Some(cpu), Some(max)) = (r.cpu, r.maxcpu) {
            rows.push((
                "CPU".to_owned(),
                format!("{} ({max} vCPU)", common::percent(cpu, de)),
            ));
        }
        if let (Some(m), Some(max)) = (r.mem, r.maxmem) {
            rows.push((
                ctx.tr("Arbeitsspeicher", "Memory").to_owned(),
                format!("{} / {}", common::bytes(m, de), common::bytes(max, de)),
            ));
        }
        if let Some(u) = r.uptime.filter(|u| *u > 0) {
            rows.push((ctx.tr("Laufzeit", "Uptime").to_owned(), uptime(u, de)));
        }
        if let Some(h) = &r.hastate {
            rows.push(("HA".to_owned(), h.clone()));
        }
        item.preview(Preview::Table(rows))
    }

    /// The guest an action is for, checked against the inventory.
    async fn guest(&self, item_id: &str, args: &Value) -> Result<Resource, ProviderError> {
        let resources = self.resources().await?;
        let r = resources
            .iter()
            .find(|r| r.id == item_id && r.is_guest())
            .cloned()
            .ok_or_else(|| {
                ProviderError::invalid(format!("{item_id} is no longer in the cluster"))
            })?;
        let matches = args.get("vmid").and_then(Value::as_u64) == r.vmid.map(u64::from)
            && args.get("kind").and_then(Value::as_str) == Some(r.kind.as_str());
        if !matches {
            return Err(ProviderError::invalid(
                "the action does not belong to this guest",
            ));
        }
        Ok(r)
    }
}

impl Proxmox {
    /// A node: down when offline, degraded when its CPU or memory load reaches
    /// [`NODE_LOAD_WARN`]; the detail names both loads.
    fn node_check(&self, r: &Resource) -> Check {
        let ctx = &self.ctx;
        let check = |h: Health| Check::new(r.id.clone(), r.label(ctx), h);
        if r.status.as_deref() != Some("online") {
            return check(Health::Down).detail(ctx.tr("Knoten offline", "node offline"));
        }
        let cpu = r.cpu.filter(|c| c.is_finite() && *c >= 0.0);
        #[allow(clippy::cast_precision_loss)]
        let mem = match (r.mem, r.maxmem) {
            (Some(used), Some(max)) if max > 0 => Some(used as f64 / max as f64),
            _ => None,
        };
        let mut parts = Vec::new();
        if let Some(c) = cpu {
            parts.push(format!("CPU {}", common::percent(c, ctx.german)));
        }
        if let Some(m) = mem {
            parts.push(format!("RAM {}", common::percent(m, ctx.german)));
        }
        let busy =
            cpu.is_some_and(|c| c >= NODE_LOAD_WARN) || mem.is_some_and(|m| m >= NODE_LOAD_WARN);
        let c = check(if busy { Health::Degraded } else { Health::Ok });
        if parts.is_empty() {
            c
        } else {
            c.detail(parts.join(" · "))
        }
    }
}

fn uptime(secs: u64, german: bool) -> String {
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    match (d, german) {
        (0, _) => format!("{h} h {m} min"),
        (_, true) => format!("{d} T {h} h"),
        (_, false) => format!("{d} d {h} h"),
    }
}

/// The search provider of a cluster.
#[derive(Debug, Clone)]
pub struct ProxmoxProvider(pub Arc<Proxmox>);

#[async_trait]
impl Provider for ProxmoxProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let p = &self.0;
        let resources = p.resources().await?;
        let items = resources
            .iter()
            .filter(|r| matches!(r.kind.as_str(), "qemu" | "lxc" | "node" | "storage"))
            .filter(|r| p.cfg.include_templates || r.template != Some(1))
            .map(|r| p.item(r))
            .collect();
        Ok(common::mark_stale(items, p.cache.stale(), &p.ctx))
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let p = &self.0;
        let c = GUEST_COMMANDS
            .iter()
            .find(|c| c.id == command)
            .ok_or_else(|| ProviderError::invalid(format!("unknown action {command:?}")))?;
        let r = p.guest(item_id, args).await?;
        let (Some(node), Some(vmid)) = (r.node.as_deref(), r.vmid) else {
            return Err(ProviderError::invalid("the guest has no node"));
        };
        let mut url = p.http.url("api2/json/nodes")?;
        url.path_segments_mut()
            .map_err(|()| ProviderError::config("the Proxmox address cannot take a path"))?
            .extend([node, r.kind.as_str(), &vmid.to_string(), "status", c.cmd]);
        let (req, secret) = p
            .auth(p.http.request_url(scry_net::Method::POST, url))
            .await?;
        p.guard.note(&secret, p.http.send(req).await)?;
        p.cache.invalidate();
        let label = r.label(&p.ctx);
        let msg = if p.ctx.german {
            format!("{label}: {} angefordert", c.de)
        } else {
            format!("{label}: {} requested", c.en.to_lowercase())
        };
        Ok(ActionOutcome::message(msg).refreshed())
    }
}

#[async_trait]
impl StatusSource for Proxmox {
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
        let resources = self.cache.get_fresh(|| self.fetch(&self.check)).await?;
        let ctx = &self.ctx;
        let mut out = Vec::new();
        for r in resources.iter() {
            let url = self.ui_url(Some(r));
            match r.kind.as_str() {
                "node" => out.push(self.node_check(r).url(url)),
                "storage" => {
                    let (Some(used), Some(max)) = (r.disk, r.maxdisk) else {
                        continue;
                    };
                    if max == 0 || r.status.as_deref() != Some("available") {
                        continue;
                    }
                    #[allow(clippy::cast_precision_loss)]
                    let share = used as f64 / max as f64;
                    let h = if share >= STORAGE_WARN {
                        Health::Degraded
                    } else {
                        Health::Ok
                    };
                    let title = format!("{} ({})", r.label(ctx), r.node.as_deref().unwrap_or(""));
                    out.push(
                        Check::new(r.id.clone(), title, h)
                            .detail(format!(
                                "{} {}",
                                common::percent(share, ctx.german),
                                ctx.tr("belegt", "used")
                            ))
                            .url(url),
                    );
                }
                "qemu" | "lxc" if matches!(r.hastate.as_deref(), Some("error" | "fence")) => {
                    out.push(
                        Check::new(r.id.clone(), r.label(ctx), Health::Down)
                            .detail(format!("HA: {}", r.hastate.as_deref().unwrap_or("")))
                            .url(url),
                    );
                }
                // High availability should run the guest, but it does not (yet): a failed start
                // or a node that is gone. The hub confirms it over two polls.
                "qemu" | "lxc"
                    if r.hastate.as_deref() == Some("started")
                        && r.status.as_deref() != Some("running") =>
                {
                    let status = r.status.as_deref().unwrap_or("unknown");
                    out.push(
                        Check::new(r.id.clone(), r.label(ctx), Health::Degraded)
                            .detail(if ctx.german {
                                format!("HA soll ihn starten, Zustand: {status}")
                            } else {
                                format!("HA wants it started, state: {status}")
                            })
                            .url(url),
                    );
                }
                _ => {}
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const RESOURCES: &str = r#"{"data":[
        {"id":"node/pve1","type":"node","node":"pve1","status":"online","cpu":0.12,"maxcpu":8,"mem":4294967296,"maxmem":17179869184,"uptime":90061},
        {"id":"node/pve2","type":"node","node":"pve2","status":"offline"},
        {"id":"node/pve3","type":"node","node":"pve3","status":"online","cpu":0.97,"maxcpu":4,"mem":1073741824,"maxmem":17179869184},
        {"id":"node/pve4","type":"node","node":"pve4","status":"online","cpu":0.10,"maxcpu":4,"mem":16000000000,"maxmem":17179869184},
        {"id":"qemu/100","type":"qemu","node":"pve1","vmid":100,"name":"web","status":"running","cpu":0.03,"maxcpu":2,"mem":1073741824,"maxmem":2147483648,"uptime":3600,"tags":"prod;docker"},
        {"id":"qemu/101","type":"qemu","node":"pve1","vmid":101,"name":"db","status":"stopped","maxmem":4294967296},
        {"id":"lxc/200","type":"lxc","node":"pve1","vmid":200,"name":"dns","status":"running","hastate":"error"},
        {"id":"qemu/102","type":"qemu","node":"pve1","vmid":102,"name":"mail","status":"stopped","hastate":"started"},
        {"id":"qemu/103","type":"qemu","node":"pve1","vmid":103,"name":"spare","status":"stopped","hastate":"stopped"},
        {"id":"qemu/9000","type":"qemu","node":"pve1","vmid":9000,"name":"tpl","status":"stopped","template":1},
        {"id":"storage/pve1/local-zfs","type":"storage","node":"pve1","storage":"local-zfs","status":"available","disk":950,"maxdisk":1000},
        {"id":"sdn/pve1/localnetwork","type":"sdn","node":"pve1","status":"ok"}
    ]}"#;

    async fn setup(german: bool) -> (MockServer, ProxmoxProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/px", &SecretString::new("abc-123"), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let toml = format!(
            "[[integrations.proxmox]]\nname = \"lab\"\nurl = \"{}\"\ntoken_id = \"scry@pve!launcher\"\ntoken_secret = \"credman:scry/px\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .proxmox
            .remove(0);
        (server, ProxmoxProvider(Proxmox::new(cfg, ctx).unwrap()))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("px {text}"),
            text: text.into(),
            keyword: Some("px".into()),
            generation: 1,
        }
    }

    async fn mock_resources(server: &MockServer) {
        Mock::given(method("GET"))
            .and(path("/api2/json/cluster/resources"))
            .and(header(
                "Authorization",
                "PVEAPIToken=scry@pve!launcher=abc-123",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_raw(RESOURCES, "application/json"))
            .mount(server)
            .await;
    }

    /// Without token id and secret in the configuration both come from the standard entries of
    /// the Credential Manager; a missing entry is named with its Vault source.
    #[tokio::test]
    async fn empty_credentials_come_from_the_standard_entries() {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        let toml = format!(
            "[[integrations.proxmox]]\nname = \"cluster\"\nurl = \"{}\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .proxmox
            .remove(0);
        let ctx = Ctx {
            secrets: Secrets::new(store.clone(), None),
            german: true,
        };
        let p = ProxmoxProvider(Proxmox::new(cfg, ctx).unwrap());
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.code.as_deref(), Some("missing"));
        assert_eq!(
            e.message,
            "Eintrag „apps/server/proxmox/api-scry/TOKEN_SECRET“ fehlt im Windows-Tresor. Castellan \
             legt ihn aus Vault an (apps/server/proxmox/api-scry#TOKEN_SECRET); ohne Castellan \
             unter Einstellungen › Zugangsdaten von Hand speichern."
        );
        store
            .write_as(
                "apps/server/proxmox/api-scry/TOKEN_SECRET",
                &SecretString::new("abc-123"),
                None,
                "latinum",
            )
            .unwrap();
        store
            .write_as(
                "apps/server/proxmox/api-scry/TOKEN_ID",
                &SecretString::new("scry@pve!launcher\n"),
                None,
                "latinum",
            )
            .unwrap();
        mock_resources(&server).await;
        let items = p.search(&q("")).await.unwrap();
        assert!(!items.is_empty());
    }

    #[tokio::test]
    async fn lists_guests_nodes_and_storage_with_fitting_actions() {
        let (server, p) = setup(true).await;
        mock_resources(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "node/pve1",
                "node/pve2",
                "node/pve3",
                "node/pve4",
                "qemu/100",
                "qemu/101",
                "lxc/200",
                "qemu/102",
                "qemu/103",
                "storage/pve1/local-zfs"
            ],
            "no template, no sdn"
        );

        let web = items.iter().find(|i| i.id == "qemu/100").unwrap();
        assert_eq!(web.title, "web");
        assert_eq!(web.badges[0].text, "läuft");
        assert!(
            web.keywords.contains(&"100".to_owned()) && web.keywords.contains(&"docker".to_owned())
        );
        let actions: Vec<_> = web.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            actions,
            [
                "open",
                "console",
                "vm.shutdown",
                "vm.reboot",
                "vm.stop",
                "copy-id"
            ]
        );
        assert!(
            matches!(&web.actions[0].kind, ActionKind::Open { target } if target.ends_with("/#v1:0:=qemu%2F100"))
        );
        assert!(
            matches!(&web.actions[1].kind, ActionKind::Open { target } if target.contains("console=kvm") && target.contains("vmid=100") && target.contains("node=pve1"))
        );
        assert_eq!(web.actions[4].risk, Risk::Dangerous);

        let db = items.iter().find(|i| i.id == "qemu/101").unwrap();
        let actions: Vec<_> = db.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            actions,
            ["open", "vm.start", "copy-id"],
            "no console for a stopped VM"
        );
        assert_eq!(p.info().keyword.as_deref(), Some("px"));
        assert!(p.info().remote);
        // Cached: a second search does not ask again.
        let _ = p.search(&q("web")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn actions_post_to_the_guest_and_refresh() {
        let (server, p) = setup(false).await;
        mock_resources(&server).await;
        Mock::given(method("POST"))
            .and(path("/api2/json/nodes/pve1/qemu/101/status/start"))
            .and(header(
                "Authorization",
                "PVEAPIToken=scry@pve!launcher=abc-123",
            ))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(r#"{"data":"UPID:pve1:x"}"#, "application/json"),
            )
            .expect(1)
            .mount(&server)
            .await;
        let out = p
            .execute(
                "qemu/101",
                "vm.start",
                &json!({"node": "pve1", "kind": "qemu", "vmid": 101}),
            )
            .await
            .unwrap();
        assert_eq!(out.message.as_deref(), Some("db: start requested"));
        assert!(out.refresh);
        // Arguments of another guest are refused, and so are unknown actions.
        assert!(
            p.execute(
                "qemu/101",
                "vm.start",
                &json!({"node": "pve1", "kind": "qemu", "vmid": 100})
            )
            .await
            .is_err()
        );
        assert!(
            p.execute("qemu/101", "vm.destroy", &json!({}))
                .await
                .is_err()
        );
        assert!(
            p.execute(
                "qemu/999",
                "vm.start",
                &json!({"kind": "qemu", "vmid": 999})
            )
            .await
            .is_err()
        );
    }

    #[tokio::test]
    async fn status_checks_nodes_storage_and_ha() {
        let (server, p) = setup(false).await;
        mock_resources(&server).await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        assert_eq!(by_id("node/pve1").health, Health::Ok);
        assert_eq!(by_id("node/pve2").health, Health::Down);
        assert_eq!(by_id("storage/pve1/local-zfs").health, Health::Degraded);
        assert_eq!(
            by_id("storage/pve1/local-zfs").detail.as_deref(),
            Some("95% used")
        );
        assert_eq!(by_id("lxc/200").health, Health::Down);
        assert_eq!(
            checks.len(),
            7,
            "running guests without HA problems are no checks"
        );
    }

    #[tokio::test]
    async fn status_reports_node_load_and_guests_ha_should_run() {
        let (server, p) = setup(true).await;
        mock_resources(&server).await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        let pve1 = by_id("node/pve1");
        assert_eq!(pve1.health, Health::Ok);
        assert_eq!(pve1.detail.as_deref(), Some("CPU 12 % · RAM 25 %"));
        let cpu = by_id("node/pve3");
        assert_eq!(cpu.health, Health::Degraded, "CPU at 97 %");
        assert_eq!(cpu.detail.as_deref(), Some("CPU 97 % · RAM 6 %"));
        assert_eq!(
            by_id("node/pve4").health,
            Health::Degraded,
            "memory at 93 %"
        );
        assert_eq!(by_id("node/pve2").detail.as_deref(), Some("Knoten offline"));
        let mail = by_id("qemu/102");
        assert_eq!(mail.health, Health::Degraded);
        assert_eq!(
            mail.detail.as_deref(),
            Some("HA soll ihn starten, Zustand: stopped")
        );
        assert!(
            checks
                .iter()
                .all(|c| c.id != "qemu/103" && c.id != "qemu/101"),
            "stopped on purpose (HA too) is no problem"
        );
    }

    #[tokio::test]
    async fn an_echoed_bare_token_secret_is_removed() {
        let (server, p) = setup(false).await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403).set_body_raw(
                r#"{"data":null,"message":"token abc-123 lacks Sys.Audit"}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert!(!e.message.contains("abc-123"), "{}", e.message);
        let e = p.0.poll().await.unwrap_err();
        assert!(!e.message.contains("abc-123"), "{}", e.message);
    }

    #[tokio::test]
    async fn the_status_asks_once_and_the_search_keeps_the_last_list() {
        let (server, p) = setup(true).await;
        mock_resources(&server).await;
        let before = p.search(&q("")).await.unwrap();
        assert!(
            before
                .iter()
                .all(|i| i.badges.iter().all(|b| b.text != "veraltet"))
        );
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        assert!(p.0.poll().await.is_err(), "the status sees the outage");
        assert_eq!(
            server.received_requests().await.unwrap().len(),
            1,
            "a status poll is not retried"
        );
        let after = p.search(&q("")).await.unwrap();
        assert_eq!(after.len(), before.len(), "the last list");
        assert!(
            after
                .iter()
                .all(|i| i.badges.iter().any(|b| b.text == "veraltet")),
            "marked as stale"
        );
    }

    #[tokio::test]
    async fn rejected_tokens_are_reported_without_the_secret() {
        let (server, p) = setup(false).await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401).set_body_string("invalid token abc-123"))
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(!e.message.contains("abc-123"), "{}", e.message);
    }

    #[test]
    fn uptimes() {
        assert_eq!(uptime(3_700, false), "1 h 1 min");
        assert_eq!(uptime(90_061, true), "1 T 1 h");
    }
}
