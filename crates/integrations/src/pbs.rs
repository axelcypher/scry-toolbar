//! Proxmox Backup Server: datastores and backup groups, with their usage and age.
//!
//! The inventory (datastores, their usage and the backup groups of each) is fetched together and
//! cached briefly, so typing does not ask the server on every key. The groups are asked per
//! datastore: one that cannot be read (a removable datastore that is not mounted, maintenance
//! mode, no `Datastore.Audit` on it) is reported with its error, and the others stay usable.
//! PBS has no actions that change something. Status: datastore usage, overdue backup groups and
//! the tasks that failed in the last 24 hours.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use scry_config::integrations::PbsConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query,
    Risk, Tone,
};
use scry_net::{Http, Method, NetError};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use url::Url;

use crate::common::{self, AnsweredParts, Cache, Credential, Ctx, Envelope, Kind, SignInGuard};

pub const KIND: Kind = Kind {
    key: "pbs",
    label: "Proxmox Backup",
    keyword: "pbs",
    icon: "database",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(60),
    inventory_ttl: Duration::from_secs(30),
    actions: false,
};

/// Datastore use from which the datastore counts as degraded.
const STORAGE_WARN: f64 = 0.9;
/// How far back failed tasks are reported.
const TASK_WINDOW: i64 = 24 * 3600;
/// Most failed tasks asked for.
const TASK_LIMIT: usize = 50;

/// The current Unix time in seconds; a parameter so tests can fix "now".
pub type Clock = fn() -> i64;

/// The wall clock.
pub fn system_clock() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// One entry of `/admin/datastore`.
#[derive(Debug, Deserialize)]
struct DatastoreEntry {
    store: String,
    #[serde(default)]
    comment: Option<String>,
}

/// One entry of `/status/datastore-usage`.
#[derive(Debug, Deserialize)]
struct UsageEntry {
    store: String,
    #[serde(default)]
    total: Option<u64>,
    #[serde(default)]
    used: Option<u64>,
    #[serde(default)]
    avail: Option<u64>,
    /// Set when the datastore could not be looked up.
    #[serde(default)]
    error: Option<String>,
}

/// A datastore with its usage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datastore {
    pub store: String,
    pub comment: Option<String>,
    /// Bytes.
    pub total: Option<u64>,
    pub used: Option<u64>,
    pub avail: Option<u64>,
    /// Why the server could not read the datastore's usage or its backup groups.
    pub error: Option<String>,
    /// The error is a chosen state, not an outage: an unmounted removable datastore,
    /// maintenance mode, or no right on this one store ([`chosen_state`]).
    pub chosen: bool,
}

/// Whether a message of the server names a state the administrator chose: PBS's own wording
/// for an unmounted removable datastore ("datastore 'usb' is not mounted") or one in maintenance
/// mode. Only the server's message is looked at, never a whole error text (which also holds the
/// host, the port and the service name).
fn chosen_message(message: &str) -> bool {
    let lower = message.to_lowercase();
    lower.contains("is not mounted") || lower.contains("maintenance")
}

/// Whether reading a datastore failed because of a chosen state: no right on this store (HTTP
/// 403) or a client error whose message is one of PBS's (see [`chosen_message`]). Timeouts,
/// server errors (an unreadable chunk store) and everything else are outages.
fn chosen_state(e: &NetError) -> bool {
    match e {
        NetError::Forbidden { .. } => true,
        NetError::Status { status, detail, .. } if (400..500).contains(status) => {
            chosen_message(detail)
        }
        _ => false,
    }
}

impl Datastore {
    /// The used share of the total, if known.
    #[allow(clippy::cast_precision_loss)]
    pub fn share(&self) -> Option<f64> {
        match (self.used, self.total) {
            (Some(used), Some(total)) if total > 0 => Some(used as f64 / total as f64),
            _ => None,
        }
    }

    fn item_id(&self) -> String {
        format!("datastore/{}", self.store)
    }
}

/// One backup group of a datastore (`vm/100`, `ct/101`, `host/nas`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BackupGroup {
    /// The datastore the group belongs to (not part of the API answer).
    #[serde(skip)]
    pub store: String,
    /// `vm`, `ct` or `host`.
    #[serde(rename = "backup-type")]
    pub backup_type: String,
    #[serde(rename = "backup-id")]
    pub backup_id: String,
    /// Unix time of the newest snapshot.
    #[serde(rename = "last-backup", default)]
    pub last_backup: Option<i64>,
    #[serde(rename = "backup-count", default)]
    pub backup_count: Option<u64>,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
}

impl BackupGroup {
    /// The group as `proxmox-backup-client` names it: `vm/100`.
    pub fn path(&self) -> String {
        format!("{}/{}", self.backup_type, self.backup_id)
    }

    fn item_id(&self) -> String {
        format!("group/{}/{}", self.store, self.path())
    }

    fn comment(&self) -> Option<&str> {
        self.comment
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
    }

    /// Sorts numeric ids by value (`vm/99` before `vm/100`).
    fn sort_key(&self) -> (&str, &str, Option<u64>, &str) {
        (
            &self.store,
            &self.backup_type,
            self.backup_id.parse().ok(),
            &self.backup_id,
        )
    }
}

/// Datastores and backup groups of the server, limited to the configured datastores.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    pub datastores: Vec<Datastore>,
    pub groups: Vec<BackupGroup>,
    /// When the groups of each datastore (by name) last answered, and which are taken over.
    pub parts: AnsweredParts,
}

/// One entry of `/nodes/localhost/tasks`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Task {
    pub upid: String,
    #[serde(default)]
    pub worker_type: Option<String>,
    #[serde(default)]
    pub worker_id: Option<String>,
    #[serde(default)]
    pub starttime: Option<i64>,
    /// `OK`, `WARNINGS: <n>`, `unknown` or the error message; missing while running.
    #[serde(default)]
    pub status: Option<String>,
}

impl Task {
    /// Finished with an error (warnings and running tasks are not failures).
    fn failed(&self) -> bool {
        self.status
            .as_deref()
            .is_some_and(|s| s != "OK" && !s.starts_with("WARNINGS"))
    }
}

/// A Proxmox Backup Server: search provider and status source.
pub struct Pbs {
    cfg: PbsConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Inventory>,
    clock: Clock,
    /// A token PBS rejected is not sent on every search and poll.
    guard: SignInGuard,
}

impl std::fmt::Debug for Pbs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pbs")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl Pbs {
    pub fn new(cfg: PbsConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        Self::with_clock(cfg, ctx, system_clock)
    }

    /// Like [`Pbs::new`], with the clock that ages of backups are measured against.
    pub fn with_clock(cfg: PbsConfig, ctx: Ctx, clock: Clock) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            clock,
            guard: SignInGuard::new(Credential::Token),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// The value of the API token header (`PBSAPIToken=<id>:<secret>`), resolved once per fetch.
    /// `Err` with the remembered rejection while PBS's last refusal of the token is recent.
    async fn token(&self) -> Result<SecretString, ProviderError> {
        let secret = self
            .ctx
            .credential(&self.cfg, "token_secret", self.cfg.token_secret.as_ref())
            .await?;
        // The bare secret is removed from errors too, not only the whole header.
        self.http.set_secret("pbs-token-secret", secret.expose());
        let token_id = self
            .ctx
            .credential_text(&self.cfg, "token_id", self.cfg.token_id.as_deref())
            .await?;
        let token = SecretString::new(format!("PBSAPIToken={token_id}:{}", secret.expose()));
        self.guard.check(&token, &self.ctx)?;
        Ok(token)
    }

    /// `GET` an API URL and unwrap its `data`.
    async fn get<T: DeserializeOwned>(
        &self,
        http: &Http,
        url: Url,
        token: &SecretString,
    ) -> Result<T, ProviderError> {
        let req = http.secret_header(
            http.request_url(Method::GET, url),
            "Authorization",
            token.expose(),
        )?;
        let env: Envelope<T> = self.guard.note(token, http.json(req).await)?;
        Ok(env.data)
    }

    /// Whether a datastore is one of the configured ones (all when none are configured).
    fn wanted(&self, store: &str) -> bool {
        self.cfg.datastores.is_empty() || self.cfg.datastores.iter().any(|d| d == store)
    }

    /// Datastores, usage and groups (cached).
    pub async fn inventory(&self) -> Result<Arc<Inventory>, ProviderError> {
        self.cache.get(|| self.fetch_inventory(&self.http)).await
    }

    async fn fetch_inventory(&self, http: &Http) -> Result<Inventory, ProviderError> {
        let token = self.token().await?;
        let stores_url = http.url("api2/json/admin/datastore")?;
        let usage_url = http.url("api2/json/status/datastore-usage")?;
        let (stores, usage) = tokio::join!(
            self.get::<Vec<DatastoreEntry>>(http, stores_url, &token),
            self.get::<Vec<UsageEntry>>(http, usage_url, &token),
        );
        let (stores, mut usage) = (stores?, usage?);
        let mut datastores: Vec<Datastore> = stores
            .into_iter()
            .filter(|s| self.wanted(&s.store))
            .map(|s| {
                let u = usage
                    .iter()
                    .position(|u| u.store == s.store)
                    .map(|i| usage.swap_remove(i));
                let error = u.as_ref().and_then(|u| u.error.clone());
                Datastore {
                    comment: s.comment.filter(|c| !c.trim().is_empty()),
                    total: u.as_ref().and_then(|u| u.total),
                    used: u.as_ref().and_then(|u| u.used),
                    avail: u.as_ref().and_then(|u| u.avail),
                    chosen: error.as_deref().is_some_and(chosen_message),
                    error,
                    store: s.store,
                }
            })
            .collect();
        // Each datastore on its own: one that cannot be read keeps its error and the groups it
        // had last time (for as long as that answer is not too old).
        let lists = futures::future::join_all(
            datastores
                .iter()
                .map(|d| self.groups(http, &d.store, &token)),
        )
        .await;
        let mut groups: Vec<BackupGroup> = Vec::new();
        let mut parts = AnsweredParts::default();
        let previous = self.cache.last();
        for (d, list) in datastores.iter_mut().zip(lists) {
            match list {
                Ok(list) => {
                    parts.answered(d.store.clone());
                    groups.extend(list);
                }
                Err(e) => {
                    tracing::debug!(store = %d.store, error = %e, "backup groups not readable; the last answer is kept");
                    d.chosen |= chosen_state(&e);
                    d.error.get_or_insert(ProviderError::from(e).message);
                    // A datastore that fails once keeps its groups (and their overdue backups).
                    if let Some(p) = &previous
                        && parts.carry(&p.parts, &d.store, self.cache.max_age())
                    {
                        groups.extend(p.groups.iter().filter(|g| g.store == d.store).cloned());
                    }
                }
            }
        }
        groups.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
        Ok(Inventory {
            datastores,
            groups,
            parts,
        })
    }

    /// The backup groups of one datastore.
    async fn groups(
        &self,
        http: &Http,
        store: &str,
        token: &SecretString,
    ) -> Result<Vec<BackupGroup>, NetError> {
        let mut url = http.url("api2/json/admin/datastore")?;
        url.path_segments_mut()
            .map_err(|()| NetError::Config("the PBS address cannot take a path".to_owned()))?
            .extend([store, "groups"]);
        let req = http.secret_header(
            http.request_url(Method::GET, url),
            "Authorization",
            token.expose(),
        )?;
        let env: Envelope<Vec<BackupGroup>> = self.guard.note(token, http.json(req).await)?;
        let mut groups = env.data;
        for g in &mut groups {
            g.store = store.to_owned();
        }
        Ok(groups)
    }

    /// Tasks that failed since `now` minus 24 hours, newest first (asked once, for the status).
    pub async fn failed_tasks(&self, now: i64) -> Result<Vec<Task>, ProviderError> {
        let token = self.token().await?;
        let since = now.saturating_sub(TASK_WINDOW);
        let http = &self.check;
        let mut url = http.url("api2/json/nodes/localhost/tasks")?;
        url.query_pairs_mut()
            .append_pair("errors", "1")
            .append_pair("since", &since.to_string())
            .append_pair("limit", &TASK_LIMIT.to_string());
        let tasks: Vec<Task> = self.get(http, url, &token).await?;
        // The server filters already; this also holds for versions that ignore a parameter.
        Ok(tasks
            .into_iter()
            .filter(|t| t.failed() && t.starttime.is_none_or(|s| s >= since))
            .collect())
    }

    fn max_age(&self) -> i64 {
        i64::try_from(self.cfg.max_backup_age.get().as_secs()).unwrap_or(i64::MAX)
    }

    /// Seconds since the newest snapshot of a group.
    fn age(g: &BackupGroup, now: i64) -> Option<i64> {
        g.last_backup.map(|t| now.saturating_sub(t).max(0))
    }

    /// Whether the newest snapshot of a group is older than allowed. A group without snapshots
    /// has nothing that could be overdue.
    pub fn overdue(&self, g: &BackupGroup, now: i64) -> bool {
        Self::age(g, now).is_some_and(|a| a > self.max_age())
    }

    /// The web interface, at a datastore if given.
    fn ui_url(&self, store: Option<&str>) -> String {
        let base = self.cfg.url.to_string();
        let base = base.trim_end_matches('/');
        match store {
            Some(s) => format!("{base}/#DataStore-{s}"),
            None => format!("{base}/"),
        }
    }

    fn usage_text(&self, d: &Datastore) -> Option<String> {
        let de = self.ctx.german;
        let share = d.share()?;
        Some(match d.avail {
            Some(free) => format!(
                "{} · {} {}",
                common::percent(share, de),
                common::bytes(free, de),
                self.ctx.tr("frei", "free")
            ),
            None => format!(
                "{} {}",
                common::percent(share, de),
                self.ctx.tr("belegt", "used")
            ),
        })
    }

    fn datastore_item(&self, d: &Datastore, groups: usize) -> Item {
        let ctx = &self.ctx;
        let de = ctx.german;
        let subtitle = self
            .usage_text(d)
            .or_else(|| d.comment.clone())
            .unwrap_or_else(|| "Datastore".to_owned());
        let mut item = Item::new(d.item_id(), d.store.clone())
            .subtitle(subtitle)
            .icon(Icon::Builtin("database".to_owned()))
            .keyword("datastore")
            .action(Action::new(
                "open",
                ctx.tr("In PBS öffnen", "Open in PBS"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.ui_url(Some(&d.store)),
                },
            ))
            .action(Action::copy(
                "copy-id",
                ctx.tr("Namen kopieren", "Copy name"),
                d.store.clone(),
            ));
        if let Some(c) = &d.comment {
            item = item.keyword(c.clone());
        }
        if d.error.is_some() {
            item = item.badge(Badge::new(ctx.tr("Fehler", "error"), Tone::Error));
        } else if d.share().is_some_and(|s| s >= STORAGE_WARN) {
            item = item.badge(Badge::new(
                ctx.tr("fast voll", "almost full"),
                Tone::Warning,
            ));
        }
        let mut rows = vec![("Datastore".to_owned(), d.store.clone())];
        if let Some(c) = &d.comment {
            rows.push((ctx.tr("Kommentar", "Comment").to_owned(), c.clone()));
        }
        if let (Some(used), Some(total), Some(share)) = (d.used, d.total, d.share()) {
            rows.push((
                ctx.tr("Belegt", "Used").to_owned(),
                format!(
                    "{} / {} ({})",
                    common::bytes(used, de),
                    common::bytes(total, de),
                    common::percent(share, de)
                ),
            ));
        }
        if let Some(free) = d.avail {
            rows.push((ctx.tr("Frei", "Free").to_owned(), common::bytes(free, de)));
        }
        rows.push((
            ctx.tr("Backup-Gruppen", "Backup groups").to_owned(),
            groups.to_string(),
        ));
        if let Some(e) = &d.error {
            rows.push((ctx.tr("Fehler", "Error").to_owned(), e.clone()));
        }
        item.preview(Preview::Table(rows))
    }

    fn group_item(&self, g: &BackupGroup, now: i64) -> Item {
        let ctx = &self.ctx;
        let de = ctx.german;
        let path = g.path();
        let title = match g.comment() {
            Some(c) => format!("{path} ({c})"),
            None => path.clone(),
        };
        let mut parts = vec![last_backup(Self::age(g, now), de)];
        if let Some(n) = g.backup_count {
            parts.push(snapshots(n, de));
        }
        parts.push(g.store.clone());
        let icon = match g.backup_type.as_str() {
            "vm" => "vm",
            "ct" => "container",
            "host" => "server",
            _ => "database",
        };
        let mut item = Item::new(g.item_id(), title)
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin(icon.to_owned()))
            .keyword(g.backup_id.clone())
            .keyword(path.clone())
            .keyword(g.store.clone())
            .action(Action::new(
                "open",
                ctx.tr("In PBS öffnen", "Open in PBS"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.ui_url(Some(&g.store)),
                },
            ))
            .action(Action::copy(
                "copy-id",
                ctx.tr("ID kopieren", "Copy ID"),
                path.clone(),
            ));
        if let Some(c) = g.comment() {
            item = item.keyword(c.to_owned());
        }
        if self.overdue(g, now) {
            item = item.badge(Badge::new(ctx.tr("überfällig", "overdue"), Tone::Warning));
        }
        let mut rows = vec![
            (ctx.tr("Gruppe", "Group").to_owned(), path),
            ("Datastore".to_owned(), g.store.clone()),
        ];
        if let Some(a) = Self::age(g, now) {
            rows.push((
                ctx.tr("Letztes Backup", "Last backup").to_owned(),
                ago(a, de),
            ));
        }
        rows.push((
            ctx.tr("Höchstalter", "Maximum age").to_owned(),
            age_text(self.max_age(), de),
        ));
        if let Some(n) = g.backup_count {
            rows.push(("Snapshots".to_owned(), n.to_string()));
        }
        if let Some(o) = &g.owner {
            rows.push((ctx.tr("Besitzer", "Owner").to_owned(), o.clone()));
        }
        if let Some(c) = g.comment() {
            rows.push((ctx.tr("Kommentar", "Comment").to_owned(), c.to_owned()));
        }
        item.preview(Preview::Table(rows))
    }

    fn datastore_check(&self, d: &Datastore) -> Option<Check> {
        let ctx = &self.ctx;
        let check = |h: Health| {
            Check::new(d.item_id(), d.store.clone(), h).url(self.ui_url(Some(&d.store)))
        };
        if let Some(e) = &d.error {
            // An unmounted removable datastore, maintenance mode or a missing right on this one
            // store are chosen states, not outages: nothing is known about the datastore.
            let health = if d.chosen {
                Health::Unknown
            } else {
                Health::Down
            };
            return Some(check(health).detail(e.clone()));
        }
        let share = d.share()?;
        let h = if share >= STORAGE_WARN {
            Health::Degraded
        } else {
            Health::Ok
        };
        let mut detail = format!(
            "{} {}",
            common::percent(share, ctx.german),
            ctx.tr("belegt", "used")
        );
        if let Some(free) = d.avail {
            detail.push_str(&format!(
                " · {} {}",
                common::bytes(free, ctx.german),
                ctx.tr("frei", "free")
            ));
        }
        Some(check(h).detail(detail))
    }

    fn backup_checks(&self, groups: &[BackupGroup], now: i64) -> Vec<Check> {
        let ctx = &self.ctx;
        let de = ctx.german;
        let overdue: Vec<&BackupGroup> = groups.iter().filter(|g| self.overdue(g, now)).collect();
        let mut out: Vec<Check> = overdue
            .iter()
            .map(|g| {
                Check::new(
                    g.item_id(),
                    format!("{} ({})", g.path(), g.store),
                    Health::Degraded,
                )
                .detail(last_backup(Self::age(g, now), de))
                .url(self.ui_url(Some(&g.store)))
            })
            .collect();
        let summary = if overdue.is_empty() {
            Check::new("backups", "Backups", Health::Ok).detail(match (groups.len(), de) {
                (1, true) => "1 Gruppe aktuell".to_owned(),
                (1, false) => "1 group up to date".to_owned(),
                (n, true) => format!("{n} Gruppen aktuell"),
                (n, false) => format!("{n} groups up to date"),
            })
        } else {
            Check::new("backups", "Backups", Health::Degraded).detail(if de {
                format!("{} von {} Gruppen überfällig", overdue.len(), groups.len())
            } else {
                format!("{} of {} groups overdue", overdue.len(), groups.len())
            })
        };
        out.push(summary.url(self.ui_url(None)));
        out
    }

    fn task_check(&self, tasks: Result<Vec<Task>, ProviderError>) -> Check {
        let ctx = &self.ctx;
        let check =
            |h: Health| Check::new("tasks", ctx.tr("Aufgaben", "Tasks"), h).url(self.ui_url(None));
        match tasks {
            Ok(tasks) if tasks.is_empty() => {
                check(Health::Ok).detail(ctx.tr("keine Fehler in 24 h", "no failures in 24 h"))
            }
            Ok(tasks) => {
                let count = if tasks.len() >= TASK_LIMIT {
                    format!("{TASK_LIMIT}+")
                } else {
                    tasks.len().to_string()
                };
                check(Health::Degraded).detail(format!(
                    "{count} {}: {}",
                    ctx.tr("fehlgeschlagen", "failed"),
                    task_kinds(&tasks)
                ))
            }
            // The datastores are still worth reporting when only the task list fails.
            Err(e) => check(Health::Unknown).detail(e.message),
        }
    }
}

/// "backup (2), verify": the kinds of tasks, most frequent first.
fn task_kinds(tasks: &[Task]) -> String {
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for t in tasks {
        let kind = t.worker_type.as_deref().unwrap_or("?");
        match kinds.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += 1,
            None => kinds.push((kind, 1)),
        }
    }
    kinds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    kinds
        .iter()
        .map(|(k, n)| {
            if *n == 1 {
                (*k).to_owned()
            } else {
                format!("{k} ({n})")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A duration in its largest sensible unit: "12 min", "5 h", "3 T" / "3 d".
fn age_text(secs: i64, german: bool) -> String {
    match secs {
        ..3600 => format!("{} min", (secs / 60).max(1)),
        3600..172_800 => format!("{} h", secs / 3600),
        _ if german => format!("{} T", secs / 86_400),
        _ => format!("{} d", secs / 86_400),
    }
}

/// "vor 5 h" / "5 h ago".
fn ago(secs: i64, german: bool) -> String {
    let t = age_text(secs, german);
    if german {
        format!("vor {t}")
    } else {
        format!("{t} ago")
    }
}

/// "letztes Backup vor 5 h" / "last backup 5 h ago".
fn last_backup(age: Option<i64>, german: bool) -> String {
    match (age, german) {
        (Some(a), true) => format!("letztes Backup {}", ago(a, true)),
        (Some(a), false) => format!("last backup {}", ago(a, false)),
        (None, true) => "kein Backup".to_owned(),
        (None, false) => "no backup".to_owned(),
    }
}

fn snapshots(n: u64, german: bool) -> String {
    match (n, german) {
        (1, _) => "1 Snapshot".to_owned(),
        (_, true) => format!("{n} Snapshots"),
        (_, false) => format!("{n} snapshots"),
    }
}

/// The search provider of a backup server.
#[derive(Debug, Clone)]
pub struct PbsProvider(pub Arc<Pbs>);

#[async_trait]
impl Provider for PbsProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let p = &self.0;
        let inv = p.inventory().await?;
        let now = (p.clock)();
        let mut items: Vec<Item> = inv
            .datastores
            .iter()
            .map(|d| {
                let groups = inv.groups.iter().filter(|g| g.store == d.store).count();
                p.datastore_item(d, groups)
            })
            .collect();
        // Groups of a datastore taken over from an earlier answer are stale.
        items.extend(inv.groups.iter().map(|g| {
            common::mark_stale_one(p.group_item(g, now), inv.parts.is_carried(&g.store), &p.ctx)
        }));
        Ok(common::mark_stale(items, p.cache.stale(), &p.ctx))
    }
}

#[async_trait]
impl StatusSource for Pbs {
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
        let now = (self.clock)();
        let (inv, tasks) = tokio::join!(
            self.cache.get_fresh(|| self.fetch_inventory(&self.check)),
            self.failed_tasks(now)
        );
        let inv = inv?;
        let ctx = &self.ctx;
        let mut out: Vec<Check> = inv
            .datastores
            .iter()
            .filter_map(|d| self.datastore_check(d))
            .collect();
        // A configured datastore the server does not list: renamed, removed or not permitted.
        for name in &self.cfg.datastores {
            if !inv.datastores.iter().any(|d| &d.store == name) {
                out.push(
                    Check::new(format!("datastore/{name}"), name.clone(), Health::Unknown)
                        .detail(ctx.tr(
                            "nicht gefunden oder keine Berechtigung",
                            "not found or not permitted",
                        ))
                        .url(self.ui_url(None)),
                );
            }
        }
        // The groups of a datastore in a chosen state are not judged: an unmounted removable
        // datastore keeps its old list, whose backups only seem to age.
        let judged: Vec<BackupGroup> = inv
            .groups
            .iter()
            .filter(|g| {
                !inv.datastores
                    .iter()
                    .any(|d| d.chosen && d.store == g.store)
            })
            .cloned()
            .collect();
        out.extend(self.backup_checks(&judged, now));
        out.push(self.task_check(tasks));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    /// "Now" of the tests: 2026-10-15 12:00 UTC.
    const NOW: i64 = 1_792_065_600;

    fn fixed_clock() -> i64 {
        NOW
    }

    const TOKEN: &str = "PBSAPIToken=scry@pbs!launcher:pbs-secret-42";

    const DATASTORES: &str = r#"{"data":[
        {"store":"main","comment":"NAS"},
        {"store":"offsite"},
        {"store":"scratch","comment":""}
    ]}"#;

    const USAGE: &str = r#"{"data":[
        {"store":"main","total":1000000000000,"used":710000000000,"avail":290000000000,"history":[null]},
        {"store":"offsite","total":1000,"used":950,"avail":50},
        {"store":"scratch","error":"datastore is in maintenance mode"}
    ]}"#;

    fn groups_main() -> String {
        format!(
            r#"{{"data":[
                {{"backup-type":"vm","backup-id":"100","last-backup":{},"backup-count":34,"comment":"web","owner":"root@pam","files":["index.json.blob"]}},
                {{"backup-type":"ct","backup-id":"101","last-backup":{},"backup-count":7,"owner":"root@pam"}},
                {{"backup-type":"vm","backup-id":"99","last-backup":{},"backup-count":1}}
            ]}}"#,
            NOW - 5 * 3600,
            NOW - 3 * 86_400,
            NOW - 600
        )
    }

    fn groups_offsite() -> String {
        format!(
            r#"{{"data":[{{"backup-type":"host","backup-id":"nas","last-backup":{},"backup-count":2}}]}}"#,
            NOW - 3600
        )
    }

    async fn setup(german: bool, extra: &str) -> (MockServer, PbsProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/pbs", &SecretString::new("pbs-secret-42"), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let toml = format!(
            "[[integrations.pbs]]\nname = \"backup\"\nurl = \"{}\"\ntoken_id = \"scry@pbs!launcher\"\ntoken_secret = \"credman:scry/pbs\"\n{extra}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .pbs
            .remove(0);
        let p = Pbs::with_clock(cfg, ctx, fixed_clock).unwrap();
        (server, PbsProvider(p))
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("pbs {text}"),
            text: text.into(),
            keyword: Some("pbs".into()),
            generation: 1,
        }
    }

    async fn get(server: &MockServer, at: &str, body: String) {
        Mock::given(method("GET"))
            .and(path(at))
            .and(header("Authorization", TOKEN))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
            .mount(server)
            .await;
    }

    async fn mock_inventory(server: &MockServer) {
        get(server, "/api2/json/admin/datastore", DATASTORES.to_owned()).await;
        get(
            server,
            "/api2/json/status/datastore-usage",
            USAGE.to_owned(),
        )
        .await;
        get(
            server,
            "/api2/json/admin/datastore/main/groups",
            groups_main(),
        )
        .await;
        get(
            server,
            "/api2/json/admin/datastore/offsite/groups",
            groups_offsite(),
        )
        .await;
        get(
            server,
            "/api2/json/admin/datastore/scratch/groups",
            r#"{"data":[]}"#.to_owned(),
        )
        .await;
    }

    async fn mock_tasks(server: &MockServer, body: &str) {
        Mock::given(method("GET"))
            .and(path("/api2/json/nodes/localhost/tasks"))
            .and(query_param("errors", "1"))
            .and(query_param("since", (NOW - 86_400).to_string()))
            .and(query_param("limit", "50"))
            .and(header("Authorization", TOKEN))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json"),
            )
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn lists_datastores_and_groups_with_usage_and_age() {
        let (server, p) = setup(true, "").await;
        mock_inventory(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "datastore/main",
                "datastore/offsite",
                "datastore/scratch",
                "group/main/ct/101",
                "group/main/vm/99",
                "group/main/vm/100",
                "group/offsite/host/nas"
            ],
            "numeric ids sort by value"
        );

        let main = &items[0];
        assert_eq!(main.title, "main");
        assert_eq!(main.subtitle.as_deref(), Some("71 % · 270,1 GiB frei"));
        assert!(main.badges.is_empty());
        let actions: Vec<_> = main.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(actions, ["open", "copy-id"]);
        assert!(
            matches!(&main.actions[0].kind, ActionKind::Open { target } if target == &format!("{}/#DataStore-main", server.uri()))
        );
        assert!(matches!(&main.actions[1].kind, ActionKind::Copy { text } if text == "main"));
        assert!(
            matches!(&main.preview, Some(Preview::Table(rows)) if rows.contains(&("Backup-Gruppen".to_owned(), "3".to_owned())))
        );
        assert_eq!(items[1].badges[0].text, "fast voll");
        assert_eq!(items[2].badges[0].text, "Fehler");
        assert_eq!(items[2].subtitle.as_deref(), Some("Datastore"));

        let web = items.iter().find(|i| i.id == "group/main/vm/100").unwrap();
        assert_eq!(web.title, "vm/100 (web)");
        assert_eq!(
            web.subtitle.as_deref(),
            Some("letztes Backup vor 5 h · 34 Snapshots · main")
        );
        assert!(web.badges.is_empty(), "5 h is within the default 26 h");
        assert!(
            web.keywords.contains(&"100".to_owned()) && web.keywords.contains(&"web".to_owned())
        );
        assert!(matches!(&web.actions[1].kind, ActionKind::Copy { text } if text == "vm/100"));

        let ct = items.iter().find(|i| i.id == "group/main/ct/101").unwrap();
        assert_eq!(ct.title, "ct/101");
        assert_eq!(ct.badges[0].text, "überfällig");
        assert_eq!(ct.badges[0].tone, Tone::Warning);
        assert_eq!(
            ct.subtitle.as_deref(),
            Some("letztes Backup vor 3 T · 7 Snapshots · main")
        );

        assert_eq!(p.info().keyword.as_deref(), Some("pbs"));
        assert!(p.info().remote);
        // Cached: a second search does not ask again (2 lists + 3 datastores' groups).
        let _ = p.search(&q("web")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 5);
        // Nothing to run: PBS has no actions of its own.
        assert!(
            p.execute("group/main/vm/100", "prune", &serde_json::json!({}))
                .await
                .is_err()
        );
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn only_configured_datastores_are_asked() {
        let (server, p) = setup(false, "datastores = [\"offsite\", \"gone\"]\n").await;
        mock_inventory(&server).await;
        mock_tasks(&server, r#"{"data":[]}"#).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["datastore/offsite", "group/offsite/host/nas"]);
        assert_eq!(items[0].subtitle.as_deref(), Some("95% · 50 B free"));
        assert_eq!(
            items[1].subtitle.as_deref(),
            Some("last backup 1 h ago · 2 snapshots · offsite")
        );
        let asked: Vec<String> = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|r| r.url.path().to_owned())
            .collect();
        assert!(
            !asked
                .iter()
                .any(|p| p.contains("/main/") || p.contains("/scratch/")),
            "{asked:?}"
        );

        // A configured datastore the server does not know is reported, not hidden.
        let checks = p.0.poll().await.unwrap();
        let gone = checks.iter().find(|c| c.id == "datastore/gone").unwrap();
        assert_eq!(gone.health, Health::Unknown);
        assert_eq!(gone.detail.as_deref(), Some("not found or not permitted"));
        assert!(checks.iter().all(|c| !c.id.contains("main")));
    }

    #[tokio::test]
    async fn status_reports_usage_overdue_groups_and_failed_tasks() {
        let (server, p) = setup(false, "").await;
        mock_inventory(&server).await;
        mock_tasks(
            &server,
            &format!(
                r#"{{"data":[
                    {{"upid":"UPID:pbs:1","worker_type":"backup","worker_id":"main:vm/100","starttime":{},"status":"connection reset"}},
                    {{"upid":"UPID:pbs:2","worker_type":"backup","worker_id":"main:ct/101","starttime":{},"status":"unexpected EOF"}},
                    {{"upid":"UPID:pbs:3","worker_type":"verify","worker_id":"main","starttime":{},"status":"verification failed"}},
                    {{"upid":"UPID:pbs:4","worker_type":"garbage_collection","starttime":{},"status":"WARNINGS: 1"}},
                    {{"upid":"UPID:pbs:5","worker_type":"backup","starttime":{}}},
                    {{"upid":"UPID:pbs:6","worker_type":"prune","starttime":{},"status":"too old"}}
                ]}}"#,
                NOW - 3600,
                NOW - 7200,
                NOW - 600,
                NOW - 60,
                NOW - 30,
                NOW - 2 * 86_400
            ),
        )
        .await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();

        let main = by_id("datastore/main");
        assert_eq!(main.health, Health::Ok);
        assert_eq!(main.detail.as_deref(), Some("71% used · 270.1 GiB free"));
        assert_eq!(by_id("datastore/offsite").health, Health::Degraded);
        let scratch = by_id("datastore/scratch");
        assert_eq!(scratch.health, Health::Unknown, "maintenance is chosen");
        assert_eq!(
            scratch.detail.as_deref(),
            Some("datastore is in maintenance mode")
        );

        // Only the overdue group has a check of its own, plus the summary.
        let groups: Vec<_> = checks
            .iter()
            .filter(|c| c.id.starts_with("group/"))
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(groups, ["group/main/ct/101"]);
        let ct = by_id("group/main/ct/101");
        assert_eq!(ct.health, Health::Degraded);
        assert_eq!(ct.title, "ct/101 (main)");
        assert_eq!(ct.detail.as_deref(), Some("last backup 3 d ago"));
        let backups = by_id("backups");
        assert_eq!(backups.health, Health::Degraded);
        assert_eq!(backups.detail.as_deref(), Some("1 of 4 groups overdue"));

        let tasks = by_id("tasks");
        assert_eq!(tasks.health, Health::Degraded);
        assert_eq!(
            tasks.detail.as_deref(),
            Some("3 failed: backup (2), verify"),
            "warnings, running and older tasks are left out"
        );
        assert_eq!(tasks.title, "Tasks");
        assert_eq!(checks.len(), 3 + 1 + 1 + 1);
    }

    #[tokio::test]
    async fn status_is_ok_when_everything_is_recent() {
        let (server, p) = setup(
            true,
            "datastores = [\"offsite\"]\nmax_backup_age = \"2h\"\n",
        )
        .await;
        mock_inventory(&server).await;
        mock_tasks(&server, r#"{"data":[]}"#).await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        assert_eq!(by_id("backups").health, Health::Ok);
        assert_eq!(by_id("backups").detail.as_deref(), Some("1 Gruppe aktuell"));
        assert_eq!(by_id("tasks").health, Health::Ok);
        assert_eq!(by_id("tasks").title, "Aufgaben");
        assert_eq!(
            by_id("tasks").detail.as_deref(),
            Some("keine Fehler in 24 h")
        );
        // A stricter limit makes the same group overdue.
        let (server, p) = setup(
            true,
            "datastores = [\"offsite\"]\nmax_backup_age = \"1h\"\n",
        )
        .await;
        let late = format!(
            r#"{{"data":[{{"backup-type":"host","backup-id":"nas","last-backup":{},"backup-count":2}}]}}"#,
            NOW - 3601
        );
        get(&server, "/api2/json/admin/datastore", DATASTORES.to_owned()).await;
        get(
            &server,
            "/api2/json/status/datastore-usage",
            USAGE.to_owned(),
        )
        .await;
        get(&server, "/api2/json/admin/datastore/offsite/groups", late).await;
        mock_tasks(&server, r#"{"data":[]}"#).await;
        let checks = p.0.poll().await.unwrap();
        let nas = checks
            .iter()
            .find(|c| c.id == "group/offsite/host/nas")
            .unwrap();
        assert_eq!(nas.health, Health::Degraded);
        assert_eq!(nas.detail.as_deref(), Some("letztes Backup vor 1 h"));
    }

    #[tokio::test]
    async fn a_failing_task_list_does_not_hide_the_datastores() {
        let (server, p) = setup(false, "datastores = [\"offsite\"]\n").await;
        mock_inventory(&server).await;
        Mock::given(method("GET"))
            .and(path("/api2/json/nodes/localhost/tasks"))
            .respond_with(ResponseTemplate::new(500).set_body_string("task log unreadable"))
            .mount(&server)
            .await;
        let checks = p.0.poll().await.unwrap();
        let tasks = checks.iter().find(|c| c.id == "tasks").unwrap();
        assert_eq!(tasks.health, Health::Unknown);
        assert!(
            tasks
                .detail
                .as_deref()
                .unwrap()
                .contains("task log unreadable"),
            "{:?}",
            tasks.detail
        );
        assert!(checks.iter().any(|c| c.id == "datastore/offsite"));
    }

    #[tokio::test]
    async fn an_unreadable_datastore_keeps_its_error_and_the_others_work() {
        let (server, p) = setup(false, "").await;
        get(&server, "/api2/json/admin/datastore", DATASTORES.to_owned()).await;
        // Usage is fine for every datastore, but the groups of "offsite" cannot be read.
        get(
            &server,
            "/api2/json/status/datastore-usage",
            r#"{"data":[{"store":"main","total":1000,"used":100,"avail":900},{"store":"offsite","total":1000,"used":100},{"store":"scratch","total":1000,"used":100}]}"#.to_owned(),
        )
        .await;
        get(
            &server,
            "/api2/json/admin/datastore/main/groups",
            groups_main(),
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/api2/json/admin/datastore/offsite/groups"))
            .respond_with(ResponseTemplate::new(400).set_body_raw(
                r#"{"data":null,"message":"datastore 'offsite' is not mounted"}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api2/json/admin/datastore/scratch/groups"))
            .respond_with(ResponseTemplate::new(403).set_body_string("permission check failed"))
            .mount(&server)
            .await;
        mock_tasks(&server, r#"{"data":[]}"#).await;

        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        assert_eq!(by_id("datastore/main").health, Health::Ok);
        let offsite = by_id("datastore/offsite");
        assert_eq!(offsite.health, Health::Unknown, "not mounted on purpose");
        assert!(
            offsite.detail.as_deref().unwrap().contains("not mounted"),
            "{:?}",
            offsite.detail
        );
        assert_eq!(
            by_id("datastore/scratch").health,
            Health::Unknown,
            "no right on this store"
        );
        // The groups of "main" are still checked.
        assert_eq!(
            by_id("backups").detail.as_deref(),
            Some("1 of 3 groups overdue")
        );

        let items = p.search(&q("")).await.unwrap();
        assert!(items.iter().any(|i| i.id == "group/main/vm/100"));
        let offsite = items.iter().find(|i| i.id == "datastore/offsite").unwrap();
        assert_eq!(offsite.badges[0].text, "error");
    }

    #[tokio::test]
    async fn rejected_tokens_are_reported_without_the_secret() {
        let (server, p) = setup(false, "").await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401).set_body_string("invalid token pbs-secret-42"))
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(!e.message.contains("pbs-secret-42"), "{}", e.message);
        let e = p.0.poll().await.unwrap_err();
        assert!(!e.message.contains("pbs-secret-42"), "{}", e.message);
    }

    #[tokio::test]
    async fn echoed_secrets_are_removed_from_errors() {
        let (server, p) = setup(false, "").await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403).set_body_raw(
                r#"{"message":"token pbs-secret-42 lacks Datastore.Audit"}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(!e.message.contains("pbs-secret-42"), "{}", e.message);
        assert!(e.message.contains("Datastore.Audit"), "{}", e.message);
    }

    #[test]
    fn ages() {
        assert_eq!(age_text(30, true), "1 min");
        assert_eq!(age_text(1500, false), "25 min");
        assert_eq!(age_text(5 * 3600 + 59, true), "5 h");
        assert_eq!(age_text(47 * 3600, false), "47 h");
        assert_eq!(age_text(3 * 86_400, true), "3 T");
        assert_eq!(ago(3 * 86_400, false), "3 d ago");
        assert_eq!(last_backup(None, true), "kein Backup");
        assert_eq!(snapshots(1, false), "1 Snapshot");
        assert!(
            system_clock() > 1_700_000_000,
            "the wall clock is in seconds"
        );
    }

    #[test]
    fn build_registers_enabled_servers_as_provider_and_status_source() {
        let l = scry_config::load_str(
            "[[integrations.pbs]]\nname = \"backup\"\nurl = \"https://pbs.example.internal:8007\"\ntoken_id = \"scry@pbs!launcher\"\ntoken_secret = \"credman:scry/pbs\"\n\
             [[integrations.pbs]]\nname = \"old\"\nenabled = false\nurl = \"https://pbs2.example.internal:8007\"\ntoken_id = \"scry@pbs!launcher\"\ntoken_secret = \"credman:scry/pbs2\"\n",
        );
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let built = crate::build(&l.config.integrations, &ctx, None);
        let ids: Vec<_> = built.providers.iter().map(|p| p.info().id).collect();
        assert_eq!(ids, ["pbs.backup"]);
        assert_eq!(built.sources.len(), 1);
        assert_eq!(built.sources[0].id(), "pbs.backup");
        assert_eq!(built.sources[0].name(), "Proxmox Backup backup");
        assert_eq!(built.sources[0].interval(), KIND.poll);
        assert!(built.failed.is_empty());
    }

    /// The groups of a datastore that keeps failing (500) are carried, stale in the search and
    /// still judged, only until ten cache times after their last real answer (300 s), however
    /// often they are carried; the datastore itself is down all along.
    #[tokio::test]
    async fn the_groups_of_a_failing_datastore_are_carried_for_their_time_limit() {
        let (server, p) = setup(false, "").await;
        mock_inventory(&server).await;
        mock_tasks(&server, r#"{"data":[]}"#).await;
        p.0.poll().await.unwrap();
        server.reset().await;
        get(&server, "/api2/json/admin/datastore", DATASTORES.to_owned()).await;
        get(
            &server,
            "/api2/json/status/datastore-usage",
            USAGE.to_owned(),
        )
        .await;
        get(
            &server,
            "/api2/json/admin/datastore/main/groups",
            groups_main(),
        )
        .await;
        get(
            &server,
            "/api2/json/admin/datastore/scratch/groups",
            r#"{"data":[]}"#.to_owned(),
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/api2/json/admin/datastore/offsite/groups"))
            .respond_with(ResponseTemplate::new(500).set_body_string("busy"))
            .mount(&server)
            .await;
        mock_tasks(&server, r#"{"data":[]}"#).await;
        let stale = |i: &Item| i.badges.iter().any(|b| b.text == "stale");
        for (step, carried) in [(1, true), (2, true), (3, false)] {
            tokio::time::pause();
            tokio::time::advance(Duration::from_secs(120)).await;
            tokio::time::resume();
            let checks = p.0.poll().await.unwrap();
            let offsite = checks.iter().find(|c| c.id == "datastore/offsite").unwrap();
            assert_eq!(offsite.health, Health::Down, "{step}");
            let items = p.search(&q("")).await.unwrap();
            let group = items.iter().find(|i| i.id == "group/offsite/host/nas");
            assert_eq!(group.is_some(), carried, "{step}: {items:#?}");
            assert!(group.is_none_or(stale), "{step}");
            let main = items.iter().find(|i| i.id == "group/main/vm/100").unwrap();
            assert!(!stale(main), "{step}: the other datastores are current");
        }
    }
}
