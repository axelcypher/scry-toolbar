//! Synology DSM: shared folders and volumes of a NAS, through the Web API
//! (`/webapi/entry.cgi`).
//!
//! Scry signs in with `SYNO.API.Auth` (account and password, `format=sid`) and keeps the session
//! id for further requests; when DSM reports it expired (codes 106, 107, 119), Scry signs in
//! again once. The sign-in goes to `entry.cgi` and, where that path does not offer it (DSM 6),
//! to `auth.cgi`. A password DSM rejects (wrong, disabled account, blocked address, expired) is
//! not sent again on every search and poll: Scry waits a minute, then longer each time up to 30
//! minutes, or until the password changes (see [`SignInGuard`]); DSM's "Auto Block" would
//! otherwise lock the computer out. Every request is a `POST` with a form body, so neither the
//! password nor the session id ever appears in an address; both are removed from every error.
//! The session is not closed explicitly: DSM ends it after its idle time.
//! Shares come from File Station (`SYNO.FileStation.List`, `list_share`), volumes and disks from
//! the Storage Manager (`SYNO.Storage.CGI.Storage`, `load_info`, administrators only). Results
//! open File Station at a share or the Storage Manager; nothing on the NAS is changed.
//! Status: every volume (crashed is down; degraded, repairing or nearly full is degraded) and
//! every disk (failing or crashed is down, a warning is degraded). A part that cannot be read
//! once (shares or storage) keeps what it held last time and is a check of its own.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use scry_config::integrations::SynologyConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderErrorKind,
    ProviderInfo, Query, Risk, Tone,
};
use scry_net::{Http, header};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use url::form_urlencoded;

use crate::common::{self, AnsweredParts, Cache, Credential, Ctx, Kind, SignInGuard, present};

pub const KIND: Kind = Kind {
    key: "synology",
    label: "Synology",
    keyword: "nas",
    icon: "drive",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(60),
    inventory_ttl: Duration::from_secs(60),
    actions: false,
};

/// The entry point of the Web API (DSM 6.2 and 7).
const ENTRY: &str = "webapi/entry.cgi";
/// Where DSM 6 offers the sign-in (`SYNO.API.Auth`).
const AUTH_LEGACY: &str = "webapi/auth.cgi";
/// DSM error codes 102–104: the API, method or version does not exist at this path.
const API_MISSING_FIRST: i64 = 102;
const API_MISSING_LAST: i64 = 104;
/// Volume use from which a volume counts as degraded.
const VOLUME_WARN: f64 = 0.9;

/// DSM error codes that mean the session is gone.
const SESSION_GONE: &[i64] = &[106, 107, 119];
/// DSM error code: the account may not use this API.
const NO_PERMISSION: i64 = 105;

/// Applications of DSM opened by results (the `launchApp` parameter of the web interface).
mod app {
    pub const FILE_STATION: &str = "SYNO.SDS.App.FileStation3.Instance";
    pub const STORAGE_MANAGER: &str = "SYNO.SDS.StorageManager.Instance";
}

/// The answer of every Web API call.
#[derive(Debug, Deserialize)]
struct Envelope<T> {
    #[serde(default)]
    success: bool,
    data: Option<T>,
    error: Option<ApiError>,
}

#[derive(Debug, Deserialize)]
struct ApiError {
    #[serde(default)]
    code: i64,
}

#[derive(Debug, Deserialize)]
struct Login {
    sid: String,
}

/// A number DSM sends as a number or as a string.
fn number(v: Option<&Value>) -> Option<u64> {
    match v? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ShareList {
    shares: Vec<RawShare>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawShare {
    name: String,
    /// `/photo`.
    path: String,
    additional: Option<ShareAdditional>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ShareAdditional {
    /// `/volume1/photo`.
    real_path: Option<String>,
    volume_status: Option<VolumeStatus>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct VolumeStatus {
    freespace: Option<Value>,
    totalspace: Option<Value>,
    readonly: Option<bool>,
}

/// A shared folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    pub name: String,
    /// The path in File Station (`/photo`).
    pub path: String,
    /// Where it lives (`/volume1/photo`).
    pub real_path: Option<String>,
    pub free: Option<u64>,
    pub total: Option<u64>,
    pub readonly: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct StorageInfo {
    volumes: Vec<RawVolume>,
    disks: Vec<RawDisk>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawVolume {
    /// `volume_1`.
    id: String,
    /// `/volume1`.
    vol_path: Option<String>,
    description: Option<String>,
    /// `normal`, `degraded`, `crashed`, `repairing`, …
    status: Option<String>,
    fs_type: Option<String>,
    size: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawDisk {
    /// `sata1`.
    id: String,
    /// `Drive 1`.
    name: Option<String>,
    #[serde(rename = "longName")]
    long_name: Option<String>,
    model: Option<String>,
    /// `normal`, `warning`, `crashed`, `failing`, `not_use`, …
    status: Option<String>,
    smart_status: Option<String>,
    temp: Option<i64>,
}

/// A volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub id: String,
    /// "Volume 1", or its description.
    pub name: String,
    pub path: Option<String>,
    pub status: String,
    pub fs_type: Option<String>,
    pub used: Option<u64>,
    pub total: Option<u64>,
}

impl Volume {
    fn share(&self) -> Option<f64> {
        let (used, total) = (self.used?, self.total?);
        #[allow(clippy::cast_precision_loss)]
        (total > 0).then(|| used as f64 / total as f64)
    }

    /// Crashed is down; degraded, repairing or nearly full is degraded.
    pub fn health(&self) -> Health {
        match self.status.as_str() {
            "crashed" | "deleting" | "missing" => Health::Down,
            "degraded" | "repairing" | "attention" | "warning" | "read_only" => Health::Degraded,
            "normal" | "background_scrubbing" | "data_scrubbing" | "expanding" | "migrating" => {
                if self.share().is_some_and(|s| s >= VOLUME_WARN) {
                    Health::Degraded
                } else {
                    Health::Ok
                }
            }
            _ => Health::Unknown,
        }
    }
}

/// A disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub id: String,
    pub name: String,
    pub model: Option<String>,
    pub status: String,
    pub smart: Option<String>,
    pub temp: Option<i64>,
}

impl Disk {
    /// The worse of the disk state and its S.M.A.R.T. state.
    pub fn health(&self) -> Health {
        let of = |s: &str| match s {
            "normal" | "initialized" | "not_initialized" | "not_use" | "" => Health::Ok,
            "warning" | "abnormal" => Health::Degraded,
            "crashed" | "failing" | "broken" => Health::Down,
            _ => Health::Unknown,
        };
        of(&self.status).worst(self.smart.as_deref().map_or(Health::Ok, of))
    }
}

/// Shares, volumes and disks. Volumes and disks are `None` when the account may not read them
/// (or they could not be read and nothing recent is known from before).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inventory {
    pub shares: Vec<Share>,
    pub storage: Option<(Vec<Volume>, Vec<Disk>)>,
    /// Parts that could not be read this time (`shares`, `storage`), with the reason.
    pub failed: Vec<(&'static str, String)>,
    /// When each part last answered, and which ones are taken over.
    pub parts: AnsweredParts,
}

impl Inventory {
    /// Takes the parts that could not be read from `previous` while their last real answer is
    /// younger than `limit`: a part that fails once does not make its volumes, disks and their
    /// problems vanish.
    fn carry_over(&mut self, previous: &Inventory, limit: Duration) {
        for (part, _) in &self.failed {
            if !self.parts.carry(&previous.parts, part, limit) {
                continue;
            }
            match *part {
                "shares" => self.shares = previous.shares.clone(),
                "storage" => self.storage = previous.storage.clone(),
                _ => {}
            }
        }
    }

    fn storage_failed(&self) -> bool {
        self.failed.iter().any(|(p, _)| *p == "storage")
    }
}

/// Whether DSM refused an API to the account (error 105), as opposed to any other failure.
fn denied(e: &ProviderError) -> bool {
    e.kind == ProviderErrorKind::Unauthorized && e.code.as_deref() == Some("forbidden")
}

/// A Synology NAS: search provider and status source.
pub struct Synology {
    cfg: SynologyConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Inventory>,
    /// The session id of the current sign-in.
    session: tokio::sync::Mutex<Option<SecretString>>,
    /// A password DSM rejected: not sent again on every search and poll.
    guard: SignInGuard,
    /// Sign in through `auth.cgi` (DSM 6, whose `entry.cgi` may not offer `SYNO.API.Auth`).
    legacy_auth: AtomicBool,
}

impl std::fmt::Debug for Synology {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Synology")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

/// Why a call failed: the session is gone, or anything else.
enum CallError {
    Session,
    Other(ProviderError),
}

impl From<ProviderError> for CallError {
    fn from(e: ProviderError) -> Self {
        Self::Other(e)
    }
}

impl From<scry_net::NetError> for CallError {
    fn from(e: scry_net::NetError) -> Self {
        Self::Other(e.into())
    }
}

/// How a sign-in at one path ended.
enum SignIn {
    Ok(SecretString),
    /// DSM answered with this error code.
    Refused(i64),
    /// This path does not offer `SYNO.API.Auth` (HTTP 404).
    Missing,
}

impl Synology {
    pub fn new(cfg: SynologyConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            session: tokio::sync::Mutex::new(None),
            guard: SignInGuard::new(Credential::Password),
            legacy_auth: AtomicBool::new(false),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// `POST <path>` with the form `params` and decodes the envelope.
    async fn post<T: DeserializeOwned>(
        &self,
        http: &Http,
        path: &str,
        params: &[(&str, &str)],
    ) -> Result<Envelope<T>, scry_net::NetError> {
        let req = http
            .post(path)?
            .header(header::ACCEPT, "application/json")
            .form(params);
        http.json(req).await
    }

    /// One sign-in at `path`.
    async fn sign_in_at(
        &self,
        http: &Http,
        path: &str,
        username: &str,
        password: &SecretString,
    ) -> Result<SignIn, ProviderError> {
        let answer = self
            .post::<Login>(
                http,
                path,
                &[
                    ("api", "SYNO.API.Auth"),
                    ("version", "6"),
                    ("method", "login"),
                    ("account", username),
                    ("passwd", password.expose()),
                    ("session", "Scry"),
                    ("format", "sid"),
                ],
            )
            .await;
        let env = match answer {
            Ok(env) => env,
            Err(e) if e.http_status() == Some(404) => return Ok(SignIn::Missing),
            Err(e) => return Err(e.into()),
        };
        Ok(match (env.success, env.data) {
            (true, Some(Login { sid })) if !sid.is_empty() => SignIn::Ok(SecretString::new(sid)),
            _ => SignIn::Refused(env.error.map_or(0, |e| e.code)),
        })
    }

    /// Signs in and returns the new session id. A password DSM rejected is not sent again
    /// before the wait of [`SignInGuard`] is over (DSM's "Auto Block" would lock out the
    /// computer); until then the remembered error is returned without asking DSM.
    async fn login(&self, http: &Http) -> Result<SecretString, ProviderError> {
        let username = self
            .ctx
            .credential_text(&self.cfg, "username", self.cfg.username.as_deref())
            .await?;
        let password = self
            .ctx
            .credential(&self.cfg, "password", self.cfg.password.as_ref())
            .await?;
        self.http.set_secret("synology-password", password.expose());
        self.guard.check(&password, &self.ctx)?;
        let legacy = self.legacy_auth.load(Ordering::Relaxed);
        let paths = if legacy {
            [AUTH_LEGACY, ENTRY]
        } else {
            [ENTRY, AUTH_LEGACY]
        };
        let mut outcome = SignIn::Missing;
        for (i, path) in paths.into_iter().enumerate() {
            outcome = self.sign_in_at(http, path, &username, &password).await?;
            match outcome {
                // This path has no sign-in (DSM 6 at `entry.cgi`, or DSM 7 without
                // `auth.cgi`): the other one is tried.
                SignIn::Missing | SignIn::Refused(API_MISSING_FIRST..=API_MISSING_LAST) => {}
                _ => {
                    if i == 1 {
                        self.legacy_auth
                            .store(path == AUTH_LEGACY, Ordering::Relaxed);
                    }
                    break;
                }
            }
        }
        match outcome {
            SignIn::Ok(sid) => {
                self.http.set_secret("synology-sid", sid.expose());
                self.guard.accepted();
                Ok(sid)
            }
            SignIn::Refused(code) => {
                let e = login_error(code);
                if !(API_MISSING_FIRST..=API_MISSING_LAST).contains(&code) {
                    // DSM counted it as a failed sign-in.
                    self.guard.rejected(&password, &e);
                }
                Err(e)
            }
            SignIn::Missing => Err(ProviderError::failed(format!(
                "{}: DSM offers no sign-in (SYNO.API.Auth) at webapi/entry.cgi or webapi/auth.cgi",
                self.http.service()
            ))),
        }
    }

    /// One API call with the current session; `Session` when DSM no longer knows it.
    async fn call_once<T: DeserializeOwned>(
        &self,
        http: &Http,
        sid: &SecretString,
        api: &str,
        version: &str,
        method: &str,
        extra: &[(&str, &str)],
    ) -> Result<T, CallError> {
        let mut params = vec![
            ("api", api),
            ("version", version),
            ("method", method),
            ("_sid", sid.expose()),
        ];
        params.extend_from_slice(extra);
        let env: Envelope<T> = self.post(http, ENTRY, &params).await?;
        match (env.success, env.data, env.error) {
            (true, Some(data), _) => Ok(data),
            (_, _, Some(e)) if SESSION_GONE.contains(&e.code) => Err(CallError::Session),
            (_, _, Some(e)) if e.code == NO_PERMISSION => Err(CallError::Other(
                ProviderError::new(
                    ProviderErrorKind::Unauthorized,
                    format!(
                        "{}: the account may not use {api} (DSM error 105)",
                        self.http.service()
                    ),
                )
                .with_code("forbidden"),
            )),
            (_, _, e) => Err(CallError::Other(ProviderError::failed(format!(
                "{}: {api} failed (DSM error {})",
                self.http.service(),
                e.map_or(0, |e| e.code)
            )))),
        }
    }

    /// An API call; signs in first if needed, and once more if the session expired.
    async fn call<T: DeserializeOwned>(
        &self,
        http: &Http,
        api: &str,
        version: &str,
        method: &str,
        extra: &[(&str, &str)],
    ) -> Result<T, ProviderError> {
        let mut session = self.session.lock().await;
        for attempt in 0..2 {
            let sid = match session.as_ref() {
                Some(sid) => sid.clone(),
                None => {
                    let sid = self.login(http).await?;
                    *session = Some(sid.clone());
                    sid
                }
            };
            match self
                .call_once(http, &sid, api, version, method, extra)
                .await
            {
                Ok(v) => return Ok(v),
                Err(CallError::Session) if attempt == 0 => {
                    tracing::debug!(service = %self.http.service(), "DSM session expired; signing in again");
                    *session = None;
                }
                Err(CallError::Session) => {
                    *session = None;
                    break;
                }
                Err(CallError::Other(e)) => return Err(e),
            }
        }
        Err(ProviderError::new(
            ProviderErrorKind::Unauthorized,
            format!(
                "{}: DSM ended the session again right after signing in",
                self.http.service()
            ),
        ))
    }

    async fn shares(&self, http: &Http) -> Result<Vec<Share>, ProviderError> {
        let list: ShareList = self
            .call(
                http,
                "SYNO.FileStation.List",
                "2",
                "list_share",
                &[("additional", r#"["real_path","volume_status"]"#)],
            )
            .await?;
        Ok(list
            .shares
            .into_iter()
            .filter(|s| !s.name.trim().is_empty())
            .map(|s| {
                let add = s.additional.unwrap_or_default();
                let vs = add.volume_status.unwrap_or_default();
                Share {
                    path: if s.path.trim().is_empty() {
                        format!("/{}", s.name)
                    } else {
                        s.path
                    },
                    name: s.name,
                    real_path: add.real_path.filter(|p| !p.trim().is_empty()),
                    free: number(vs.freespace.as_ref()),
                    total: number(vs.totalspace.as_ref()),
                    readonly: vs.readonly.unwrap_or(false),
                }
            })
            .collect())
    }

    async fn storage(&self, http: &Http) -> Result<(Vec<Volume>, Vec<Disk>), ProviderError> {
        let info: StorageInfo = self
            .call(http, "SYNO.Storage.CGI.Storage", "1", "load_info", &[])
            .await?;
        let volumes = info
            .volumes
            .into_iter()
            .filter(|v| !v.id.is_empty())
            .map(|v| {
                let size = v.size.as_ref();
                let name = present(v.description.as_deref())
                    .map(str::to_owned)
                    .or_else(|| {
                        present(v.vol_path.as_deref()).map(|p| {
                            let n = p.trim_start_matches("/volume");
                            format!("Volume {n}")
                        })
                    })
                    .unwrap_or_else(|| v.id.clone());
                Volume {
                    name,
                    path: v.vol_path.filter(|p| !p.trim().is_empty()),
                    status: present(v.status.as_deref())
                        .unwrap_or("unknown")
                        .to_ascii_lowercase(),
                    fs_type: v.fs_type.filter(|f| !f.trim().is_empty()),
                    used: number(size.and_then(|s| s.get("used"))),
                    total: number(size.and_then(|s| s.get("total"))),
                    id: v.id,
                }
            })
            .collect();
        let disks = info
            .disks
            .into_iter()
            .filter(|d| !d.id.is_empty())
            .map(|d| Disk {
                name: present(d.long_name.as_deref())
                    .or(present(d.name.as_deref()))
                    .unwrap_or(&d.id)
                    .to_owned(),
                model: d
                    .model
                    .map(|m| m.trim().to_owned())
                    .filter(|m| !m.is_empty()),
                status: present(d.status.as_deref())
                    .unwrap_or("")
                    .to_ascii_lowercase(),
                smart: present(d.smart_status.as_deref()).map(str::to_ascii_lowercase),
                temp: d.temp,
                id: d.id,
            })
            .collect();
        Ok((volumes, disks))
    }

    /// Shares, volumes and disks (cached). The storage needs an administrator; without one the
    /// shares are still listed.
    pub async fn inventory(&self) -> Result<Arc<Inventory>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    /// Shares and storage, one after the other (they share the session, and the first one
    /// signs in). A part DSM refuses to the account (error 105) is left out for good; a part
    /// that fails otherwise keeps what it held last time and is noted in
    /// [`Inventory::failed`]. Only when no part can be read is the fetch an error.
    async fn fetch(&self, http: &Http) -> Result<Inventory, ProviderError> {
        let mut failed: Vec<(&'static str, ProviderError)> = Vec::new();
        let mut parts = AnsweredParts::default();
        let shares = match self.shares(http).await {
            Ok(s) => {
                parts.answered("shares");
                Some(s)
            }
            Err(e) if denied(&e) => None,
            Err(e) => {
                // Without a session the sign-in itself failed: the storage would only fail
                // the same way (and the password must not be sent twice).
                if self.session.lock().await.is_none() {
                    return Err(e);
                }
                failed.push(("shares", e));
                None
            }
        };
        let storage = match self.storage(http).await {
            Ok(s) => {
                parts.answered("storage");
                Some(s)
            }
            Err(e) if denied(&e) => None,
            Err(e) => {
                failed.push(("storage", e));
                None
            }
        };
        let readable = shares.is_some() || storage.is_some();
        if !readable {
            if let Some((_, e)) = failed.into_iter().next() {
                return Err(e);
            }
            return Err(ProviderError::new(
                ProviderErrorKind::Unauthorized,
                format!(
                    "{}: the account may use neither File Station nor the Storage Manager",
                    self.http.service()
                ),
            ));
        }
        for (part, e) in &failed {
            tracing::debug!(part, error = %e, "DSM part not readable; the last answer is kept");
        }
        let mut inv = Inventory {
            shares: shares.unwrap_or_default(),
            storage,
            failed: failed.into_iter().map(|(p, e)| (p, e.message)).collect(),
            parts,
        };
        if let Some(previous) = self.cache.last() {
            inv.carry_over(&previous, self.cache.max_age());
        }
        Ok(inv)
    }

    /// DSM with an application open (`?launchApp=…&launchParam=…`).
    fn app_url(&self, app: &str, param: Option<&str>) -> String {
        let mut url = self.cfg.url.as_url().clone();
        url.set_fragment(None);
        {
            let mut q = url.query_pairs_mut();
            q.clear().append_pair("launchApp", app);
            if let Some(p) = param {
                q.append_pair("launchParam", p);
            }
        }
        url.to_string()
    }

    /// File Station at a folder: `launchParam=openfile=<path, percent-encoded>`.
    fn file_station_url(&self, path: &str) -> String {
        let folder = if path.ends_with('/') {
            path.to_owned()
        } else {
            format!("{path}/")
        };
        let encoded: String = form_urlencoded::byte_serialize(folder.as_bytes()).collect();
        self.app_url(app::FILE_STATION, Some(&format!("openfile={encoded}")))
    }

    /// `\\<host>\<share>` for the Explorer.
    fn unc(&self, share: &str) -> Option<String> {
        let host = self.cfg.url.as_url().host_str()?;
        Some(format!("\\\\{host}\\{share}"))
    }

    fn share_item(&self, s: &Share) -> Item {
        let ctx = &self.ctx;
        let de = ctx.german;
        let mut parts = vec![ctx.tr("Freigabe", "Share").to_owned()];
        parts.extend(s.real_path.clone());
        if let Some(free) = s.free {
            parts.push(format!(
                "{} {}",
                common::bytes(free, de),
                ctx.tr("frei", "free")
            ));
        }
        let mut item = Item::new(format!("share/{}", s.name), s.name.clone())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("folder".to_owned()))
            .action(Action::new(
                "open",
                ctx.tr("In File Station öffnen", "Open in File Station"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.file_station_url(&s.path),
                },
            ))
            .action(Action::new(
                "open-dsm",
                ctx.tr("DSM öffnen", "Open DSM"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.cfg.url.to_string(),
                },
            ));
        if s.readonly {
            item = item.badge(Badge::new(
                ctx.tr("schreibgeschützt", "read-only"),
                Tone::Neutral,
            ));
        }
        if let Some(unc) = self.unc(&s.name) {
            item = item.action(Action::copy(
                "copy-unc",
                ctx.tr("Netzwerkpfad kopieren", "Copy network path"),
                unc,
            ));
        }
        if let Some(p) = &s.real_path {
            item = item.keyword(p.clone());
        }
        let mut rows = vec![(ctx.tr("Pfad", "Path").to_owned(), s.path.clone())];
        if let Some(p) = &s.real_path {
            rows.push((ctx.tr("Ort", "Location").to_owned(), p.clone()));
        }
        if let (Some(free), Some(total)) = (s.free, s.total) {
            rows.push((
                ctx.tr("Frei", "Free").to_owned(),
                format!("{} / {}", common::bytes(free, de), common::bytes(total, de)),
            ));
        }
        item.preview(Preview::Table(rows))
    }

    fn volume_item(&self, v: &Volume) -> Item {
        let ctx = &self.ctx;
        let de = ctx.german;
        let mut parts = vec!["Volume".to_owned()];
        parts.extend(v.fs_type.clone());
        if let Some(share) = v.share() {
            parts.push(format!(
                "{} {}",
                common::percent(share, de),
                ctx.tr("belegt", "used")
            ));
        }
        let tone = match v.health() {
            Health::Ok => Tone::Ok,
            Health::Degraded => Tone::Warning,
            Health::Down => Tone::Error,
            Health::Unknown => Tone::Neutral,
        };
        let mut item = Item::new(format!("volume/{}", v.id), v.name.clone())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("database".to_owned()))
            .badge(Badge::new(self.volume_state(v), tone))
            .action(Action::new(
                "open",
                ctx.tr("Im Speicher-Manager öffnen", "Open in Storage Manager"),
                Risk::Safe,
                ActionKind::Open {
                    target: self.app_url(app::STORAGE_MANAGER, None),
                },
            ));
        if let Some(p) = &v.path {
            item = item.keyword(p.clone());
        }
        let mut rows = vec![("Status".to_owned(), self.volume_state(v))];
        if let Some(p) = &v.path {
            rows.push((ctx.tr("Pfad", "Path").to_owned(), p.clone()));
        }
        if let Some(f) = &v.fs_type {
            rows.push((ctx.tr("Dateisystem", "File system").to_owned(), f.clone()));
        }
        if let (Some(used), Some(total)) = (v.used, v.total) {
            rows.push((
                ctx.tr("Belegt", "Used").to_owned(),
                format!("{} / {}", common::bytes(used, de), common::bytes(total, de)),
            ));
        }
        item.preview(Preview::Table(rows))
    }

    fn volume_state(&self, v: &Volume) -> String {
        let (de, en) = match v.status.as_str() {
            "normal" => ("normal", "normal"),
            "degraded" => ("beeinträchtigt", "degraded"),
            "crashed" => ("abgestürzt", "crashed"),
            "repairing" => ("wird repariert", "repairing"),
            "background_scrubbing" | "data_scrubbing" => ("Datenbereinigung", "scrubbing"),
            "expanding" => ("wird erweitert", "expanding"),
            other => (other, other),
        };
        self.ctx.tr(de, en).to_owned()
    }
}

/// The error of a failed sign-in, by DSM's code.
fn login_error(code: i64) -> ProviderError {
    let (kind, text) = match code {
        400 => (ProviderErrorKind::Unauthorized, "wrong account or password"),
        401 => (ProviderErrorKind::Unauthorized, "the account is disabled"),
        402 => (
            ProviderErrorKind::Unauthorized,
            "the account may not sign in",
        ),
        403 | 404 | 406 => (
            ProviderErrorKind::Config,
            "the account uses two-factor sign-in; use an account without it",
        ),
        407 => (
            ProviderErrorKind::Unauthorized,
            "DSM blocked this address after too many failed sign-ins",
        ),
        408..=410 => (
            ProviderErrorKind::Unauthorized,
            "the password has expired and must be changed",
        ),
        _ => (ProviderErrorKind::Failed, "the sign-in failed"),
    };
    ProviderError::new(kind, format!("Synology: {text} (DSM error {code})"))
        .with_code("unauthorized")
}

/// The search provider of a Synology NAS.
#[derive(Debug, Clone)]
pub struct SynologyProvider(pub Arc<Synology>);

#[async_trait]
impl Provider for SynologyProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let s = &self.0;
        let inv = s.inventory().await?;
        // Results of a part taken over from an earlier answer are stale as well.
        let stale = s.cache.stale();
        let shares_stale = stale || inv.parts.is_carried("shares");
        let storage_stale = stale || inv.parts.is_carried("storage");
        let mut out: Vec<Item> = inv
            .shares
            .iter()
            .map(|sh| common::mark_stale_one(s.share_item(sh), shares_stale, &s.ctx))
            .collect();
        if let Some((volumes, _)) = &inv.storage {
            out.extend(
                volumes
                    .iter()
                    .map(|v| common::mark_stale_one(s.volume_item(v), storage_stale, &s.ctx)),
            );
        }
        Ok(out)
    }
}

#[async_trait]
impl StatusSource for Synology {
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
        let url = self.app_url(app::STORAGE_MANAGER, None);
        let mut out: Vec<Check> = inv
            .failed
            .iter()
            .map(|(part, e)| {
                let (de, en) = match *part {
                    "shares" => ("Freigaben", "Shares"),
                    _ => ("Speicher", "Storage"),
                };
                Check::new(format!("list/{part}"), ctx.tr(de, en), Health::Unknown)
                    .detail(format!("{}: {e}", ctx.tr("nicht lesbar", "not readable")))
                    .url(url.clone())
            })
            .collect();
        let Some((volumes, disks)) = &inv.storage else {
            if !inv.storage_failed() {
                out.push(
                    Check::new("storage", ctx.tr("Speicher", "Storage"), Health::Unknown)
                        .detail(ctx.tr(
                            "nur für Administratoren lesbar",
                            "readable by administrators only",
                        ))
                        .url(url),
                );
            }
            return Ok(out);
        };
        for v in volumes {
            let mut detail = vec![self.volume_state(v)];
            if let Some(share) = v.share() {
                detail.push(format!(
                    "{} {}",
                    common::percent(share, ctx.german),
                    ctx.tr("belegt", "used")
                ));
            }
            out.push(
                Check::new(format!("volume/{}", v.id), v.name.clone(), v.health())
                    .detail(detail.join(" · "))
                    .url(url.clone()),
            );
        }
        for d in disks {
            let mut detail = Vec::new();
            detail.extend(d.model.clone());
            if !d.status.is_empty() {
                detail.push(d.status.clone());
            }
            if let Some(s) = d.smart.as_ref().filter(|s| s.as_str() != "normal") {
                detail.push(format!("S.M.A.R.T. {s}"));
            }
            if let Some(t) = d.temp.filter(|t| *t > 0) {
                detail.push(format!("{t} °C"));
            }
            out.push(
                Check::new(format!("disk/{}", d.id), d.name.clone(), d.health())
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
    use wiremock::matchers::{body_string_contains, method, path};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    const PASSWORD: &str = "nas-password-0001";
    const SID: &str = "sid-0123456789abcdef";

    const SHARES: &str = r#"{"data":{"offset":0,"total":3,"shares":[
        {"isdir":true,"name":"photo","path":"/photo","additional":{"real_path":"/volume1/photo","volume_status":{"freespace":1099511627776,"totalspace":4398046511104,"readonly":false}}},
        {"isdir":true,"name":"backup","path":"/backup","additional":{"real_path":"/volume2/backup","volume_status":{"freespace":"536870912000","totalspace":"2199023255552","readonly":true}}},
        {"isdir":true,"name":"","path":"/ghost"}
    ]},"success":true}"#;

    const STORAGE: &str = r#"{"data":{
        "volumes":[
            {"id":"volume_1","num_id":1,"vol_path":"/volume1","status":"normal","fs_type":"btrfs","size":{"total":"4398046511104","used":"3298534883328"}},
            {"id":"volume_2","num_id":2,"vol_path":"/volume2","status":"degraded","fs_type":"ext4","size":{"total":"2199023255552","used":"1649267441664"}},
            {"id":"volume_3","num_id":3,"vol_path":"/volume3","description":"Scratch","status":"crashed","size":{"total":"100","used":"95"}}
        ],
        "disks":[
            {"id":"sata1","name":"Drive 1","longName":"Drive 1","model":"WD40EFRX  ","status":"normal","smart_status":"normal","temp":34},
            {"id":"sata2","name":"Drive 2","longName":"Drive 2","model":"WD40EFRX","status":"warning","smart_status":"normal","temp":41},
            {"id":"sata3","name":"Drive 3","model":"ST4000VN","status":"normal","smart_status":"failing","temp":38}
        ],
        "storagePools":[]
    },"success":true}"#;

    async fn instance(german: bool, extra: &str) -> (MockServer, SynologyProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/nas", &SecretString::new(PASSWORD), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let toml = format!(
            "[[integrations.synology]]\nname = \"nas\"\nurl = \"{}\"\nusername = \"scry\"\npassword = \"credman:scry/nas\"\n{extra}",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .synology
            .remove(0);
        (server, SynologyProvider(Synology::new(cfg, ctx).unwrap()))
    }

    async fn setup(german: bool) -> (MockServer, SynologyProvider) {
        instance(german, "").await
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("nas {text}"),
            text: text.into(),
            keyword: Some("nas".into()),
            generation: 1,
        }
    }

    /// Answers one API method on `/webapi/entry.cgi`, only with the session id.
    async fn mock_api(server: &MockServer, api: &str, body: &str) {
        Mock::given(method("POST"))
            .and(path("/webapi/entry.cgi"))
            .and(body_string_contains(format!("api={api}&")))
            .and(body_string_contains(format!("_sid={SID}")))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
            .mount(server)
            .await;
    }

    async fn mock_login(server: &MockServer) {
        Mock::given(method("POST"))
            .and(path("/webapi/entry.cgi"))
            .and(body_string_contains("api=SYNO.API.Auth&"))
            .and(body_string_contains("method=login"))
            .and(body_string_contains("account=scry"))
            .and(body_string_contains(format!("passwd={PASSWORD}")))
            .and(body_string_contains("format=sid"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                format!(r#"{{"data":{{"sid":"{SID}","did":"x"}},"success":true}}"#),
                "application/json",
            ))
            .mount(server)
            .await;
    }

    async fn mock_all(server: &MockServer) {
        mock_login(server).await;
        mock_api(server, "SYNO.FileStation.List", SHARES).await;
        mock_api(server, "SYNO.Storage.CGI.Storage", STORAGE).await;
    }

    fn logins(reqs: &[Request]) -> usize {
        reqs.iter()
            .filter(|r| String::from_utf8_lossy(&r.body).contains("method=login"))
            .count()
    }

    fn action_ids(item: &Item) -> Vec<&str> {
        item.actions.iter().map(|a| a.id.as_str()).collect()
    }

    #[tokio::test]
    async fn lists_shares_and_volumes_after_signing_in() {
        let (server, p) = setup(true).await;
        mock_all(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "share/photo",
                "share/backup",
                "volume/volume_1",
                "volume/volume_2",
                "volume/volume_3"
            ]
        );
        let photo = &items[0];
        assert_eq!(
            photo.subtitle.as_deref(),
            Some("Freigabe · /volume1/photo · 1,0 TiB frei")
        );
        assert_eq!(action_ids(photo), ["open", "open-dsm", "copy-unc"]);
        assert!(photo.actions.iter().all(|a| a.risk == Risk::Safe));
        assert!(matches!(
            &photo.actions[0].kind,
            ActionKind::Open { target } if *target == format!(
                "{}/?launchApp=SYNO.SDS.App.FileStation3.Instance&launchParam=openfile%3D%252Fphoto%252F",
                server.uri()
            )
        ));
        assert!(matches!(
            &photo.actions[2].kind,
            ActionKind::Copy { text } if text == "\\\\127.0.0.1\\photo"
        ));
        assert_eq!(items[1].badges[0].text, "schreibgeschützt");

        let v1 = &items[2];
        assert_eq!(v1.title, "Volume 1");
        assert_eq!(v1.subtitle.as_deref(), Some("Volume · btrfs · 75 % belegt"));
        assert_eq!(v1.badges, [Badge::new("normal", Tone::Ok)]);
        assert!(matches!(
            &v1.actions[0].kind,
            ActionKind::Open { target } if target.ends_with("/?launchApp=SYNO.SDS.StorageManager.Instance")
        ));
        assert_eq!(items[3].badges[0].tone, Tone::Warning);
        assert_eq!(items[4].title, "Scratch");

        // One sign-in, and the session id never in an address.
        let reqs = server.received_requests().await.unwrap();
        assert_eq!(logins(&reqs), 1);
        assert!(
            reqs.iter()
                .all(|r| !r.url.as_str().contains(SID) && !r.url.as_str().contains(PASSWORD))
        );
        assert!(reqs.iter().all(|r| r.url.query().is_none()));
        // Cached; and a later fetch reuses the session.
        let _ = p.search(&q("photo")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 3);
        let _ = p.0.poll().await.unwrap();
        let reqs = server.received_requests().await.unwrap();
        assert_eq!(reqs.len(), 5);
        assert_eq!(logins(&reqs), 1, "the session is reused");
        assert_eq!(p.info().keyword.as_deref(), Some("nas"));
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_expired_session_signs_in_again_once() {
        let (server, p) = setup(false).await;
        mock_all(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 5);
        // DSM forgot the session: every call with it now fails with 119, until a new sign-in.
        server.reset().await;
        let fresh = "sid-fresh-000000000002";
        Mock::given(method("POST"))
            .and(body_string_contains(format!("_sid={SID}")))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                r#"{"error":{"code":119},"success":false}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(body_string_contains("method=login"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                format!(r#"{{"data":{{"sid":"{fresh}"}},"success":true}}"#),
                "application/json",
            ))
            .expect(1)
            .mount(&server)
            .await;
        for (api, body) in [
            ("SYNO.FileStation.List", SHARES),
            ("SYNO.Storage.CGI.Storage", STORAGE),
        ] {
            Mock::given(method("POST"))
                .and(body_string_contains(format!("api={api}&")))
                .and(body_string_contains(format!("_sid={fresh}")))
                .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
                .mount(&server)
                .await;
        }
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks.len(), 6);
    }

    #[tokio::test]
    async fn a_session_that_never_holds_is_an_error() {
        let (server, p) = setup(false).await;
        mock_login(&server).await;
        Mock::given(method("POST"))
            .and(body_string_contains("_sid="))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                r#"{"error":{"code":106},"success":false}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized);
        assert_eq!(logins(&server.received_requests().await.unwrap()), 2);
    }

    #[tokio::test]
    async fn sign_in_errors_name_the_reason_without_the_password() {
        for (code, kind, text) in [
            (
                400,
                ProviderErrorKind::Unauthorized,
                "wrong account or password",
            ),
            (403, ProviderErrorKind::Config, "two-factor"),
            (407, ProviderErrorKind::Unauthorized, "blocked"),
        ] {
            // A new instance each: a rejected password is not sent again at once.
            let (server, p) = setup(false).await;
            Mock::given(method("POST"))
                .respond_with(ResponseTemplate::new(200).set_body_raw(
                    format!(r#"{{"error":{{"code":{code}}},"success":false}}"#),
                    "application/json",
                ))
                .mount(&server)
                .await;
            let e = p.search(&q("")).await.unwrap_err();
            assert_eq!(e.kind, kind, "{code}");
            assert!(e.message.contains(text), "{e}");
            assert!(!e.message.contains(PASSWORD));
        }
        let (server, p) = setup(false).await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(500)
                    .set_body_string(format!("crash passwd={PASSWORD} _sid={SID}")),
            )
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unavailable);
        assert!(!format!("{e:?}").contains(PASSWORD), "{e:?}");
    }

    /// A context whose password can be changed during the test.
    async fn instance_with_store() -> (MockServer, SynologyProvider, Arc<MemoryStore>) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/nas", &SecretString::new(PASSWORD), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store.clone(), None),
            german: false,
        };
        let toml = format!(
            "[[integrations.synology]]\nname = \"nas\"\nurl = \"{}\"\nusername = \"scry\"\npassword = \"credman:scry/nas\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .synology
            .remove(0);
        (
            server,
            SynologyProvider(Synology::new(cfg, ctx).unwrap()),
            store,
        )
    }

    #[tokio::test]
    async fn a_rejected_password_is_not_sent_again_before_its_wait_or_a_new_password() {
        let (server, p, store) = instance_with_store().await;
        Mock::given(method("POST"))
            .and(body_string_contains("method=login"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                r#"{"error":{"code":400},"success":false}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        // Typing in the launcher and the status poll: one sign-in in all.
        for _ in 0..10 {
            let e = p.search(&q("")).await.unwrap_err();
            assert_eq!(e.kind, ProviderErrorKind::Unauthorized);
            assert!(!e.message.contains(PASSWORD));
            let e = p.0.poll().await.unwrap_err();
            assert!(e.message.contains("wrong account or password"), "{e}");
        }
        let e = p.0.poll().await.unwrap_err();
        assert!(e.message.contains("tries again in 1 min"), "{e}");
        assert_eq!(logins(&server.received_requests().await.unwrap()), 1);
        // After the wait: one more try, then twice as long.
        tokio::time::pause();
        tokio::time::advance(common::SIGN_IN_BACKOFF).await;
        tokio::time::resume();
        for _ in 0..5 {
            assert!(p.search(&q("")).await.is_err());
        }
        assert_eq!(logins(&server.received_requests().await.unwrap()), 2);
        assert!(
            p.0.poll()
                .await
                .unwrap_err()
                .message
                .contains("tries again in 2 min")
        );
        // A new password in the Credential Manager is tried at once and accepted.
        let new = "nas-password-0002";
        store
            .write("scry/nas", &SecretString::new(new), None)
            .unwrap();
        server.reset().await;
        Mock::given(method("POST"))
            .and(body_string_contains("method=login"))
            .and(body_string_contains(format!("passwd={new}")))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                format!(r#"{{"data":{{"sid":"{SID}"}},"success":true}}"#),
                "application/json",
            ))
            .mount(&server)
            .await;
        mock_api(&server, "SYNO.FileStation.List", SHARES).await;
        mock_api(&server, "SYNO.Storage.CGI.Storage", STORAGE).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 5);
        assert_eq!(logins(&server.received_requests().await.unwrap()), 1);
    }

    #[tokio::test]
    async fn network_failures_of_the_sign_in_do_not_count_as_rejections() {
        let (server, p) = setup(false).await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(502))
            .mount(&server)
            .await;
        for _ in 0..3 {
            assert!(p.0.poll().await.is_err());
        }
        // Each poll signs in once (no retries, storage not asked after a failed sign-in).
        assert_eq!(logins(&server.received_requests().await.unwrap()), 3);
        assert_eq!(server.received_requests().await.unwrap().len(), 3);
    }

    #[tokio::test]
    async fn dsm_6_signs_in_through_auth_cgi() {
        let (server, p) = setup(false).await;
        // `entry.cgi` does not know the sign-in (DSM error 102), `auth.cgi` does.
        Mock::given(method("POST"))
            .and(path("/webapi/entry.cgi"))
            .and(body_string_contains("method=login"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                r#"{"error":{"code":102},"success":false}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/webapi/auth.cgi"))
            .and(body_string_contains("method=login"))
            .and(body_string_contains(format!("passwd={PASSWORD}")))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                format!(r#"{{"data":{{"sid":"{SID}"}},"success":true}}"#),
                "application/json",
            ))
            .mount(&server)
            .await;
        mock_api(&server, "SYNO.FileStation.List", SHARES).await;
        mock_api(&server, "SYNO.Storage.CGI.Storage", STORAGE).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 5);
        // The next sign-in goes to `auth.cgi` straight away.
        *p.0.session.lock().await = None;
        p.0.poll().await.unwrap();
        let reqs = server.received_requests().await.unwrap();
        let at = |p: &str| {
            reqs.iter()
                .filter(|r| {
                    r.url.path() == p && String::from_utf8_lossy(&r.body).contains("method=login")
                })
                .count()
        };
        assert_eq!((at("/webapi/entry.cgi"), at("/webapi/auth.cgi")), (1, 2));
    }

    #[tokio::test]
    async fn a_part_that_fails_once_keeps_its_volumes_and_is_reported() {
        let (server, p) = setup(false).await;
        mock_all(&server).await;
        assert_eq!(p.0.poll().await.unwrap().len(), 6);
        // The Storage Manager answers with an error of another DSM version.
        server.reset().await;
        mock_login(&server).await;
        mock_api(&server, "SYNO.FileStation.List", SHARES).await;
        mock_api(
            &server,
            "SYNO.Storage.CGI.Storage",
            r#"{"error":{"code":103},"success":false}"#,
        )
        .await;
        let checks = p.0.poll().await.unwrap();
        let gap = checks.iter().find(|c| c.id == "list/storage").unwrap();
        assert_eq!(gap.health, Health::Unknown);
        assert!(gap.detail.as_deref().unwrap().contains("DSM error 103"));
        assert_eq!(
            checks
                .iter()
                .find(|c| c.id == "volume/volume_3")
                .map(|c| c.health),
            Some(Health::Down),
            "the crashed volume stays: {checks:#?}"
        );
        // The search shows the taken-over volumes as stale, the shares as current.
        let items = p.search(&q("")).await.unwrap();
        let stale = |id: &str| {
            items
                .iter()
                .find(|i| i.id == id)
                .unwrap()
                .badges
                .iter()
                .any(|b| b.text == "stale")
        };
        assert!(stale("volume/volume_1"));
        assert!(!stale("share/photo"));
        // Shares failing too: the shares of before, the storage gap; nothing is lost.
        server.reset().await;
        mock_login(&server).await;
        Mock::given(method("POST"))
            .and(body_string_contains("_sid="))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                r#"{"error":{"code":103},"success":false}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        assert!(p.0.poll().await.is_err(), "nothing could be read");
        assert_eq!(p.search(&q("")).await.unwrap().len(), 5, "the last lists");
    }

    #[tokio::test]
    async fn search_keeps_the_last_lists_after_a_failed_poll() {
        let (server, p) = setup(false).await;
        mock_all(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 5);
        server.reset().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(502))
            .mount(&server)
            .await;
        assert!(p.0.poll().await.is_err());
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 5);
        assert!(
            items
                .iter()
                .all(|i| i.badges.iter().any(|b| b.text == "stale"))
        );
    }

    #[tokio::test]
    async fn status_reports_volumes_and_disks() {
        let (server, p) = setup(false).await;
        mock_all(&server).await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        let v1 = by_id("volume/volume_1");
        assert_eq!(v1.health, Health::Ok);
        assert_eq!(v1.detail.as_deref(), Some("normal · 75% used"));
        assert_eq!(by_id("volume/volume_2").health, Health::Degraded);
        assert_eq!(by_id("volume/volume_3").health, Health::Down);
        let d1 = by_id("disk/sata1");
        assert_eq!(d1.health, Health::Ok);
        assert_eq!(d1.detail.as_deref(), Some("WD40EFRX · normal · 34 °C"));
        assert_eq!(by_id("disk/sata2").health, Health::Degraded);
        let d3 = by_id("disk/sata3");
        assert_eq!(d3.health, Health::Down);
        assert_eq!(d3.title, "Drive 3");
        assert_eq!(
            d3.detail.as_deref(),
            Some("ST4000VN · normal · S.M.A.R.T. failing · 38 °C")
        );
        assert!(
            d3.url
                .as_deref()
                .unwrap()
                .ends_with("?launchApp=SYNO.SDS.StorageManager.Instance")
        );
        assert_eq!(checks.len(), 6);
        assert_eq!(p.0.id(), "synology.nas");
    }

    #[tokio::test]
    async fn an_account_without_storage_rights_still_lists_shares() {
        let (server, p) = setup(false).await;
        mock_login(&server).await;
        mock_api(&server, "SYNO.FileStation.List", SHARES).await;
        mock_api(
            &server,
            "SYNO.Storage.CGI.Storage",
            r#"{"error":{"code":105},"success":false}"#,
        )
        .await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 2);
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].health, Health::Unknown);
        assert_eq!(
            checks[0].detail.as_deref(),
            Some("readable by administrators only")
        );
    }

    #[tokio::test]
    async fn search_keeps_the_last_lists_while_the_nas_fails() {
        let (server, p) = setup(false).await;
        mock_all(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 5);
        server.reset().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(502))
            .mount(&server)
            .await;
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        assert_eq!(p.search(&q("")).await.unwrap().len(), 5, "the last lists");
        assert!(p.0.poll().await.is_err());
    }

    #[tokio::test]
    async fn a_slow_nas_is_reported_as_unavailable() {
        let (server, p) = instance(false, "timeout = \"1s\"\n").await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(SHARES, "application/json")
                    .set_delay(Duration::from_secs(5)),
            )
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unavailable, "{e}");
    }

    #[test]
    fn health_of_volumes_and_disks() {
        let v = |status: &str, used: u64| Volume {
            id: "v".into(),
            name: "v".into(),
            path: None,
            status: status.into(),
            fs_type: None,
            used: Some(used),
            total: Some(100),
        };
        assert_eq!(v("normal", 50).health(), Health::Ok);
        assert_eq!(v("normal", 95).health(), Health::Degraded, "nearly full");
        assert_eq!(v("repairing", 10).health(), Health::Degraded);
        assert_eq!(v("crashed", 10).health(), Health::Down);
        assert_eq!(v("something_new", 10).health(), Health::Unknown);
        let d = |status: &str, smart: Option<&str>| Disk {
            id: "d".into(),
            name: "d".into(),
            model: None,
            status: status.into(),
            smart: smart.map(str::to_owned),
            temp: None,
        };
        assert_eq!(d("normal", Some("normal")).health(), Health::Ok);
        assert_eq!(d("normal", Some("warning")).health(), Health::Degraded);
        assert_eq!(d("crashed", None).health(), Health::Down);
        assert_eq!(d("not_use", None).health(), Health::Ok);
    }
}
