//! Glances: CPU, memory, file systems, load and uptime of a host (REST API v4).
//!
//! The six endpoints are asked in parallel and the answers cached briefly, so typing does not ask
//! the host on every key. An endpoint an older version lacks (404) is simply missing. Status:
//! CPU, memory and each real file system against the thresholds of the configuration.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use scry_config::integrations::GlancesConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query,
    Risk, Tone,
};
use scry_net::Http;
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::common::{self, Cache, Ctx, Kind};

pub const KIND: Kind = Kind {
    key: "glances",
    label: "Glances",
    keyword: "gl",
    icon: "activity",
    timeout: Duration::from_secs(8),
    poll: Duration::from_secs(30),
    inventory_ttl: Duration::from_secs(10),
};

/// File systems without a disk of their own: always full (squashfs) or memory-backed.
const PSEUDO_FS: &[&str] = &["squashfs", "overlay", "tmpfs", "devtmpfs"];

/// `/system`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct System {
    #[serde(default)]
    pub hostname: Option<String>,
    /// `Linux`, `Windows`, …
    #[serde(default)]
    pub os_name: Option<String>,
    /// Human-readable name of the system ("Debian 12").
    #[serde(default)]
    pub hr_name: Option<String>,
}

/// `/cpu`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Cpu {
    /// Load of all cores in percent.
    #[serde(default)]
    pub total: Option<f64>,
}

/// `/mem`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Memory {
    #[serde(default)]
    pub percent: Option<f64>,
    /// Bytes.
    #[serde(default)]
    pub total: Option<u64>,
    #[serde(default)]
    pub used: Option<u64>,
}

/// One entry of `/fs`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FileSystem {
    #[serde(default)]
    pub device_name: Option<String>,
    pub mnt_point: String,
    #[serde(default)]
    pub percent: Option<f64>,
    /// Bytes.
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub used: Option<u64>,
    #[serde(default)]
    pub fs_type: Option<String>,
}

impl FileSystem {
    fn is_pseudo(&self) -> bool {
        self.fs_type
            .as_deref()
            .is_some_and(|t| PSEUDO_FS.contains(&t))
    }

    fn free(&self) -> Option<u64> {
        Some(self.size?.saturating_sub(self.used?))
    }
}

/// `/load`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Load {
    #[serde(default)]
    pub min1: Option<f64>,
    #[serde(default)]
    pub min5: Option<f64>,
    #[serde(default)]
    pub min15: Option<f64>,
    #[serde(default)]
    pub cpucore: Option<u32>,
}

/// What a host reported; a field is `None` when its endpoint is missing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub system: Option<System>,
    pub cpu: Option<Cpu>,
    pub memory: Option<Memory>,
    /// Real file systems, one per device, by mount point.
    pub file_systems: Vec<FileSystem>,
    pub load: Option<Load>,
    /// As Glances writes it ("3 days, 4:05:06").
    pub uptime: Option<String>,
}

impl Snapshot {
    pub fn hostname(&self) -> Option<&str> {
        self.system
            .as_ref()?
            .hostname
            .as_deref()
            .map(str::trim)
            .filter(|h| !h.is_empty())
    }

    fn os(&self) -> Option<&str> {
        let s = self.system.as_ref()?;
        s.hr_name
            .as_deref()
            .or(s.os_name.as_deref())
            .filter(|o| !o.trim().is_empty())
    }

    pub fn cpu_percent(&self) -> Option<f64> {
        self.cpu.as_ref()?.total
    }

    pub fn memory_percent(&self) -> Option<f64> {
        self.memory.as_ref()?.percent
    }

    /// Use of the fullest file system.
    pub fn disk_percent(&self) -> Option<f64> {
        self.file_systems
            .iter()
            .filter_map(|f| f.percent)
            .max_by(f64::total_cmp)
    }
}

/// Leaves out pseudo file systems and further mounts of a device already listed (bind mounts
/// show the same usage again), then sorts by mount point.
fn real_file_systems(all: Vec<FileSystem>) -> Vec<FileSystem> {
    let mut candidates: Vec<FileSystem> = all
        .into_iter()
        .filter(|f| !f.is_pseudo() && !f.mnt_point.is_empty())
        .collect();
    // The shortest mount point of a device is the one to keep ("/" rather than "/etc/hosts").
    candidates.sort_by(|a, b| {
        a.mnt_point
            .len()
            .cmp(&b.mnt_point.len())
            .then_with(|| a.mnt_point.cmp(&b.mnt_point))
    });
    let mut out: Vec<FileSystem> = Vec::new();
    for f in candidates {
        let device = f.device_name.as_deref().filter(|d| !d.is_empty());
        let seen = device.is_some_and(|d| out.iter().any(|o| o.device_name.as_deref() == Some(d)));
        if !seen {
            out.push(f);
        }
    }
    out.sort_by(|a, b| a.mnt_point.cmp(&b.mnt_point));
    out
}

/// A Glances value in percent (0–100) as text: "12 %" / "12%".
fn pct(value: f64, german: bool) -> String {
    common::percent(value / 100.0, german)
}

/// A load average with two decimals.
fn load_text(v: f64, german: bool) -> String {
    let t = format!("{v:.2}");
    if german { t.replace('.', ",") } else { t }
}

/// Health of a value against a threshold in percent: at or above it is degraded.
fn level(value: f64, warn: u8) -> Health {
    if value >= f64::from(warn) {
        Health::Degraded
    } else {
        Health::Ok
    }
}

/// A host running Glances: search provider and status source.
pub struct Glances {
    cfg: GlancesConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Snapshot>,
}

impl std::fmt::Debug for Glances {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Glances")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Glances {
    pub fn new(cfg: GlancesConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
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

    /// The `Authorization` value for HTTP Basic, when user name and password are configured.
    async fn authorization(&self) -> Result<Option<SecretString>, ProviderError> {
        let (Some(user), Some(password)) = (&self.cfg.username, &self.cfg.password) else {
            return Ok(None);
        };
        let password = self.ctx.secret(password).await?;
        // The bare password is removed from errors too, not only the encoded header.
        self.http.set_secret("glances-password", password.expose());
        let pair = SecretString::new(format!("{user}:{}", password.expose()));
        // Encoded straight into the header value, which is zeroed when dropped.
        let mut value = String::with_capacity(6 + pair.expose().len().div_ceil(3) * 4);
        value.push_str("Basic ");
        STANDARD.encode_string(pair.expose(), &mut value);
        Ok(Some(SecretString::new(value)))
    }

    /// One endpoint of the API; `None` when this version of Glances lacks it.
    async fn endpoint<T: DeserializeOwned>(
        &self,
        http: &Http,
        name: &str,
        auth: Option<&SecretString>,
    ) -> Result<Option<T>, ProviderError> {
        let mut req = http.get(&format!("api/4/{name}"))?;
        if let Some(a) = auth {
            req = http.secret_header(req, "Authorization", a.expose())?;
        }
        match http.json::<T>(req).await {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.http_status() == Some(404) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// What the host reports (cached).
    pub async fn snapshot(&self) -> Result<Arc<Snapshot>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    async fn fetch(&self, http: &Http) -> Result<Snapshot, ProviderError> {
        let auth = self.authorization().await?;
        let auth = auth.as_ref();
        let (system, cpu, memory, fs, load, uptime) = tokio::join!(
            self.endpoint::<System>(http, "system", auth),
            self.endpoint::<Cpu>(http, "cpu", auth),
            self.endpoint::<Memory>(http, "mem", auth),
            self.endpoint::<Vec<FileSystem>>(http, "fs", auth),
            self.endpoint::<Load>(http, "load", auth),
            self.endpoint::<Value>(http, "uptime", auth),
        );
        let (system, cpu, memory, fs, load, uptime) = (system?, cpu?, memory?, fs?, load?, uptime?);
        if system.is_none()
            && cpu.is_none()
            && memory.is_none()
            && fs.is_none()
            && load.is_none()
            && uptime.is_none()
        {
            // Not one endpoint: an older Glances (API v3) or no Glances at this address.
            return Err(ProviderError::failed(format!(
                "{}: {}",
                self.http.service(),
                self.ctx.tr(
                    "keine Antwort der API v4; Scry braucht Glances 4 oder neuer",
                    "no answer from API v4; Scry needs Glances 4 or newer",
                )
            ))
            .with_code("not-found"));
        }
        Ok(Snapshot {
            system,
            cpu,
            memory,
            file_systems: real_file_systems(fs.unwrap_or_default()),
            load,
            uptime: match uptime {
                Some(Value::String(s)) if !s.trim().is_empty() => Some(s),
                _ => None,
            },
        })
    }

    /// The host name of the configured address.
    fn host(&self) -> String {
        self.cfg
            .url
            .as_url()
            .host_str()
            .map_or_else(|| self.cfg.name.clone(), str::to_owned)
    }

    fn item(&self, s: &Snapshot) -> Item {
        let ctx = &self.ctx;
        let de = ctx.german;
        let cfg = &self.cfg;
        let url = cfg.url.to_string();
        let title = s.hostname().unwrap_or(&cfg.name).to_owned();
        let (cpu, memory, disk) = (s.cpu_percent(), s.memory_percent(), s.disk_percent());
        let mut parts = Vec::new();
        if let Some(c) = cpu {
            parts.push(format!("CPU {}", pct(c, de)));
        }
        if let Some(m) = memory {
            parts.push(format!("RAM {}", pct(m, de)));
        }
        if let Some(d) = disk {
            parts.push(format!("{} {}", ctx.tr("Platte", "Disk"), pct(d, de)));
        }
        let subtitle = if parts.is_empty() {
            s.os().map_or_else(|| url.clone(), str::to_owned)
        } else {
            parts.join(" · ")
        };
        let host = self.host();
        let mut item = Item::new(cfg.name.clone(), title)
            .subtitle(subtitle)
            .icon(Icon::Builtin("server".to_owned()))
            .keyword(cfg.name.clone())
            .keyword(host.clone())
            .action(Action::new(
                "open",
                ctx.tr("In Glances öffnen", "Open in Glances"),
                Risk::Safe,
                ActionKind::Open {
                    target: url.clone(),
                },
            ))
            .action(Action::copy(
                "copy-host",
                ctx.tr("Hostnamen kopieren", "Copy host name"),
                host,
            ));
        if let Some(os) = s.os() {
            item = item.keyword(os.to_owned());
        }
        if cpu.is_some_and(|c| level(c, cfg.cpu_warn) != Health::Ok) {
            item = item.badge(Badge::new(
                ctx.tr("CPU-Last hoch", "high CPU"),
                Tone::Warning,
            ));
        }
        if memory.is_some_and(|m| level(m, cfg.memory_warn) != Health::Ok) {
            item = item.badge(Badge::new(
                ctx.tr("Speicher knapp", "low memory"),
                Tone::Warning,
            ));
        }
        if disk.is_some_and(|d| level(d, cfg.disk_warn) != Health::Ok) {
            item = item.badge(Badge::new(
                ctx.tr("Platte fast voll", "disk almost full"),
                Tone::Warning,
            ));
        }
        item.preview(Preview::Table(self.rows(s)))
    }

    fn rows(&self, s: &Snapshot) -> Vec<(String, String)> {
        let ctx = &self.ctx;
        let de = ctx.german;
        let mut rows = Vec::new();
        if let Some(os) = s.os() {
            rows.push(("System".to_owned(), os.to_owned()));
        }
        if let Some(c) = s.cpu_percent() {
            let mut text = pct(c, de);
            if let Some(n) = s.load.as_ref().and_then(|l| l.cpucore) {
                text.push_str(&format!(" · {n} {}", ctx.tr("Kerne", "cores")));
            }
            rows.push(("CPU".to_owned(), text));
        }
        if let Some(m) = &s.memory
            && let Some(p) = m.percent
        {
            let mut text = pct(p, de);
            if let (Some(used), Some(total)) = (m.used, m.total) {
                text.push_str(&format!(
                    " · {} / {}",
                    common::bytes(used, de),
                    common::bytes(total, de)
                ));
            }
            rows.push((ctx.tr("Arbeitsspeicher", "Memory").to_owned(), text));
        }
        if let Some(l) = &s.load
            && let (Some(a), Some(b), Some(c)) = (l.min1, l.min5, l.min15)
        {
            rows.push((
                ctx.tr("Last (1/5/15 min)", "Load (1/5/15 min)").to_owned(),
                format!(
                    "{} · {} · {}",
                    load_text(a, de),
                    load_text(b, de),
                    load_text(c, de)
                ),
            ));
        }
        if let Some(u) = &s.uptime {
            rows.push((ctx.tr("Laufzeit", "Uptime").to_owned(), u.clone()));
        }
        for f in &s.file_systems {
            let mut parts = Vec::new();
            if let Some(p) = f.percent {
                parts.push(pct(p, de));
            }
            if let (Some(used), Some(size)) = (f.used, f.size) {
                parts.push(format!(
                    "{} / {}",
                    common::bytes(used, de),
                    common::bytes(size, de)
                ));
            }
            if let Some(t) = &f.fs_type {
                parts.push(t.clone());
            }
            rows.push((f.mnt_point.clone(), parts.join(" · ")));
        }
        rows
    }

    fn checks(&self, s: &Snapshot) -> Vec<Check> {
        let ctx = &self.ctx;
        let de = ctx.german;
        let cfg = &self.cfg;
        let url = cfg.url.to_string();
        let mut out = Vec::new();
        if let Some(c) = s.cpu_percent() {
            out.push(
                Check::new("cpu", "CPU", level(c, cfg.cpu_warn))
                    .detail(pct(c, de))
                    .url(url.clone()),
            );
        }
        if let Some(m) = s.memory_percent() {
            out.push(
                Check::new(
                    "memory",
                    ctx.tr("Arbeitsspeicher", "Memory"),
                    level(m, cfg.memory_warn),
                )
                .detail(format!("{} {}", pct(m, de), ctx.tr("belegt", "used")))
                .url(url.clone()),
            );
        }
        for f in &s.file_systems {
            let Some(p) = f.percent else { continue };
            let mut detail = format!("{} {}", pct(p, de), ctx.tr("belegt", "used"));
            if let Some(free) = f.free() {
                detail.push_str(&format!(
                    " · {} {}",
                    common::bytes(free, de),
                    ctx.tr("frei", "free")
                ));
            }
            out.push(
                Check::new(
                    format!("fs:{}", f.mnt_point),
                    format!("{} {}", ctx.tr("Platte", "Disk"), f.mnt_point),
                    level(p, cfg.disk_warn),
                )
                .detail(detail)
                .url(url.clone()),
            );
        }
        out
    }
}

/// The search provider of a host.
#[derive(Debug, Clone)]
pub struct GlancesProvider(pub Arc<Glances>);

#[async_trait]
impl Provider for GlancesProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let p = &self.0;
        let snap = p.snapshot().await?;
        Ok(common::mark_stale(
            vec![p.item(&snap)],
            p.cache.stale(),
            &p.ctx,
        ))
    }
}

#[async_trait]
impl StatusSource for Glances {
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
        let snap = self.cache.get_fresh(|| self.fetch(&self.check)).await?;
        Ok(self.checks(&snap))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    /// `base64("glances:glances-pw-77")`.
    const BASIC: &str = "Basic Z2xhbmNlczpnbGFuY2VzLXB3LTc3";

    const FS: &str = r#"[
        {"device_name":"/dev/sda1","mnt_point":"/","percent":71.0,"size":536870912000,"used":381178347520,"free":155692564480,"fs_type":"ext4","key":"mnt_point"},
        {"device_name":"/dev/sda15","mnt_point":"/boot/efi","percent":5.2,"size":109422592,"used":5689958,"fs_type":"vfat"},
        {"device_name":"/dev/sdb1","mnt_point":"/srv/data","percent":88.0,"size":1000,"used":880,"fs_type":"xfs"},
        {"device_name":"/dev/sdb1","mnt_point":"/mnt/data","percent":88.0,"size":1000,"used":880,"fs_type":"xfs"},
        {"device_name":"/dev/sdc1","mnt_point":"/var","percent":85.0,"size":100,"used":85,"fs_type":"ext4"},
        {"device_name":"/dev/loop0","mnt_point":"/snap/core/123","percent":100.0,"size":10,"used":10,"fs_type":"squashfs"},
        {"device_name":"tmpfs","mnt_point":"/dev/shm","percent":0.0,"size":10,"used":0,"fs_type":"tmpfs"},
        {"device_name":"udev","mnt_point":"/dev","percent":0.0,"fs_type":"devtmpfs"},
        {"device_name":"overlay","mnt_point":"/var/lib/docker/overlay2/abc/merged","percent":71.0,"fs_type":"overlay"}
    ]"#;

    async fn setup(german: bool, extra: &str) -> (MockServer, GlancesProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/glances", &SecretString::new("glances-pw-77"), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let toml = format!(
            "[[integrations.glances]]\nname = \"nas\"\nurl = \"{}\"\n{extra}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .glances
            .remove(0);
        (server, GlancesProvider(Glances::new(cfg, ctx).unwrap()))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("gl {text}"),
            text: text.into(),
            keyword: Some("gl".into()),
            generation: 1,
        }
    }

    async fn mock(server: &MockServer, endpoint: &str, body: &str) {
        Mock::given(method("GET"))
            .and(path(format!("/api/4/{endpoint}")))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json"),
            )
            .mount(server)
            .await;
    }

    async fn mock_all(server: &MockServer) {
        mock(
            server,
            "system",
            r#"{"os_name":"Linux","hostname":"nas-01","platform":"64bit","linux_distro":"Debian GNU/Linux 12","os_version":"6.1.0","hr_name":"Debian 12 64bit"}"#,
        )
        .await;
        mock(
            server,
            "cpu",
            r#"{"total":12.3,"user":8.1,"system":4.2,"cpucore":8}"#,
        )
        .await;
        mock(
            server,
            "mem",
            r#"{"total":17179869184,"available":10307921510,"percent":40.1,"used":6871947674,"free":10307921510}"#,
        )
        .await;
        mock(server, "fs", FS).await;
        mock(
            server,
            "load",
            r#"{"min1":0.52,"min5":0.61,"min15":0.7,"cpucore":8}"#,
        )
        .await;
        mock(server, "uptime", r#""3 days, 4:05:06""#).await;
    }

    #[tokio::test]
    async fn one_result_per_host_with_usage_and_preview() {
        let (server, p) = setup(true, "").await;
        mock_all(&server).await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 1);
        let it = &items[0];
        assert_eq!(it.id, "nas");
        assert_eq!(it.title, "nas-01", "the host name Glances reports");
        assert_eq!(
            it.subtitle.as_deref(),
            Some("CPU 12 % · RAM 40 % · Platte 88 %"),
            "the fullest real file system"
        );
        assert!(it.badges.is_empty(), "below the default thresholds");
        let actions: Vec<_> = it.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(actions, ["open", "copy-host"]);
        assert!(
            matches!(&it.actions[0].kind, ActionKind::Open { target } if target.starts_with(&server.uri()))
        );
        assert!(matches!(&it.actions[1].kind, ActionKind::Copy { text } if text == "127.0.0.1"));
        assert!(it.keywords.contains(&"Debian 12 64bit".to_owned()));

        let Some(Preview::Table(rows)) = &it.preview else {
            panic!("a table preview");
        };
        let row = |k: &str| {
            rows.iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(row("System"), Some("Debian 12 64bit"));
        assert_eq!(row("CPU"), Some("12 % · 8 Kerne"));
        assert_eq!(row("Arbeitsspeicher"), Some("40 % · 6,4 GiB / 16,0 GiB"));
        assert_eq!(row("Last (1/5/15 min)"), Some("0,52 · 0,61 · 0,70"));
        assert_eq!(row("Laufzeit"), Some("3 days, 4:05:06"));
        assert_eq!(row("/"), Some("71 % · 355,0 GiB / 500,0 GiB · ext4"));
        let mounts: Vec<_> = rows
            .iter()
            .filter(|(k, _)| k.starts_with('/'))
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(mounts, ["/", "/boot/efi", "/mnt/data", "/var"]);

        assert_eq!(p.info().keyword.as_deref(), Some("gl"));
        assert!(p.info().remote);
        // Six endpoints, asked once: the second search uses the cache.
        let _ = p.search(&q("nas")).await.unwrap();
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 6);
        assert!(
            requests
                .iter()
                .all(|r| !r.headers.contains_key("authorization")),
            "no credentials configured, none sent"
        );
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn status_checks_cpu_memory_and_real_file_systems_against_thresholds() {
        let (server, p) = setup(false, "cpu_warn = 10\ndisk_warn = 85\n").await;
        mock_all(&server).await;
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "cpu",
                "memory",
                "fs:/",
                "fs:/boot/efi",
                "fs:/mnt/data",
                "fs:/var"
            ],
            "no pseudo file systems, a device mounted twice counts once"
        );
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        assert_eq!(by_id("cpu").health, Health::Degraded, "12 % ≥ 10 %");
        assert_eq!(by_id("cpu").detail.as_deref(), Some("12%"));
        assert_eq!(by_id("memory").health, Health::Ok);
        assert_eq!(by_id("memory").detail.as_deref(), Some("40% used"));
        assert_eq!(by_id("fs:/").health, Health::Ok);
        assert_eq!(
            by_id("fs:/").detail.as_deref(),
            Some("71% used · 145.0 GiB free")
        );
        assert_eq!(by_id("fs:/").title, "Disk /");
        assert_eq!(by_id("fs:/mnt/data").health, Health::Degraded);
        assert_eq!(
            by_id("fs:/var").health,
            Health::Degraded,
            "the threshold itself counts"
        );
        let web = format!("{}/", server.uri());
        assert!(
            checks
                .iter()
                .all(|c| c.url.as_deref() == Some(web.as_str()))
        );

        let items = p.search(&q("")).await.unwrap();
        let badges: Vec<_> = items[0].badges.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(badges, ["high CPU", "disk almost full"]);
    }

    #[tokio::test]
    async fn basic_auth_is_sent_when_configured() {
        let (server, p) = setup(
            false,
            "username = \"glances\"\npassword = \"credman:scry/glances\"\n",
        )
        .await;
        for (endpoint, body) in [
            ("system", r#"{"hostname":"nas"}"#),
            ("cpu", r#"{"total":1.0}"#),
            ("mem", r#"{"percent":2.0}"#),
            ("fs", "[]"),
            ("load", r#"{"min1":0.1}"#),
            ("uptime", r#""1:00:00""#),
        ] {
            Mock::given(method("GET"))
                .and(path(format!("/api/4/{endpoint}")))
                .and(header("Authorization", BASIC))
                .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
                .expect(1)
                .mount(&server)
                .await;
        }
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["cpu", "memory"]);
    }

    #[tokio::test]
    async fn rejected_passwords_are_reported_without_the_secret() {
        let (server, p) = setup(
            false,
            "username = \"glances\"\npassword = \"credman:scry/glances\"\n",
        )
        .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401).set_body_string("bad password glances-pw-77"))
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(!e.message.contains("glances-pw-77"), "{}", e.message);
        assert!(!e.message.contains("Z2xhbmNl"), "{}", e.message);

        // An error page that echoes the password does not leak it either.
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(400).set_body_string("unknown user glances:glances-pw-77"),
            )
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert!(e.message.contains("unknown user"), "{}", e.message);
        assert!(!e.message.contains("glances-pw-77"), "{}", e.message);
    }

    #[tokio::test]
    async fn missing_endpoints_leave_their_values_out() {
        let (server, p) = setup(false, "").await;
        // An older Glances without system, fs, load and uptime: wiremock answers 404.
        mock(&server, "cpu", r#"{"total":50.0}"#).await;
        mock(&server, "mem", r#"{"percent":93.0}"#).await;
        let items = p.search(&q("")).await.unwrap();
        let it = &items[0];
        assert_eq!(it.title, "nas", "the instance name without a host name");
        assert_eq!(it.subtitle.as_deref(), Some("CPU 50% · RAM 93%"));
        let badges: Vec<_> = it.badges.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(badges, ["low memory"]);
        assert!(
            matches!(&it.preview, Some(Preview::Table(rows)) if rows.len() == 2),
            "{:?}",
            it.preview
        );
        let checks = p.0.poll().await.unwrap();
        let ids: Vec<_> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["cpu", "memory"]);
        assert_eq!(checks[1].health, Health::Degraded);
    }

    #[tokio::test]
    async fn no_endpoint_at_all_is_an_error() {
        let (_server, p) = setup(false, "").await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.code.as_deref(), Some("not-found"));
        assert!(e.message.contains("Glances 4"), "{}", e.message);
    }

    #[test]
    fn pseudo_and_duplicate_file_systems_are_dropped() {
        let all: Vec<FileSystem> = serde_json::from_str(FS).unwrap();
        let real = real_file_systems(all);
        let mounts: Vec<_> = real.iter().map(|f| f.mnt_point.as_str()).collect();
        assert_eq!(mounts, ["/", "/boot/efi", "/mnt/data", "/var"]);
        assert_eq!(load_text(0.7, true), "0,70");
        assert_eq!(level(90.0, 90), Health::Degraded);
        assert_eq!(level(89.9, 90), Health::Ok);
    }

    #[test]
    fn build_registers_enabled_hosts_as_provider_and_status_source() {
        let l = scry_config::load_str(
            "[[integrations.glances]]\nname = \"nas\"\nurl = \"http://nas.example.internal:61208\"\nkeyword = \"nas\"\npoll_interval = \"2m\"\n\
             [[integrations.glances]]\nname = \"old\"\nenabled = false\nurl = \"http://old.example.internal:61208\"\n",
        );
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let built = crate::build(&l.config.integrations, &ctx, None);
        let infos: Vec<_> = built.providers.iter().map(|p| p.info()).collect();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].id, "glances.nas");
        assert_eq!(
            infos[0].keyword.as_deref(),
            Some("nas"),
            "the instance's keyword"
        );
        assert_eq!(built.sources.len(), 1);
        assert_eq!(built.sources[0].name(), "Glances nas");
        assert_eq!(built.sources[0].interval(), Duration::from_secs(120));
        assert!(built.failed.is_empty());
    }
}
