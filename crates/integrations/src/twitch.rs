//! Twitch: the channels the signed-in account follows that are live now.
//!
//! Sign-in: the device code flow of a public client, without a client secret. The settings
//! window starts it ([`start_sign_in`]): Twitch returns a code that the user confirms on
//! twitch.tv/activate; Scry asks for the token until it is granted ([`finish_sign_in`]) and keeps
//! it with its refresh token in the Credential Manager under `scry/twitch/<name>`. An access
//! token lives about four hours; Scry renews it with the refresh token, which Twitch accepts once
//! only, so every renewal stores the new pair. Only the scope `user:read:follows` is asked for:
//! Scry reads, it never changes anything on Twitch.
//!
//! Search: `GET helix/streams/followed` (the live channels, most viewers first, up to 500) and
//! the profile pictures of their owners (`GET helix/users`, kept while the provider lives).
//! Enter opens the channel in the browser; further actions open its chat, copy its address and,
//! where Streamlink or Cavea is installed, open it there.
//!
//! The Client ID comes from the entry or, when that is empty, from the Credential Manager entry
//! of the standard path (`apps/windows/scry/oauth/CLIENT_ID`, filled by Castellan from Vault); it
//! is read for every request to Twitch, so a new value counts at once.
//!
//! What Enter does is set in the entry: the channel in the browser (default), in Streamlink or in
//! Cavea, and a chat opened with it (`chat`): Twitch's chat window in the browser, or Chatterino
//! (not with Cavea, which shows the chat itself). Ctrl+Enter, Shift+Enter, a click and a middle
//! click can each open the channel elsewhere ([`TwitchConfig`]; the result names their actions in
//! [`Gestures`]): a way set to the same player as Enter runs Enter's action (with the chat), any
//! other player opens the channel there alone. As
//! Chatterino takes no channel from outside while it runs (a second start would be a second
//! Chatterino), a running one is brought to the front with the channel name on the clipboard;
//! one that does not run is started with `--activate t:<channel>`. Such a combined Enter, and
//! the chat in Chatterino, run in the provider through a [`Desktop`] the app hands it (open an
//! https address, copy, bring a program to the front).
//!
//! Streamlink and Cavea: results of remote systems may not start programs (`action_allowed` in the
//! engine). "Open in Streamlink" and "Open in Cavea" are therefore `Invoke` actions that this
//! provider runs itself: the program is the one configured or found on this PC, never one named
//! by Twitch, and its only arguments are a channel of the current list, whose name consists of the
//! characters Twitch allows (`a-z`, `0-9`, `_`): Streamlink gets its address and the quality
//! `best`, Cavea `--kanal <channel>` (a running Cavea takes the channel over and the new start
//! ends at once, so Cavea is not watched like Streamlink).

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use scry_config::integrations::{TwitchChat, TwitchConfig, TwitchPlayer, valid_client_id};
use scry_config::{CommonFields, HttpUrl, Integration, Tls};
use scry_core::{
    Action, ActionKind, ActionOutcome, Badge, Gestures, Icon, Item, Preview, Provider,
    ProviderError, ProviderErrorKind, ProviderInfo, Query, Risk, Tone,
};
use scry_net::{ErrorKind, Http, Method, NetError, header};
use scry_secrets::SecretString;
use scry_status::{Check, Health};
use serde::{Deserialize, Deserializer, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::time::Instant;
use url::Url;

use crate::common::{self, Cache, Ctx, Kind};

pub const KIND: Kind = Kind {
    key: "twitch",
    label: "Twitch",
    keyword: "tw",
    icon: "stream",
    timeout: Duration::from_secs(10),
    // Not polled: Twitch is no status source. The value is unused.
    poll: Duration::from_secs(60),
    // Who is live changes slowly; a search within half a minute shows the same list.
    inventory_ttl: Duration::from_secs(30),
    actions: false,
};

/// The only permission Scry asks for: the list of followed channels.
pub const SCOPE: &str = "user:read:follows";
/// Twitch's API and its sign-in service.
pub const API_URL: &str = "https://api.twitch.tv/helix/";
pub const ID_URL: &str = "https://id.twitch.tv/oauth2/";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// Live channels per request (Twitch's maximum) and the most requests per search.
const PAGE_SIZE: &str = "100";
const MAX_PAGES: usize = 5;
/// An access token this close to its end is renewed first.
const RENEW_BEFORE_SECS: i64 = 120;
/// Profile pictures kept at most (the followed channels of one account).
const MAX_AVATARS: usize = 2000;
/// How long Streamlink is watched after its start: ending within this time is a failure (no
/// player, no stream); running longer is a success.
const STREAMLINK_GRACE: Duration = Duration::from_secs(5);
/// Characters of Streamlink's output kept for an error message.
const STREAMLINK_TAIL: usize = 300;
/// Twitch asks apps to validate a token when they start and every hour after.
const VALIDATE_EVERY: Duration = Duration::from_secs(3600);
/// How often a waiting sign-in looks whether it was cancelled.
const CANCEL_CHECK: Duration = Duration::from_millis(250);

/// One lock per sign-in (`scry/twitch/<name>`), shared by every instance in the process: the
/// search, the connection check (an instance of its own), signing in and signing out. A refresh
/// token is accepted once, so two renewals of one sign-in must never overlap, and a sign-out
/// must not be undone by a renewal that was under way.
fn sign_in_lock(target: &str) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Mutex::default);
    LOCKS.lock().entry(target.to_owned()).or_default().clone()
}

/// The HTTP client for `base`. Twitch's addresses are public: the TLS options of the entry are
/// not used (the settings window does not show them, and `insecure_skip_verify` must never
/// apply to the traffic that carries the tokens).
fn client(cfg: &TwitchConfig, base: &HttpUrl) -> Result<Http, ProviderError> {
    let tls = Tls::default();
    let fields = CommonFields {
        tls: &tls,
        ..cfg.common()
    };
    common::http(&KIND, &fields, base)
}

/// The addresses Scry talks to: Twitch's, or a test server's.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub api: HttpUrl,
    pub id: HttpUrl,
}

impl Endpoints {
    pub fn twitch() -> Result<Self, ProviderError> {
        let parse = |s: &str| {
            s.parse::<HttpUrl>()
                .map_err(|e| ProviderError::config(format!("{s}: {e}")))
        };
        Ok(Self {
            api: parse(API_URL)?,
            id: parse(ID_URL)?,
        })
    }
}

/// The Credential Manager entry of an instance's sign-in.
pub fn credential_target(name: &str) -> String {
    format!("scry/twitch/{name}")
}

/// Whether `login` is a Twitch channel name: lower-case letters, digits and `_`, at most 25.
pub fn valid_login(login: &str) -> bool {
    !login.is_empty()
        && login.len() <= 25
        && login
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The channel in the browser.
pub fn channel_url(login: &str) -> String {
    format!("https://www.twitch.tv/{login}")
}

/// The channel's chat in a window of its own.
pub fn chat_url(login: &str) -> String {
    format!("https://www.twitch.tv/popout/{login}/chat?popout=")
}

fn secret<'de, D: Deserializer<'de>>(d: D) -> Result<SecretString, D::Error> {
    String::deserialize(d).map(SecretString::new)
}

fn now_secs() -> i64 {
    Utc::now().timestamp()
}

/// "Not signed in" (or no longer): the settings window signs in again.
fn signed_out(ctx: &Ctx, expired: bool) -> ProviderError {
    let message = if expired {
        ctx.tr(
            "Die Twitch-Anmeldung ist abgelaufen; in den Einstellungen unter Integrationen neu anmelden",
            "The Twitch sign-in has expired; sign in again in the settings under Integrations",
        )
    } else {
        ctx.tr(
            "Nicht bei Twitch angemeldet; in den Einstellungen unter Integrationen anmelden",
            "Not signed in to Twitch; sign in in the settings under Integrations",
        )
    };
    ProviderError::new(ProviderErrorKind::Unauthorized, message).with_code("twitch-signed-out")
}

/// A sign-in as the Credential Manager keeps it.
struct Session {
    user_id: String,
    login: String,
    access: SecretString,
    refresh: SecretString,
    /// Unix seconds.
    expires_at: i64,
    /// The Client ID the tokens were issued for (unknown for sign-ins of older versions). A token
    /// is never renewed with another one: Twitch would refuse it and the sign-in would be lost,
    /// while the Client ID may only be wrong for a moment (the standard entry comes from Vault).
    client_id: Option<String>,
}

#[derive(Deserialize)]
struct StoredIn {
    user_id: String,
    login: String,
    #[serde(deserialize_with = "secret")]
    access_token: SecretString,
    #[serde(deserialize_with = "secret")]
    refresh_token: SecretString,
    expires_at: i64,
    #[serde(default)]
    client_id: Option<String>,
}

#[derive(Serialize)]
struct StoredOut<'a> {
    user_id: &'a str,
    login: &'a str,
    access_token: &'a str,
    refresh_token: &'a str,
    expires_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    client_id: Option<&'a str>,
}

impl Session {
    fn read(ctx: &Ctx, target: &str) -> Result<Option<Self>, ProviderError> {
        let Some(raw) = ctx.secrets.store().read(target)? else {
            return Ok(None);
        };
        // The parser's message could quote a part of the value: it is not passed on.
        let s: StoredIn = serde_json::from_str(raw.expose()).map_err(|_| {
            ProviderError::new(
                ProviderErrorKind::Unauthorized,
                format!(
                    "{target} {}",
                    ctx.tr(
                        "ist keine Twitch-Anmeldung von Scry; bitte neu anmelden",
                        "is not a Twitch sign-in of Scry; sign in again"
                    )
                ),
            )
            .with_code("twitch-signed-out")
        })?;
        Ok(Some(Self {
            user_id: s.user_id,
            login: s.login,
            access: s.access_token,
            refresh: s.refresh_token,
            expires_at: s.expires_at,
            client_id: s.client_id,
        }))
    }

    fn write(&self, ctx: &Ctx, target: &str) -> Result<(), ProviderError> {
        let json = serde_json::to_string(&StoredOut {
            user_id: &self.user_id,
            login: &self.login,
            access_token: self.access.expose(),
            refresh_token: self.refresh.expose(),
            expires_at: self.expires_at,
            client_id: self.client_id.as_deref(),
        })
        .map_err(|e| ProviderError::failed(format!("cannot encode the Twitch sign-in: {e}")))?;
        ctx.secrets.store().write(
            target,
            &SecretString::new(json),
            Some("Scry: Twitch sign-in"),
        )?;
        Ok(())
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    #[serde(deserialize_with = "secret")]
    access_token: SecretString,
    #[serde(deserialize_with = "secret")]
    refresh_token: SecretString,
    expires_in: i64,
}

#[derive(Deserialize)]
struct Validation {
    user_id: String,
    login: String,
}

#[derive(Deserialize)]
struct DeviceResponse {
    #[serde(deserialize_with = "secret")]
    device_code: SecretString,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    #[serde(default)]
    interval: Option<u64>,
}

#[derive(Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
struct Page<T> {
    #[serde(default, deserialize_with = "common::nullable")]
    data: Vec<T>,
    #[serde(default)]
    pagination: Option<Pagination>,
}

#[derive(Deserialize)]
struct Pagination {
    #[serde(default)]
    cursor: Option<String>,
}

#[derive(Deserialize)]
struct RawStream {
    #[serde(default)]
    user_id: String,
    #[serde(default)]
    user_login: String,
    #[serde(default)]
    user_name: Option<String>,
    #[serde(default)]
    game_name: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    viewer_count: u64,
    #[serde(default)]
    started_at: Option<String>,
    #[serde(default)]
    language: Option<String>,
    #[serde(default, deserialize_with = "common::nullable")]
    tags: Vec<String>,
    #[serde(default)]
    is_mature: bool,
}

#[derive(Deserialize)]
struct RawUser {
    id: String,
    #[serde(default)]
    profile_image_url: Option<String>,
}

/// A live channel.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub user_id: String,
    pub login: String,
    /// The channel's display name ("SomeStreamer").
    pub name: String,
    pub game: Option<String>,
    pub title: Option<String>,
    pub viewers: u64,
    pub started_at: Option<DateTime<Utc>>,
    pub language: Option<String>,
    pub tags: Vec<String>,
    pub mature: bool,
}

impl Stream {
    fn from_raw(r: RawStream) -> Option<Self> {
        let login = r.user_login.trim().to_owned();
        if !valid_login(&login) {
            tracing::debug!(login = %scry_common::redact::truncate(&login, 40), "Twitch channel name skipped");
            return None;
        }
        Some(Self {
            name: common::present(r.user_name.as_deref())
                .map_or_else(|| login.clone(), str::to_owned),
            user_id: r.user_id,
            login,
            game: common::present(r.game_name.as_deref()).map(str::to_owned),
            title: common::present(r.title.as_deref()).map(str::to_owned),
            viewers: r.viewer_count,
            started_at: r
                .started_at
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|t| t.with_timezone(&Utc)),
            language: common::present(r.language.as_deref()).map(str::to_owned),
            tags: r
                .tags
                .into_iter()
                .filter(|t| !t.trim().is_empty())
                .collect(),
            mature: r.is_mature,
        })
    }
}

/// The live channels of the last answer.
#[derive(Debug, Default)]
pub struct Inventory {
    pub streams: Vec<Stream>,
}

/// `n` with thousands separators ("12.345" or "12,345").
fn grouped(n: u64, german: bool) -> String {
    let digits = n.to_string();
    let sep = if german { '.' } else { ',' };
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

fn viewers_text(n: u64, ctx: &Ctx) -> String {
    let unit = if n == 1 {
        ctx.tr("Zuschauer", "viewer")
    } else {
        ctx.tr("Zuschauer", "viewers")
    };
    format!("{} {unit}", grouped(n, ctx.german))
}

/// "2:05 h" or "45 min".
fn live_for(since: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let minutes = (now - since).num_minutes().max(0);
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{}:{:02} h", minutes / 60, minutes % 60)
    }
}

/// Whether a program runs, as [`Desktop::bring_to_front`] found it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Running {
    /// A window of it is in front now.
    Front,
    /// It runs, but no window of it could be brought to the front (it sits in the
    /// notification area, or Windows refused).
    Hidden,
    No,
}

/// What the provider asks of the desktop for a combined Enter and for Chatterino. Results of
/// remote systems may only open web addresses through the engine; these actions run in the
/// provider, which checks what it hands over (an https address of a listed channel, its name).
pub trait Desktop: Send + Sync + std::fmt::Debug {
    /// Opens an https address in the browser.
    fn open(&self, url: &str) -> Result<(), String>;
    fn copy(&self, text: &str) -> Result<(), String>;
    /// Brings a window of the program `exe` to the front.
    fn bring_to_front(&self, exe: &Path) -> Result<Running, String>;
}

/// The program `chatterino.exe`: the configured one, else the first on PATH, else in its
/// default install folders.
pub fn find_chatterino(configured: Option<&str>) -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut folders = Vec::new();
    if let Some(local) = env("LOCALAPPDATA") {
        folders.push(local.join(r"Programs\Chatterino\chatterino.exe"));
    }
    for base in [env("ProgramFiles"), env("ProgramFiles(x86)")]
        .into_iter()
        .flatten()
    {
        folders.push(base.join(r"Chatterino\chatterino.exe"));
    }
    find_program_in(
        "chatterino.exe",
        configured,
        std::env::var_os("PATH").as_deref(),
        &folders,
    )
}

/// The program `Cavea.exe`: the configured one, else the first on PATH, else in its default
/// install folders (the MSI installs to `Program Files\Cavea`).
pub fn find_cavea(configured: Option<&str>) -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut folders = Vec::new();
    for base in [env("ProgramFiles"), env("ProgramFiles(x86)")]
        .into_iter()
        .flatten()
    {
        folders.push(base.join(r"Cavea\Cavea.exe"));
    }
    if let Some(local) = env("LOCALAPPDATA") {
        folders.push(local.join(r"Programs\Cavea\Cavea.exe"));
    }
    find_program_in(
        "Cavea.exe",
        configured,
        std::env::var_os("PATH").as_deref(),
        &folders,
    )
}

/// The program `streamlink.exe`: the configured one, else the first on PATH, else in its
/// default install folders.
pub fn find_streamlink(configured: Option<&str>) -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut folders = Vec::new();
    for base in [env("ProgramFiles"), env("ProgramFiles(x86)")]
        .into_iter()
        .flatten()
    {
        folders.push(base.join(r"Streamlink\bin\streamlink.exe"));
    }
    if let Some(local) = env("LOCALAPPDATA") {
        folders.push(local.join(r"Programs\Streamlink\bin\streamlink.exe"));
    }
    find_streamlink_in(configured, std::env::var_os("PATH").as_deref(), &folders)
}

/// [`find_streamlink`] with the PATH and the default locations given (tests).
pub fn find_streamlink_in(
    configured: Option<&str>,
    path_var: Option<&OsStr>,
    defaults: &[PathBuf],
) -> Option<PathBuf> {
    find_program_in("streamlink.exe", configured, path_var, defaults)
}

/// The program `file`: `configured` if it is a full path to an existing `.exe`, else the first
/// on PATH, else the first of `defaults` that exists.
pub fn find_program_in(
    file: &str,
    configured: Option<&str>,
    path_var: Option<&OsStr>,
    defaults: &[PathBuf],
) -> Option<PathBuf> {
    let is_exe = |p: &Path| {
        p.is_absolute()
            && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            && p.is_file()
    };
    if let Some(c) = configured.map(str::trim).filter(|c| !c.is_empty()) {
        let p = PathBuf::from(c);
        if is_exe(&p) {
            return Some(p);
        }
    }
    path_var
        .map(std::env::split_paths)
        .into_iter()
        .flatten()
        .filter(|d| d.is_absolute())
        .map(|d| d.join(file))
        .chain(defaults.iter().cloned())
        .find(|p| is_exe(p))
}

/// A Twitch account: search provider (no status source).
pub struct Twitch {
    cfg: TwitchConfig,
    ctx: Ctx,
    api: Http,
    id: Http,
    target: String,
    /// See [`sign_in_lock`].
    lock: Arc<tokio::sync::Mutex<()>>,
    cache: Cache<Inventory>,
    /// Profile picture (https address) by user id.
    avatars: Mutex<HashMap<String, String>>,
    /// When Twitch last confirmed the token (see [`VALIDATE_EVERY`]).
    validated: Mutex<Option<std::time::Instant>>,
    /// Channels a fresh list just showed offline, and when: Enter on one of them again within
    /// the cache time does not ask Twitch again.
    offline: Mutex<HashMap<String, std::time::Instant>>,
    streamlink: Option<PathBuf>,
    cavea: Option<PathBuf>,
    chatterino: Option<PathBuf>,
    /// Set by the app ([`Twitch::set_desktop`]); without it only the engine's actions work.
    desktop: Mutex<Option<Arc<dyn Desktop>>>,
}

/// The programs a provider opens channels with (each `None` when not found).
#[derive(Debug, Clone, Default)]
pub struct Programs {
    pub streamlink: Option<PathBuf>,
    pub cavea: Option<PathBuf>,
    pub chatterino: Option<PathBuf>,
}

impl std::fmt::Debug for Twitch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Twitch")
            .field("name", &self.cfg.name)
            .field("streamlink", &self.streamlink)
            .field("cavea", &self.cavea)
            .finish_non_exhaustive()
    }
}

impl Twitch {
    /// The provider of an entry, with every program looked for on this PC.
    pub fn new(cfg: TwitchConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let programs = Programs {
            streamlink: find_streamlink(cfg.streamlink.as_deref()),
            cavea: find_cavea(cfg.cavea.as_deref()),
            chatterino: find_chatterino(cfg.chatterino.as_deref()),
        };
        Self::with_players(cfg, ctx, &Endpoints::twitch()?, programs)
    }

    /// With other addresses and a given Streamlink (tests); Chatterino is looked for, Cavea is
    /// taken as missing (an installed Cavea would add an action to every result).
    pub fn with_endpoints(
        cfg: TwitchConfig,
        ctx: Ctx,
        endpoints: &Endpoints,
        streamlink: Option<PathBuf>,
    ) -> Result<Arc<Self>, ProviderError> {
        let chatterino = find_chatterino(cfg.chatterino.as_deref());
        Self::with_programs(cfg, ctx, endpoints, streamlink, chatterino)
    }

    /// With other addresses and given Streamlink and Chatterino (tests); Cavea is taken as
    /// missing, so the result does not depend on what is installed here.
    pub fn with_programs(
        cfg: TwitchConfig,
        ctx: Ctx,
        endpoints: &Endpoints,
        streamlink: Option<PathBuf>,
        chatterino: Option<PathBuf>,
    ) -> Result<Arc<Self>, ProviderError> {
        Self::with_players(
            cfg,
            ctx,
            endpoints,
            Programs {
                streamlink,
                cavea: None,
                chatterino,
            },
        )
    }

    /// With other addresses and all programs given (tests; [`Twitch::new`] looks them up).
    pub fn with_players(
        cfg: TwitchConfig,
        ctx: Ctx,
        endpoints: &Endpoints,
        programs: Programs,
    ) -> Result<Arc<Self>, ProviderError> {
        let Programs {
            streamlink,
            cavea,
            chatterino,
        } = programs;
        let api = client(&cfg, &endpoints.api)?;
        let id = client(&cfg, &endpoints.id)?;
        let target = credential_target(&cfg.name);
        Ok(Arc::new(Self {
            lock: sign_in_lock(&target),
            target,
            cfg,
            ctx,
            api,
            id,
            cache: Cache::new(KIND.inventory_ttl),
            avatars: Mutex::new(HashMap::new()),
            validated: Mutex::new(None),
            offline: Mutex::new(HashMap::new()),
            streamlink,
            cavea,
            chatterino,
            desktop: Mutex::new(None),
        }))
    }

    /// Hands the provider the desktop for a combined Enter and Chatterino.
    pub fn set_desktop(&self, desktop: Arc<dyn Desktop>) {
        *self.desktop.lock() = Some(desktop);
    }

    fn desktop(&self) -> Result<Arc<dyn Desktop>, ProviderError> {
        self.desktop
            .lock()
            .clone()
            .ok_or_else(|| ProviderError::unsupported("Twitch: no desktop to open things with"))
    }

    /// The player that opens the channel for `wanted`: the browser when the program is not
    /// found.
    fn player(&self, wanted: TwitchPlayer) -> TwitchPlayer {
        match wanted {
            TwitchPlayer::Streamlink if self.streamlink.is_none() => TwitchPlayer::Browser,
            TwitchPlayer::Cavea if self.cavea.is_none() => TwitchPlayer::Browser,
            other => other,
        }
    }

    /// The player of Enter.
    fn enter_player(&self) -> TwitchPlayer {
        self.player(self.cfg.open_with)
    }

    /// Whether Enter does more than open the page (Streamlink, Cavea, a chat): then the provider
    /// runs it ("watch").
    fn combined(&self) -> bool {
        self.enter_player() != TwitchPlayer::Browser || self.cfg.chat != TwitchChat::None
    }

    /// The id of the action that opens the channel in `wanted` (see the module docs).
    fn action_for(&self, wanted: TwitchPlayer) -> &'static str {
        let player = self.player(wanted);
        if player == self.enter_player() {
            return if self.combined() { "watch" } else { "open" };
        }
        match player {
            TwitchPlayer::Browser => "browser",
            TwitchPlayer::Streamlink => "streamlink",
            TwitchPlayer::Cavea => "cavea",
        }
    }

    /// The actions of the ways to open a channel that the entry sets.
    fn gestures(&self) -> Gestures {
        let target = |p: Option<TwitchPlayer>| p.map(|p| self.action_for(p).to_owned());
        Gestures {
            click: target(self.cfg.click),
            middle_click: target(self.cfg.middle_click),
            ctrl_enter: target(self.cfg.ctrl_enter),
            shift_enter: target(self.cfg.shift_enter),
        }
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// The Client ID: from the entry, else from the standard entry of the Credential Manager.
    async fn client_id(&self) -> Result<String, ProviderError> {
        resolve_client_id(&self.cfg, &self.ctx).await
    }

    /// The account's id and a valid access token. `refused` is a token Twitch did not accept:
    /// unless the Credential Manager holds another one by now (renewed by another instance, or
    /// a new sign-in), it is renewed. The Credential Manager is read every time, so a sign-in or
    /// sign-out in the settings window counts at once.
    async fn session(
        &self,
        refused: Option<&SecretString>,
    ) -> Result<(String, SecretString), ProviderError> {
        let _one = self.lock.lock().await;
        let Some(s) = Session::read(&self.ctx, &self.target)? else {
            // Signed out: the list of the account that was signed in is not shown any more.
            self.cache.invalidate();
            return Err(signed_out(&self.ctx, false));
        };
        let refused = refused.is_some_and(|r| *r == s.access);
        let s = if refused || s.expires_at - now_secs() < RENEW_BEFORE_SECS {
            self.renew(&s).await?
        } else {
            s
        };
        Ok((s.user_id, s.access))
    }

    /// Renews the token (the caller holds the lock).
    async fn renew(&self, s: &Session) -> Result<Session, ProviderError> {
        let client_id = self.client_id().await?;
        // Another Client ID than at sign-in: Twitch would refuse the refresh token and the sign-in
        // would be gone. It stays, nothing is sent; with the old Client ID back it works again.
        if s.client_id.as_deref().is_some_and(|old| old != client_id) {
            return Err(ProviderError::new(
                ProviderErrorKind::Unauthorized,
                self.ctx.tr(
                    "Die Twitch-Client-ID ist eine andere als bei der Anmeldung; in den Einstellungen unter Integrationen neu anmelden oder die frühere Client-ID wieder eintragen",
                    "The Twitch Client ID differs from the one at sign-in; sign in again in the settings under Integrations or restore the earlier Client ID",
                ),
            )
            .with_code("twitch-signed-out"));
        }
        self.id.set_secret("refresh_token", s.refresh.expose());
        let req = self.id.post("token")?.form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", s.refresh.expose()),
            ("client_id", client_id.as_str()),
        ]);
        match self.id.json::<TokenResponse>(req).await {
            Ok(t) => {
                let next = Session {
                    user_id: s.user_id.clone(),
                    login: s.login.clone(),
                    access: t.access_token,
                    refresh: t.refresh_token,
                    expires_at: now_secs() + t.expires_in,
                    client_id: Some(client_id),
                };
                next.write(&self.ctx, &self.target)?;
                *self.validated.lock() = None;
                Ok(next)
            }
            // A refresh token that is used up or revoked: only a new sign-in helps. The entry
            // goes, so nothing asks Twitch with it again and the settings window offers to sign
            // in.
            Err(e) if matches!(e.http_status(), Some(400 | 401)) => {
                tracing::debug!(error = %e, "Twitch refresh token refused");
                if let Err(e) = self.ctx.secrets.store().delete(&self.target) {
                    tracing::warn!(error = %e, "expired Twitch sign-in not removed");
                }
                self.cache.invalidate();
                Err(signed_out(&self.ctx, true))
            }
            Err(e) => Err(e.into()),
        }
    }

    async fn get<T: serde::de::DeserializeOwned>(
        &self,
        url: Url,
        token: &SecretString,
        client_id: &str,
    ) -> Result<T, NetError> {
        let bearer = SecretString::new(format!("Bearer {}", token.expose()));
        let req = self
            .api
            .request_url(Method::GET, url)
            .header("Client-Id", client_id)
            .header(header::ACCEPT, "application/json");
        let req = self
            .api
            .secret_header(req, "Authorization", bearer.expose())?;
        self.api.json(req).await
    }

    /// Asks Twitch who the token belongs to.
    async fn ask_validate(&self, token: &SecretString) -> Result<Validation, NetError> {
        let value = SecretString::new(format!("OAuth {}", token.expose()));
        let req = self.id.get("validate")?;
        let req = self
            .id
            .secret_header(req, "Authorization", value.expose())?;
        self.id.json::<Validation>(req).await
    }

    /// The followed channels that are live, page by page.
    async fn followed(
        &self,
        user: &str,
        token: &SecretString,
        client_id: &str,
    ) -> Result<Vec<Stream>, NetError> {
        let mut out = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut url = self.api.url("streams/followed")?;
            {
                let mut q = url.query_pairs_mut();
                q.append_pair("user_id", user);
                q.append_pair("first", PAGE_SIZE);
                if let Some(a) = &after {
                    q.append_pair("after", a);
                }
            }
            let page: Page<RawStream> = self.get(url, token, client_id).await?;
            out.extend(page.data.into_iter().filter_map(Stream::from_raw));
            match page
                .pagination
                .and_then(|p| p.cursor)
                .filter(|c| !c.is_empty())
            {
                Some(c) => after = Some(c),
                None => break,
            }
        }
        Ok(out)
    }

    /// Fetches the profile pictures not known yet; a failure only leaves them out.
    async fn load_avatars(&self, streams: &[Stream], token: &SecretString, client_id: &str) {
        let missing: Vec<String> = {
            let known = self.avatars.lock();
            streams
                .iter()
                .map(|s| s.user_id.clone())
                .filter(|id| !id.is_empty() && !known.contains_key(id))
                .collect()
        };
        for chunk in missing.chunks(100) {
            let Ok(mut url) = self.api.url("users") else {
                return;
            };
            {
                let mut q = url.query_pairs_mut();
                for id in chunk {
                    q.append_pair("id", id);
                }
            }
            match self.get::<Page<RawUser>>(url, token, client_id).await {
                Ok(page) => {
                    let mut known = self.avatars.lock();
                    if known.len() > MAX_AVATARS {
                        known.clear();
                    }
                    for u in page.data {
                        if let Some(img) = u.profile_image_url.filter(|i| i.starts_with("https://"))
                        {
                            known.insert(u.id, img);
                        }
                    }
                }
                Err(e) => {
                    tracing::debug!(error = %e, "Twitch profile pictures not readable");
                    return;
                }
            }
        }
    }

    /// A token that is valid and that Twitch confirmed within the last hour (`validate`, as
    /// Twitch asks of every app), with the account's id. A token Twitch refuses is renewed once.
    async fn checked_session(&self) -> Result<(String, SecretString, Validation), ProviderError> {
        let (user, token) = self.session(None).await?;
        match self.ask_validate(&token).await {
            Ok(v) => Ok((user, token, v)),
            Err(e) if e.kind() == ErrorKind::Unauthorized => {
                let (user, token) = self.session(Some(&token)).await?;
                let v = self.ask_validate(&token).await?;
                Ok((user, token, v))
            }
            Err(e) => Err(e.into()),
        }
    }

    async fn fetch(&self) -> Result<Inventory, ProviderError> {
        let due = self
            .validated
            .lock()
            .is_none_or(|t| t.elapsed() >= VALIDATE_EVERY);
        let (mut user, mut token) = self.session(None).await?;
        let client_id = self.client_id().await?;
        if due {
            match self.ask_validate(&token).await {
                Ok(_) => *self.validated.lock() = Some(std::time::Instant::now()),
                // Refused: renewed now (the list below tells whether the new one works).
                Err(e) if e.kind() == ErrorKind::Unauthorized => {
                    (user, token) = self.session(Some(&token)).await?;
                }
                // The check could not be made this time; the list is read all the same and
                // the check is tried with the next one.
                Err(e) => tracing::debug!(error = %e, "Twitch token not validated"),
            }
        }
        let streams = match self.followed(&user, &token, &client_id).await {
            // Refused before its time (revoked, or the clock is off): renewed once.
            Err(e) if e.kind() == ErrorKind::Unauthorized => {
                (user, token) = self.session(Some(&token)).await?;
                self.followed(&user, &token, &client_id).await?
            }
            other => other?,
        };
        self.load_avatars(&streams, &token, &client_id).await;
        Ok(Inventory { streams })
    }

    /// The live channels (cached).
    pub async fn inventory(&self) -> Result<Arc<Inventory>, ProviderError> {
        self.cache.get(|| self.fetch()).await
    }

    /// The connection check of the settings window: signed in, and the list readable.
    pub async fn check(&self) -> Result<Vec<Check>, ProviderError> {
        let ctx = &self.ctx;
        let (_, _, who) = self.checked_session().await?;
        let inv = self.cache.get_fresh(|| self.fetch()).await?;
        Ok(vec![
            Check::new("sign-in", ctx.tr("Anmeldung", "Sign-in"), Health::Ok).detail(format!(
                "{} {}",
                ctx.tr("angemeldet als", "signed in as"),
                who.login
            )),
            Check::new(
                "followed",
                ctx.tr("Gefolgte Kanäle", "Followed channels"),
                Health::Ok,
            )
            .detail(format!("{} live", inv.streams.len())),
        ])
    }

    fn item(&self, s: &Stream, now: DateTime<Utc>) -> Item {
        let ctx = &self.ctx;
        let url = channel_url(&s.login);
        let subtitle = match (&s.game, &s.title) {
            (Some(g), Some(t)) => format!("{g} · {t}"),
            (Some(x), None) | (None, Some(x)) => x.clone(),
            (None, None) => url.clone(),
        };
        let icon = self.avatars.lock().get(&s.user_id).map_or_else(
            || Icon::Builtin(KIND.icon.to_owned()),
            |u| Icon::Url(u.clone()),
        );
        let mut item = Item::new(s.login.clone(), s.name.clone())
            .subtitle(subtitle)
            .icon(icon)
            .badge(Badge::new(viewers_text(s.viewers, ctx), Tone::Neutral));
        for a in self.actions(&s.login) {
            item = item.action(a);
        }
        item = item.gestures(self.gestures()).keyword(s.login.clone());
        if let Some(g) = &s.game {
            item = item.keyword(g.clone());
        }
        for t in &s.tags {
            item = item.keyword(t.clone());
        }
        let mut rows = vec![(ctx.tr("Kanal", "Channel").to_owned(), url)];
        let mut row = |k: &str, v: Option<String>| {
            if let Some(v) = v {
                rows.push((k.to_owned(), v));
            }
        };
        row(ctx.tr("Kategorie", "Category"), s.game.clone());
        row(ctx.tr("Titel", "Title"), s.title.clone());
        row(
            ctx.tr("Zuschauer", "Viewers"),
            Some(grouped(s.viewers, ctx.german)),
        );
        row(
            ctx.tr("Live seit", "Live for"),
            s.started_at.map(|t| live_for(t, now)),
        );
        row(ctx.tr("Sprache", "Language"), s.language.clone());
        row("Tags", (!s.tags.is_empty()).then(|| s.tags.join(", ")));
        if s.mature {
            row(
                ctx.tr("Hinweis", "Note"),
                Some(ctx.tr("ab 18", "mature content").to_owned()),
            );
        }
        item.preview(Preview::Table(rows))
    }

    /// The actions of a channel, as the entry sets them now: Enter first, the page alone one
    /// action away, then the players found here. Used by the search and for results of the recent
    /// list ([`Provider::refresh`]); [`Twitch::gestures`] names the actions of the other ways.
    fn actions(&self, login: &str) -> Vec<Action> {
        let ctx = &self.ctx;
        let url = channel_url(login);
        let mut out = Vec::new();
        if self.combined() {
            out.push(Action::invoke(
                "watch",
                ctx.tr("Öffnen", "Open"),
                Risk::Safe,
                serde_json::Value::Null,
            ));
            out.push(Action::new(
                "browser",
                ctx.tr("Im Browser öffnen", "Open in browser"),
                Risk::Safe,
                ActionKind::Open {
                    target: url.clone(),
                },
            ));
        } else {
            out.push(Action::open(url.clone()));
        }
        if self.streamlink.is_some() {
            out.push(Action::invoke(
                "streamlink",
                ctx.tr("In Streamlink öffnen", "Open in Streamlink"),
                Risk::Safe,
                serde_json::Value::Null,
            ));
        }
        // With Enter on Cavea, "watch" does exactly this.
        if self.cavea.is_some() && self.enter_player() != TwitchPlayer::Cavea {
            out.push(Action::invoke(
                "cavea",
                ctx.tr("In Cavea öffnen", "Open in Cavea"),
                Risk::Safe,
                serde_json::Value::Null,
            ));
        }
        out.push(if self.cfg.chat == TwitchChat::Chatterino {
            Action::invoke(
                "chat",
                ctx.tr("Chat in Chatterino öffnen", "Open chat in Chatterino"),
                Risk::Safe,
                serde_json::Value::Null,
            )
        } else {
            Action::new(
                "chat",
                ctx.tr("Chat öffnen", "Open chat"),
                Risk::Safe,
                ActionKind::Open {
                    target: chat_url(login),
                },
            )
        });
        out.push(Action::copy(
            "copy-url",
            ctx.tr("Adresse kopieren", "Copy address"),
            url,
        ));
        out
    }

    /// Only channels that are live, with a name Twitch issues, are handed on. A channel missing
    /// from the list Scry has (a result of the recent list, or the list is older) is looked for
    /// in a fresh one.
    async fn listed(&self, login: &str) -> Result<(), ProviderError> {
        let ctx = &self.ctx;
        if !valid_login(login) {
            return Err(ProviderError::invalid(format!(
                "{login:?} {}",
                ctx.tr("ist kein Twitch-Kanal", "is no Twitch channel")
            )));
        }
        let live = |inv: &Inventory| inv.streams.iter().any(|s| s.login == login);
        if self.cache.last().is_some_and(|inv| live(&inv)) {
            return Ok(());
        }
        let not_live = || {
            ProviderError::invalid(format!(
                "{login} {}",
                ctx.tr("ist gerade nicht live", "is not live right now")
            ))
        };
        // Shown offline by a fresh list a moment ago: not asked again.
        let recently = self
            .offline
            .lock()
            .get(login)
            .is_some_and(|at| at.elapsed() < KIND.inventory_ttl);
        if recently {
            return Err(not_live());
        }
        // Asked now: a channel may have gone live since the list was read.
        if live(&*self.cache.get_fresh(|| self.fetch()).await?) {
            self.offline.lock().remove(login);
            Ok(())
        } else {
            let mut offline = self.offline.lock();
            offline.retain(|_, at| at.elapsed() < KIND.inventory_ttl);
            offline.insert(login.to_owned(), std::time::Instant::now());
            Err(not_live())
        }
    }

    /// Plays a channel of the current list with Streamlink.
    async fn streamlink(&self, login: &str) -> Result<ActionOutcome, ProviderError> {
        let ctx = &self.ctx;
        let Some(program) = &self.streamlink else {
            return Err(ProviderError::unsupported(ctx.tr(
                "Streamlink wurde nicht gefunden; installieren oder den Pfad in den Einstellungen angeben",
                "Streamlink was not found; install it or set its path in the settings",
            )));
        };
        self.listed(login).await?;
        run_streamlink(program, &channel_url(login), ctx).await
    }

    /// Opens a channel of the current list in Cavea.
    async fn cavea(&self, login: &str) -> Result<ActionOutcome, ProviderError> {
        let ctx = &self.ctx;
        let Some(program) = &self.cavea else {
            return Err(ProviderError::unsupported(ctx.tr(
                "Cavea wurde nicht gefunden; installieren oder den Pfad in den Einstellungen angeben",
                "Cavea was not found; install it or set its path in the settings",
            )));
        };
        self.listed(login).await?;
        run_cavea(program, login, ctx)
    }

    /// Enter as set in the entry: the channel (browser, Streamlink or Cavea), then the chat
    /// (not with Cavea, which shows it itself).
    async fn watch(&self, login: &str) -> Result<ActionOutcome, ProviderError> {
        self.listed(login).await?;
        let ctx = &self.ctx;
        let player = self.enter_player();
        let opened = match (player, &self.streamlink, &self.cavea) {
            (TwitchPlayer::Streamlink, Some(program), _) => {
                run_streamlink(program, &channel_url(login), ctx).await
            }
            (TwitchPlayer::Cavea, _, Some(program)) => run_cavea(program, login, ctx),
            _ => self
                .desktop()?
                .open(&channel_url(login))
                .map(|()| ActionOutcome::closed())
                .map_err(ProviderError::failed),
        }?;
        if player == TwitchPlayer::Cavea {
            return Ok(opened);
        }
        match self.cfg.chat {
            TwitchChat::None => Ok(opened),
            TwitchChat::Browser => self
                .desktop()?
                .open(&chat_url(login))
                .map(|()| opened)
                .map_err(|e| ProviderError::failed(format!("{}: {e}", ctx.tr("Chat", "Chat")))),
            TwitchChat::Chatterino => self.open_chatterino(login, &self.desktop()?).await,
        }
    }

    /// The chat of a listed channel in Chatterino.
    async fn chat(&self, login: &str) -> Result<ActionOutcome, ProviderError> {
        self.listed(login).await?;
        let desktop = self.desktop()?;
        self.open_chatterino(login, &desktop).await
    }

    /// Starts Chatterino with the channel; a running one is brought to the front and the
    /// channel name put on the clipboard (Chatterino takes no channel from outside while it
    /// runs, and a second start would be a second Chatterino).
    async fn open_chatterino(
        &self,
        login: &str,
        desktop: &Arc<dyn Desktop>,
    ) -> Result<ActionOutcome, ProviderError> {
        let ctx = &self.ctx;
        let Some(program) = self.chatterino.clone() else {
            return Err(ProviderError::unsupported(ctx.tr(
                "Chatterino wurde nicht gefunden; installieren oder den Pfad in den Einstellungen angeben",
                "Chatterino was not found; install it or set its path in the settings",
            )));
        };
        let d = Arc::clone(desktop);
        let probe = program.clone();
        let running = tokio::task::spawn_blocking(move || d.bring_to_front(&probe))
            .await
            .map_err(|e| ProviderError::failed(format!("Chatterino: {e}")))?
            .map_err(|e| ProviderError::failed(format!("Chatterino: {e}")))?;
        if running == Running::No {
            let mut cmd = std::process::Command::new(&program);
            cmd.arg("--activate")
                .arg(format!("t:{login}"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            cmd.spawn().map_err(|e| {
                ProviderError::failed(format!(
                    "{} {}: {e}",
                    ctx.tr("Chatterino startet nicht", "Chatterino does not start"),
                    program.display()
                ))
            })?;
            return Ok(ActionOutcome::closed());
        }
        desktop
            .copy(login)
            .map_err(|e| ProviderError::failed(format!("Chatterino: {e}")))?;
        Ok(ActionOutcome {
            message: Some(
                if running == Running::Front {
                    ctx.tr(
                        "Chatterino ist vorn; der Kanalname liegt in der Zwischenablage",
                        "Chatterino is in front; the channel name is on the clipboard",
                    )
                } else {
                    ctx.tr(
                        "Chatterino läuft; der Kanalname liegt in der Zwischenablage",
                        "Chatterino is running; the channel name is on the clipboard",
                    )
                }
                .to_owned(),
            ),
            ..ActionOutcome::closed()
        })
    }
}

/// Starts Streamlink without a console window and watches it for [`STREAMLINK_GRACE`]: ending
/// in that time is reported with the end of its output.
async fn run_streamlink(
    program: &Path,
    url: &str,
    ctx: &Ctx,
) -> Result<ActionOutcome, ProviderError> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.arg(url)
        .arg("best")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(false);
    #[cfg(windows)]
    {
        /// `CREATE_NO_WINDOW`: Streamlink is a console program; its player opens a window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| {
        ProviderError::failed(format!(
            "{} {}: {e}",
            ctx.tr("Streamlink startet nicht", "Streamlink does not start"),
            program.display()
        ))
    })?;
    // Its output is read all the time (a full pipe would stop it); the end is kept.
    let tail = Arc::new(Mutex::new(String::new()));
    if let Some(out) = child.stdout.take() {
        tokio::spawn(keep_tail(out, tail.clone()));
    }
    if let Some(err) = child.stderr.take() {
        tokio::spawn(keep_tail(err, tail.clone()));
    }
    match tokio::time::timeout(STREAMLINK_GRACE, child.wait()).await {
        // Still running: the player is open.
        Err(_) => Ok(ActionOutcome::closed()),
        Ok(Ok(status)) if status.success() => Ok(ActionOutcome::closed()),
        Ok(Ok(status)) => {
            // Let the readers take the last lines.
            tokio::time::sleep(Duration::from_millis(100)).await;
            let said = tail.lock().trim().to_owned();
            let code = status
                .code()
                .map_or_else(String::new, |c| format!(" ({c})"));
            Err(ProviderError::failed(if said.is_empty() {
                format!(
                    "{}{code}",
                    ctx.tr("Streamlink hat sich beendet", "Streamlink ended")
                )
            } else {
                format!(
                    "{}{code}: {said}",
                    ctx.tr("Streamlink hat sich beendet", "Streamlink ended")
                )
            }))
        }
        Ok(Err(e)) => Err(ProviderError::failed(format!("Streamlink: {e}"))),
    }
}

/// The command that opens `login` in Cavea: `Cavea.exe --kanal <login>`.
fn cavea_command(program: &Path, login: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    cmd.arg("--kanal")
        .arg(login)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

/// Starts Cavea with the channel and does not wait for it: a running Cavea takes the channel
/// over and the new start ends at once, a new one keeps running. Scry is in front when this runs,
/// so Cavea may bring its window to the front.
fn run_cavea(program: &Path, login: &str, ctx: &Ctx) -> Result<ActionOutcome, ProviderError> {
    cavea_command(program, login)
        .spawn()
        .map(|_started| ActionOutcome::closed())
        .map_err(|e| {
            ProviderError::failed(format!(
                "{} {}: {e}",
                ctx.tr("Cavea startet nicht", "Cavea does not start"),
                program.display()
            ))
        })
}

/// Reads `from` to its end and keeps the last line that says something. Lines are bytes: a
/// console program may write in the console's code page, which is no UTF-8 (a German "ö"); such
/// a line is kept with replacement characters instead of ending the reading.
async fn keep_tail<R: AsyncRead + Unpin>(from: R, tail: Arc<Mutex<String>>) {
    let mut reader = BufReader::new(from);
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let text = String::from_utf8_lossy(&line);
                let text = text.trim();
                if !text.is_empty() {
                    *tail.lock() = scry_common::redact::truncate(text, STREAMLINK_TAIL);
                }
            }
        }
    }
}

/// The search provider of a Twitch account.
#[derive(Debug, Clone)]
pub struct TwitchProvider(pub Arc<Twitch>);

#[async_trait]
impl Provider for TwitchProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let t = &self.0;
        let inv = t.inventory().await?;
        let now = Utc::now();
        let count = inv.streams.len().max(1) as f32;
        let items = inv
            .streams
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut item = t.item(s, now);
                // Only the keyword: Twitch's order (most viewers first) is kept. With a text,
                // the usual matching ranks and drops.
                if query.text.trim().is_empty() {
                    item.relevance = Some(1.0 - i as f32 / count / 2.0);
                }
                item
            })
            .collect();
        Ok(common::mark_stale(items, t.cache.stale(), &t.ctx))
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        _args: &serde_json::Value,
    ) -> Result<ActionOutcome, ProviderError> {
        match command {
            "streamlink" => self.0.streamlink(item_id).await,
            "cavea" => self.0.cavea(item_id).await,
            "watch" => self.0.watch(item_id).await,
            "chat" => self.0.chat(item_id).await,
            _ => Err(ProviderError::unsupported(format!(
                "{} {command:?}",
                self.0
                    .ctx
                    .tr("Twitch kennt die Aktion nicht:", "Twitch has no action")
            ))),
        }
    }

    /// A channel of the recent list gets the actions the entry sets now (what Enter does may
    /// have changed since it was used).
    fn refresh(&self, item_id: &str, mut item: Item) -> Item {
        if valid_login(item_id) {
            item.actions = self.0.actions(item_id);
            item.gestures = self.0.gestures();
            // The viewers of then; whether the channel is live now shows when it is opened.
            item.badges.clear();
        }
        item
    }
}

/// A sign-in waiting for the user to confirm the code on Twitch.
pub struct PendingSignIn {
    device_code: SecretString,
    /// The code the user confirms ("ABCD-EFGH").
    pub user_code: String,
    /// Where to confirm it (an https address on twitch.tv, with the code filled in).
    pub verification_uri: String,
    pub expires_at: Instant,
    interval: Duration,
}

impl std::fmt::Debug for PendingSignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingSignIn")
            .field("user_code", &self.user_code)
            .field("verification_uri", &self.verification_uri)
            .finish_non_exhaustive()
    }
}

/// Whether `uri` is an https address on twitch.tv (the page Scry opens to confirm a code).
pub fn twitch_page(uri: &str) -> bool {
    Url::parse(uri).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str()
                .is_some_and(|h| h == "twitch.tv" || h.ends_with(".twitch.tv"))
    })
}

/// Asks Twitch for a code to sign in with (device code flow).
pub async fn start_sign_in(
    cfg: &TwitchConfig,
    ctx: &Ctx,
    endpoints: &Endpoints,
) -> Result<PendingSignIn, ProviderError> {
    let client_id = resolve_client_id(cfg, ctx).await?;
    let id = client(cfg, &endpoints.id)?;
    let req = id
        .post("device")?
        .form(&[("client_id", client_id.as_str()), ("scopes", SCOPE)]);
    let d: DeviceResponse = id.json(req).await?;
    if !twitch_page(&d.verification_uri) {
        return Err(ProviderError::failed(format!(
            "{} {}",
            ctx.tr(
                "Twitch nennt eine unerwartete Seite für den Code:",
                "Twitch named an unexpected page to confirm the code:"
            ),
            scry_common::redact::truncate(&d.verification_uri, 80)
        )));
    }
    Ok(PendingSignIn {
        device_code: d.device_code,
        user_code: d.user_code,
        verification_uri: d.verification_uri,
        expires_at: Instant::now() + Duration::from_secs(d.expires_in.clamp(60, 3600)),
        interval: Duration::from_secs(d.interval.unwrap_or(5).clamp(1, 60)),
    })
}

/// Waits until the user confirmed the code (or refused it, or it expired), then stores the
/// sign-in in the Credential Manager. Returns the account name. `cancelled` is asked before
/// every request.
pub async fn finish_sign_in(
    cfg: &TwitchConfig,
    ctx: &Ctx,
    endpoints: &Endpoints,
    pending: &PendingSignIn,
    cancelled: impl Fn() -> bool,
) -> Result<String, ProviderError> {
    let client_id = resolve_client_id(cfg, ctx).await?;
    let id = client(cfg, &endpoints.id)?;
    id.set_secret("device_code", pending.device_code.expose());
    let mut interval = pending.interval;
    let fail =
        |code: &str, de: &str, en: &str| ProviderError::failed(ctx.tr(de, en)).with_code(code);
    let cancel = || fail("cancelled", "Anmeldung abgebrochen", "Sign-in cancelled");
    loop {
        // Twitch's interval between two questions, looking for a cancel all the time.
        let next = Instant::now() + interval;
        while Instant::now() < next {
            if cancelled() {
                return Err(cancel());
            }
            tokio::time::sleep(CANCEL_CHECK.min(next - Instant::now())).await;
        }
        if cancelled() {
            return Err(cancel());
        }
        if Instant::now() >= pending.expires_at {
            return Err(fail(
                "twitch-code-expired",
                "Der Code ist abgelaufen; bitte erneut anmelden",
                "The code has expired; please sign in again",
            ));
        }
        let req = id.post("token")?.form(&[
            ("client_id", client_id.as_str()),
            ("scopes", SCOPE),
            ("device_code", pending.device_code.expose()),
            ("grant_type", DEVICE_GRANT),
        ]);
        match id.json::<TokenResponse>(req).await {
            Ok(t) => {
                let value = SecretString::new(format!("OAuth {}", t.access_token.expose()));
                let req = id.get("validate")?;
                let req = id.secret_header(req, "Authorization", value.expose())?;
                let who: Validation = id.json(req).await?;
                let session = Session {
                    user_id: who.user_id,
                    login: who.login,
                    access: t.access_token,
                    refresh: t.refresh_token,
                    expires_at: now_secs() + t.expires_in,
                    client_id: Some(client_id.clone()),
                };
                let target = credential_target(&cfg.name);
                let lock = sign_in_lock(&target);
                let _one = lock.lock().await;
                session.write(ctx, &target)?;
                return Ok(session.login);
            }
            Err(NetError::Status {
                status: 400,
                detail,
                ..
            }) => match detail.as_str() {
                "authorization_pending" => {}
                "slow_down" => interval += Duration::from_secs(5),
                "access_denied" => {
                    return Err(fail(
                        "twitch-denied",
                        "Die Anmeldung wurde auf Twitch abgelehnt",
                        "The sign-in was declined on Twitch",
                    ));
                }
                _ => {
                    return Err(fail(
                        "twitch-code-expired",
                        "Der Code ist nicht mehr gültig; bitte erneut anmelden",
                        "The code is no longer valid; please sign in again",
                    ));
                }
            },
            // Twitch did not answer this time: asked again after the interval.
            Err(e) if e.is_transient() => {
                tracing::debug!(error = %e, "Twitch sign-in: no answer, asking again");
            }
            Err(e) => return Err(e.into()),
        }
    }
}

/// Signs out: revokes the token at Twitch (if it answers) and deletes the entry. Returns
/// whether there was one.
pub async fn sign_out(
    cfg: &TwitchConfig,
    ctx: &Ctx,
    endpoints: &Endpoints,
) -> Result<bool, ProviderError> {
    let target = credential_target(&cfg.name);
    // Not while a renewal is under way: it would write the sign-in back.
    let lock = sign_in_lock(&target);
    let _one = lock.lock().await;
    let Some(s) = Session::read(ctx, &target).ok().flatten() else {
        return Ok(ctx.secrets.store().delete(&target)?);
    };
    // Without a Client ID nothing can be revoked; the entry goes all the same.
    let client_id = resolve_client_id(cfg, ctx).await;
    if let (Ok(id), Ok(client_id)) = (client(cfg, &endpoints.id), client_id) {
        id.set_secret("token", s.access.expose());
        id.register_secret(s.refresh.expose());
        // The access token, then the refresh token (Twitch may ignore the second).
        for token in [&s.access, &s.refresh] {
            let Ok(req) = id.post("revoke") else { break };
            let req = req.form(&[("client_id", client_id.as_str()), ("token", token.expose())]);
            if let Err(e) = id.send(req).await {
                tracing::debug!(error = %e, "Twitch token not revoked");
            }
        }
    }
    Ok(ctx.secrets.store().delete(&target)?)
}

/// The Client ID of an entry: its own, else the value of the standard entry in the Credential
/// Manager (`apps/windows/scry/oauth/CLIENT_ID`). A value that is no Client ID is refused, so
/// nothing odd ends up in a header or a form.
pub async fn resolve_client_id(cfg: &TwitchConfig, ctx: &Ctx) -> Result<String, ProviderError> {
    let own = cfg
        .client_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let id = ctx.credential_text(cfg, "client_id", own).await?;
    let id = id.trim();
    if valid_client_id(id) {
        return Ok(id.to_owned());
    }
    // Where the value came from, so it can be fixed there; the value itself is not repeated.
    let source = match own {
        Some(_) => None,
        None => scry_config::standard::default_source(KIND.key, &cfg.name, "client_id")
            .map(|s| s.target()),
    };
    Err(ProviderError::config(match source {
        Some(target) if ctx.german => format!(
            "Der Eintrag „{target}“ im Windows-Tresor enthält keine Twitch-Client-ID (Buchstaben und \
             Ziffern, von dev.twitch.tv)"
        ),
        Some(target) => format!(
            "The entry \"{target}\" in the Windows Credential Manager holds no Twitch Client ID \
             (letters and digits, from dev.twitch.tv)"
        ),
        None => ctx
            .tr(
                "Die Client-ID ist keine Twitch-Client-ID (Buchstaben und Ziffern, von dev.twitch.tv)",
                "The Client ID is no Twitch Client ID (letters and digits, from dev.twitch.tv)",
            )
            .to_owned(),
    }))
}

/// The account an instance is signed in with, from the Credential Manager (no request).
pub fn signed_in_as(cfg: &TwitchConfig, ctx: &Ctx) -> Option<String> {
    Session::read(ctx, &credential_target(&cfg.name))
        .ok()
        .flatten()
        .map(|s| s.login)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{
        body_string_contains, header as has_header, method, path, query_param,
    };
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn ctx(german: bool) -> Ctx {
        Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german,
        }
    }

    fn cfg() -> TwitchConfig {
        scry_config::load_str("[[integrations.twitch]]\nname = \"me\"\nclient_id = \"cid123\"\n")
            .config
            .integrations
            .twitch
            .remove(0)
    }

    fn endpoints(server: &MockServer) -> Endpoints {
        Endpoints {
            api: format!("{}/helix/", server.uri()).parse().unwrap(),
            id: format!("{}/oauth2/", server.uri()).parse().unwrap(),
        }
    }

    fn json(body: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
    }

    fn store(ctx: &Ctx, access: &str, refresh: &str, expires_in: i64) {
        Session {
            user_id: "42".into(),
            login: "viewer".into(),
            access: SecretString::new(access),
            refresh: SecretString::new(refresh),
            expires_at: now_secs() + expires_in,
            client_id: None,
        }
        .write(ctx, "scry/twitch/me")
        .unwrap();
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("tw {text}"),
            text: text.into(),
            keyword: Some("tw".into()),
            generation: 1,
        }
    }

    const STREAMS: &str = r#"{"data":[
        {"id":"1","user_id":"7","user_login":"somestreamer","user_name":"SomeStreamer","game_id":"1","game_name":"Factorio",
         "type":"live","title":"Building a megabase","viewer_count":12345,"started_at":"2026-10-16T10:00:00Z","language":"de",
         "thumbnail_url":"https://x/{width}x{height}.jpg","tags":["Deutsch","Chill"],"is_mature":false},
        {"id":"2","user_id":"8","user_login":"bad login","user_name":"Bad","viewer_count":1},
        {"id":"3","user_id":"9","user_login":"quiet_one","user_name":"","game_name":"","title":"Just chatting","viewer_count":1,"tags":null,"is_mature":true}
      ],"pagination":{}}"#;

    async fn mock_streams(server: &MockServer, token: &str) {
        Mock::given(method("GET"))
            .and(path("/helix/streams/followed"))
            .and(query_param("user_id", "42"))
            .and(has_header("Client-Id", "cid123"))
            .and(has_header(
                "Authorization",
                format!("Bearer {token}").as_str(),
            ))
            .respond_with(json(STREAMS))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path("/helix/users"))
            .respond_with(json(
                r#"{"data":[{"id":"7","profile_image_url":"https://static-cdn.example/7.png"},
                            {"id":"9","profile_image_url":"javascript:alert(1)"}]}"#,
            ))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn lists_the_live_followed_channels() {
        let server = MockServer::start().await;
        let ctx = ctx(true);
        store(&ctx, "access-1", "refresh-1", 3600);
        mock_streams(&server, "access-1").await;
        let t = Twitch::with_endpoints(cfg(), ctx, &endpoints(&server), None).unwrap();
        let p = TwitchProvider(t);
        let items = p.search(&q("")).await.unwrap();
        // The channel with a name Twitch would never issue is left out.
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["somestreamer", "quiet_one"]);
        let a = &items[0];
        assert_eq!(a.title, "SomeStreamer");
        assert_eq!(
            a.subtitle.as_deref(),
            Some("Factorio · Building a megabase")
        );
        assert_eq!(a.badges[0].text, "12.345 Zuschauer");
        assert_eq!(
            a.icon,
            Some(Icon::Url("https://static-cdn.example/7.png".into()))
        );
        let actions: Vec<_> = a.actions.iter().map(|x| x.id.as_str()).collect();
        // Without Streamlink no Streamlink action.
        assert_eq!(actions, ["open", "chat", "copy-url"]);
        assert_eq!(
            a.actions[0].kind,
            ActionKind::Open {
                target: "https://www.twitch.tv/somestreamer".into()
            }
        );
        assert!(a.keywords.iter().any(|k| k == "Chill"));
        assert!(a.actions.iter().all(|x| x.risk == Risk::Safe));
        // No display name: the login; an image that is no https address: the built-in icon.
        let b = &items[1];
        assert_eq!(b.title, "quiet_one");
        assert_eq!(b.icon, Some(Icon::Builtin("stream".into())));
        let Some(Preview::Table(rows)) = &b.preview else {
            panic!()
        };
        assert!(rows.iter().any(|(k, v)| k == "Hinweis" && v == "ab 18"));
        // Not a search without keyword and text.
        let none = p
            .search(&Query {
                raw: String::new(),
                text: String::new(),
                keyword: None,
                generation: 1,
            })
            .await
            .unwrap();
        assert!(none.is_empty());
    }

    #[tokio::test]
    async fn an_expiring_token_is_renewed_and_the_new_pair_stored() {
        let server = MockServer::start().await;
        let ctx = ctx(false);
        store(&ctx, "old-access", "old-refresh", 30);
        Mock::given(method("POST"))
            .and(path("/oauth2/token"))
            .and(body_string_contains("grant_type=refresh_token"))
            .and(body_string_contains("refresh_token=old-refresh"))
            .and(body_string_contains("client_id=cid123"))
            .respond_with(json(
                r#"{"access_token":"new-access","refresh_token":"new-refresh","expires_in":14000,"scope":["user:read:follows"],"token_type":"bearer"}"#,
            ))
            .expect(1)
            .mount(&server)
            .await;
        mock_streams(&server, "new-access").await;
        let t = Twitch::with_endpoints(cfg(), ctx.clone(), &endpoints(&server), None).unwrap();
        let inv = t.inventory().await.unwrap();
        assert_eq!(inv.streams.len(), 2);
        let s = Session::read(&ctx, "scry/twitch/me").unwrap().unwrap();
        assert_eq!(s.access.expose(), "new-access");
        assert_eq!(s.refresh.expose(), "new-refresh");
        assert!(s.expires_at > now_secs() + 13_000);
        assert_eq!(s.login, "viewer");
        // The renewed sign-in remembers its Client ID.
        assert_eq!(s.client_id.as_deref(), Some("cid123"));
    }

    #[tokio::test]
    async fn another_client_id_than_at_sign_in_keeps_the_sign_in_and_sends_nothing() {
        let server = MockServer::start().await;
        let ctx = ctx(true);
        Session {
            user_id: "42".into(),
            login: "viewer".into(),
            access: SecretString::new("old-access"),
            refresh: SecretString::new("old-refresh"),
            expires_at: now_secs() + 30,
            client_id: Some("othercid".into()),
        }
        .write(&ctx, "scry/twitch/me")
        .unwrap();
        let t = Twitch::with_endpoints(cfg(), ctx.clone(), &endpoints(&server), None).unwrap();
        let e = t.inventory().await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized);
        assert_eq!(e.code.as_deref(), Some("twitch-signed-out"));
        assert!(e.message.contains("Client-ID"), "{}", e.message);
        assert!(!e.message.contains("othercid"), "{}", e.message);
        // No refresh was sent (it would use up the token), and the sign-in is still there.
        assert!(server.received_requests().await.unwrap().is_empty());
        let s = Session::read(&ctx, "scry/twitch/me").unwrap().unwrap();
        assert_eq!(s.refresh.expose(), "old-refresh");
    }

    #[tokio::test]
    async fn a_refused_refresh_token_asks_for_a_new_sign_in() {
        let server = MockServer::start().await;
        let ctx = ctx(false);
        store(&ctx, "old-access", "used-refresh", 0);
        Mock::given(method("POST"))
            .and(path("/oauth2/token"))
            .respond_with(ResponseTemplate::new(400).set_body_raw(
                r#"{"status":400,"message":"Invalid refresh token"}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        let t = Twitch::with_endpoints(cfg(), ctx, &endpoints(&server), None).unwrap();
        let e = t.inventory().await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized);
        assert_eq!(e.code.as_deref(), Some("twitch-signed-out"));
        assert!(e.message.contains("expired"), "{}", e.message);
        assert!(!e.message.contains("used-refresh"), "{}", e.message);
    }

    #[tokio::test]
    async fn not_signed_in_is_said_and_a_refused_token_is_renewed_once() {
        let server = MockServer::start().await;
        let ctx = ctx(true);
        let t = Twitch::with_endpoints(cfg(), ctx.clone(), &endpoints(&server), None).unwrap();
        let e = t.inventory().await.unwrap_err();
        assert_eq!(e.code.as_deref(), Some("twitch-signed-out"));
        assert!(
            e.message.contains("Nicht bei Twitch angemeldet"),
            "{}",
            e.message
        );

        // Signed in meanwhile (settings window): counts at once. Twitch refuses the token
        // before its time; it is renewed once and the list read with the new one.
        store(&ctx, "revoked", "refresh-1", 3600);
        Mock::given(method("GET"))
            .and(path("/helix/streams/followed"))
            .and(has_header("Authorization", "Bearer revoked"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/oauth2/token"))
            .respond_with(json(
                r#"{"access_token":"fresh","refresh_token":"refresh-2","expires_in":14000}"#,
            ))
            .expect(1)
            .mount(&server)
            .await;
        mock_streams(&server, "fresh").await;
        assert_eq!(t.inventory().await.unwrap().streams.len(), 2);
    }

    #[tokio::test]
    async fn pages_are_followed_up_to_the_limit() {
        let server = MockServer::start().await;
        let ctx = ctx(false);
        store(&ctx, "a", "r", 3600);
        let page = |login: &str| {
            json(&format!(
                r#"{{"data":[{{"user_id":"1","user_login":"{login}","viewer_count":1}}],"pagination":{{"cursor":"next"}}}}"#
            ))
        };
        Mock::given(method("GET"))
            .and(path("/helix/streams/followed"))
            .and(query_param("after", "next"))
            .respond_with(page("later"))
            .with_priority(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/helix/streams/followed"))
            .respond_with(page("first"))
            .with_priority(10)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/helix/users"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let t = Twitch::with_endpoints(cfg(), ctx, &endpoints(&server), None).unwrap();
        let inv = t.inventory().await.unwrap();
        // The first page and four more, then the limit; pictures that fail are left out.
        assert_eq!(inv.streams.len(), MAX_PAGES);
        assert_eq!(inv.streams[0].login, "first");
        assert!(inv.streams[1..].iter().all(|s| s.login == "later"));
    }

    #[tokio::test]
    async fn sign_in_waits_for_the_confirmation_and_stores_the_account() {
        let server = MockServer::start().await;
        let ctx = ctx(false);
        Mock::given(method("POST"))
            .and(path("/oauth2/device"))
            .and(body_string_contains("client_id=cid123"))
            .and(body_string_contains("scopes=user%3Aread%3Afollows"))
            .respond_with(json(
                r#"{"device_code":"dev-secret","expires_in":1800,"interval":1,"user_code":"ABCD-EFGH",
                    "verification_uri":"https://www.twitch.tv/activate?public=true&device-code=ABCDEFGH"}"#,
            ))
            .mount(&server)
            .await;
        // Pending once, then granted.
        Mock::given(method("POST"))
            .and(path("/oauth2/token"))
            .and(body_string_contains("device_code=dev-secret"))
            .respond_with(ResponseTemplate::new(400).set_body_raw(
                r#"{"status":400,"message":"authorization_pending"}"#,
                "application/json",
            ))
            .up_to_n_times(1)
            .with_priority(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/oauth2/token"))
            .respond_with(json(
                r#"{"access_token":"granted","refresh_token":"refresh-0","expires_in":14000}"#,
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/oauth2/validate"))
            .and(has_header("Authorization", "OAuth granted"))
            .respond_with(json(r#"{"client_id":"cid123","login":"viewer","user_id":"42","scopes":["user:read:follows"],"expires_in":14000}"#))
            .mount(&server)
            .await;
        let e = endpoints(&server);
        let pending = start_sign_in(&cfg(), &ctx, &e).await.unwrap();
        assert_eq!(pending.user_code, "ABCD-EFGH");
        assert!(!format!("{pending:?}").contains("dev-secret"));
        let login = finish_sign_in(&cfg(), &ctx, &e, &pending, || false)
            .await
            .unwrap();
        assert_eq!(login, "viewer");
        assert_eq!(signed_in_as(&cfg(), &ctx).as_deref(), Some("viewer"));
        let s = Session::read(&ctx, "scry/twitch/me").unwrap().unwrap();
        assert_eq!(
            (s.user_id.as_str(), s.refresh.expose()),
            ("42", "refresh-0")
        );

        // Signing out revokes the token and removes the entry.
        Mock::given(method("POST"))
            .and(path("/oauth2/revoke"))
            .and(body_string_contains("token=granted"))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
        assert!(sign_out(&cfg(), &ctx, &e).await.unwrap());
        assert_eq!(signed_in_as(&cfg(), &ctx), None);
    }

    #[tokio::test]
    async fn a_declined_or_cancelled_sign_in_ends() {
        let server = MockServer::start().await;
        let ctx = ctx(true);
        Mock::given(method("POST"))
            .and(path("/oauth2/token"))
            .respond_with(ResponseTemplate::new(400).set_body_raw(
                r#"{"status":400,"message":"access_denied"}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        let pending = PendingSignIn {
            device_code: SecretString::new("dev"),
            user_code: "X".into(),
            verification_uri: "https://www.twitch.tv/activate".into(),
            expires_at: Instant::now() + Duration::from_secs(60),
            interval: Duration::from_millis(10),
        };
        let e = endpoints(&server);
        let declined = finish_sign_in(&cfg(), &ctx, &e, &pending, || false)
            .await
            .unwrap_err();
        assert_eq!(declined.code.as_deref(), Some("twitch-denied"));
        let cancelled = finish_sign_in(&cfg(), &ctx, &e, &pending, || true)
            .await
            .unwrap_err();
        assert_eq!(cancelled.code.as_deref(), Some("cancelled"));
        assert_eq!(signed_in_as(&cfg(), &ctx), None);
    }

    #[tokio::test]
    async fn an_unexpected_confirmation_page_is_refused() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/oauth2/device"))
            .respond_with(json(
                r#"{"device_code":"d","expires_in":1800,"interval":5,"user_code":"A","verification_uri":"https://evil.example/activate"}"#,
            ))
            .mount(&server)
            .await;
        assert!(
            start_sign_in(&cfg(), &ctx(false), &endpoints(&server))
                .await
                .is_err()
        );
        assert!(twitch_page("https://www.twitch.tv/activate?x=1"));
        assert!(twitch_page("https://twitch.tv/activate"));
        assert!(!twitch_page("http://www.twitch.tv/activate"));
        assert!(!twitch_page("https://twitch.tv.evil.example/"));
        assert!(!twitch_page("https://eviltwitch.tv/"));
    }

    #[tokio::test]
    async fn streamlink_plays_only_listed_channels() {
        let server = MockServer::start().await;
        let ctx = ctx(false);
        store(&ctx, "access-1", "refresh-1", 3600);
        mock_streams(&server, "access-1").await;
        let exe = std::env::temp_dir().join("scry-test-streamlink.exe");
        let t = Twitch::with_endpoints(cfg(), ctx, &endpoints(&server), Some(exe)).unwrap();
        let p = TwitchProvider(t.clone());
        let items = p.search(&q("")).await.unwrap();
        let actions: Vec<_> = items[0].actions.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(actions, ["open", "streamlink", "chat", "copy-url"]);
        // Only a channel of the list, with a name Twitch issues.
        for bad in ["not_listed", "bad login", "x&calc", "../x"] {
            let e = p
                .execute(bad, "streamlink", &serde_json::Value::Null)
                .await
                .unwrap_err();
            assert_eq!(e.kind, ProviderErrorKind::InvalidRequest, "{bad}");
        }
        assert_eq!(
            p.execute("somestreamer", "vm.stop", &serde_json::Value::Null)
                .await
                .unwrap_err()
                .kind,
            ProviderErrorKind::Unsupported
        );
        // A listed channel, but the program does not exist: a failure, not a panic.
        let e = p
            .execute("somestreamer", "streamlink", &serde_json::Value::Null)
            .await
            .unwrap_err();
        assert!(e.message.contains("does not start"), "{}", e.message);
    }

    #[test]
    fn streamlink_is_found_where_it_is_installed() {
        let dir = std::env::temp_dir().join(format!("scry-streamlink-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("streamlink.exe");
        std::fs::write(&exe, b"").unwrap();
        let other = dir.join("other.exe");
        std::fs::write(&other, b"").unwrap();
        let path = std::env::join_paths([bin.clone()]).unwrap();
        // Configured and present wins; else PATH; else the default folders.
        assert_eq!(
            find_streamlink_in(other.to_str(), Some(&path), &[]),
            Some(other.clone())
        );
        assert_eq!(
            find_streamlink_in(None, Some(&path), &[]),
            Some(exe.clone())
        );
        assert_eq!(
            find_streamlink_in(Some("streamlink.exe"), None, std::slice::from_ref(&exe)),
            Some(exe.clone())
        );
        assert_eq!(
            find_streamlink_in(None, None, &[dir.join("missing.exe")]),
            None
        );
        // A script is no program.
        let cmd = dir.join("streamlink.cmd");
        std::fs::write(&cmd, b"").unwrap();
        assert_eq!(find_streamlink_in(cmd.to_str(), None, &[]), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Records what the provider asks of the desktop; Chatterino runs as set.
    #[derive(Debug, Default)]
    struct FakeDesktop {
        calls: Mutex<Vec<String>>,
        running: Mutex<Option<Running>>,
    }

    impl Desktop for FakeDesktop {
        fn open(&self, url: &str) -> Result<(), String> {
            self.calls.lock().push(format!("open {url}"));
            Ok(())
        }
        fn copy(&self, text: &str) -> Result<(), String> {
            self.calls.lock().push(format!("copy {text}"));
            Ok(())
        }
        fn bring_to_front(&self, exe: &Path) -> Result<Running, String> {
            self.calls.lock().push(format!("front {}", exe.display()));
            Ok(self.running.lock().unwrap_or(Running::No))
        }
    }

    /// A provider with `extra` in its entry, its list read, and a fake desktop; Cavea is not
    /// there.
    async fn watching(
        extra: &str,
        streamlink: Option<PathBuf>,
        chatterino: Option<PathBuf>,
    ) -> (MockServer, TwitchProvider, Arc<FakeDesktop>) {
        let programs = Programs {
            streamlink,
            cavea: None,
            chatterino,
        };
        watching_with(extra, programs).await
    }

    /// Like [`watching`], with all programs given.
    async fn watching_with(
        extra: &str,
        programs: Programs,
    ) -> (MockServer, TwitchProvider, Arc<FakeDesktop>) {
        let server = MockServer::start().await;
        let ctx = ctx(false);
        store(&ctx, "access-1", "refresh-1", 3600);
        mock_streams(&server, "access-1").await;
        let cfg = scry_config::load_str(&format!(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"cid123\"\n{extra}"
        ))
        .config
        .integrations
        .twitch
        .remove(0);
        let t = Twitch::with_players(cfg, ctx, &endpoints(&server), programs).unwrap();
        let desktop = Arc::new(FakeDesktop::default());
        t.set_desktop(desktop.clone());
        let p = TwitchProvider(t);
        p.search(&q("")).await.unwrap();
        (server, p, desktop)
    }

    fn ids(p: &[Item]) -> Vec<&str> {
        p[0].actions.iter().map(|a| a.id.as_str()).collect()
    }

    #[tokio::test]
    async fn enter_opens_the_page_unless_more_is_set() {
        // Defaults: the page, the chat window in the browser one action away.
        let (_s, p, desktop) = watching("", None, None).await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(ids(&items), ["open", "chat", "copy-url"]);
        assert!(desktop.calls.lock().is_empty());
        // Streamlink chosen but not found: still the page.
        let (_s, p, _) = watching("open_with = \"streamlink\"\n", None, None).await;
        assert_eq!(
            ids(&p.search(&q("")).await.unwrap()),
            ["open", "chat", "copy-url"]
        );
    }

    #[tokio::test]
    async fn enter_opens_the_page_and_the_chat_in_the_browser() {
        let (_s, p, desktop) = watching("chat = \"browser\"\n", None, None).await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(ids(&items), ["watch", "browser", "chat", "copy-url"]);
        p.execute("somestreamer", "watch", &serde_json::Value::Null)
            .await
            .unwrap();
        assert_eq!(
            *desktop.calls.lock(),
            [
                "open https://www.twitch.tv/somestreamer",
                "open https://www.twitch.tv/popout/somestreamer/chat?popout="
            ]
        );
        // Only channels of the list.
        let e = p
            .execute("not_listed", "watch", &serde_json::Value::Null)
            .await
            .unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::InvalidRequest);
        assert_eq!(desktop.calls.lock().len(), 2);
    }

    #[tokio::test]
    async fn a_running_chatterino_is_brought_to_the_front_with_the_name_on_the_clipboard() {
        let exe = PathBuf::from(r"C:\Programs\Chatterino\chatterino.exe");
        let (_s, p, desktop) = watching("chat = \"chatterino\"\n", None, Some(exe.clone())).await;
        *desktop.running.lock() = Some(Running::Front);
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(ids(&items), ["watch", "browser", "chat", "copy-url"]);
        assert_eq!(items[0].actions[2].title, "Open chat in Chatterino");
        let done = p
            .execute("somestreamer", "watch", &serde_json::Value::Null)
            .await
            .unwrap();
        assert!(
            done.message.as_deref().unwrap_or("").contains("in front"),
            "{done:?}"
        );
        assert_eq!(
            *desktop.calls.lock(),
            [
                "open https://www.twitch.tv/somestreamer".to_owned(),
                format!("front {}", exe.display()),
                "copy somestreamer".to_owned()
            ]
        );
        // Running without a window: the name is copied all the same, nothing is started.
        *desktop.running.lock() = Some(Running::Hidden);
        let done = p
            .execute("somestreamer", "chat", &serde_json::Value::Null)
            .await
            .unwrap();
        assert!(
            done.message.as_deref().unwrap_or("").contains("is running"),
            "{done:?}"
        );
        assert_eq!(
            desktop.calls.lock().last().map(String::as_str),
            Some("copy somestreamer")
        );
    }

    #[tokio::test]
    async fn chatterino_that_does_not_run_is_started_with_the_channel() {
        // A program that is no Chatterino: starting it is all that is checked here.
        let missing = PathBuf::from(r"C:\nowhere\chatterino.exe");
        let (_s, p, desktop) = watching("chat = \"chatterino\"\n", None, Some(missing)).await;
        let e = p
            .execute("somestreamer", "chat", &serde_json::Value::Null)
            .await
            .unwrap_err();
        assert!(
            e.message.contains("Chatterino does not start"),
            "{}",
            e.message
        );
        // Asked whether it runs, nothing copied.
        assert!(desktop.calls.lock().iter().all(|c| c.starts_with("front ")));
        // Not found at all: said so.
        let (_s, p, _) = watching("chat = \"chatterino\"\n", None, None).await;
        let e = p
            .execute("somestreamer", "chat", &serde_json::Value::Null)
            .await
            .unwrap_err();
        assert!(
            e.message.contains("Chatterino was not found"),
            "{}",
            e.message
        );
    }

    #[tokio::test]
    async fn a_recent_channel_gets_todays_actions_and_works_without_a_search() {
        let server = MockServer::start().await;
        let ctx = ctx(false);
        store(&ctx, "access-1", "refresh-1", 3600);
        mock_streams(&server, "access-1").await;
        let cfg = scry_config::load_str(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"cid123\"\nchat = \"browser\"\n",
        )
        .config
        .integrations
        .twitch
        .remove(0);
        let t = Twitch::with_programs(cfg, ctx, &endpoints(&server), None, None).unwrap();
        let desktop = Arc::new(FakeDesktop::default());
        t.set_desktop(desktop.clone());
        let p = TwitchProvider(t);
        // The copy in the history was made when Enter opened the page.
        let old = Item::new("twitch.me:somestreamer", "SomeStreamer")
            .action(Action::open(channel_url("somestreamer")));
        let fresh = p.refresh("somestreamer", old);
        let ids: Vec<_> = fresh.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["watch", "browser", "chat", "copy-url"]);
        assert_eq!(fresh.title, "SomeStreamer");
        // Enter right away, without a search since Scry started: the list is read for it.
        p.execute("somestreamer", "watch", &serde_json::Value::Null)
            .await
            .unwrap();
        assert_eq!(
            desktop.calls.lock().first().map(String::as_str),
            Some("open https://www.twitch.tv/somestreamer")
        );
        // A channel that went offline says so.
        let e = p
            .execute("gone_offline", "watch", &serde_json::Value::Null)
            .await
            .unwrap_err();
        assert!(e.message.contains("is not live right now"), "{}", e.message);
        // Something that is no channel name keeps its copy and is refused.
        let odd = Item::new("twitch.me:a b", "x").action(Action::open("https://www.twitch.tv/"));
        assert_eq!(p.refresh("a b", odd.clone()), odd);
    }

    #[tokio::test]
    async fn without_a_desktop_enter_says_so() {
        let server = MockServer::start().await;
        let ctx = ctx(false);
        store(&ctx, "access-1", "refresh-1", 3600);
        mock_streams(&server, "access-1").await;
        let cfg = scry_config::load_str(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"cid123\"\nchat = \"browser\"\n",
        )
        .config
        .integrations
        .twitch
        .remove(0);
        let p = TwitchProvider(
            Twitch::with_programs(cfg, ctx, &endpoints(&server), None, None).unwrap(),
        );
        p.search(&q("")).await.unwrap();
        let e = p
            .execute("somestreamer", "watch", &serde_json::Value::Null)
            .await
            .unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unsupported);
    }

    /// A program that starts everywhere and ends at once: the test program itself, which refuses
    /// the unknown `--kanal`.
    fn starts() -> PathBuf {
        std::env::current_exe().unwrap()
    }

    #[test]
    fn cavea_gets_the_channel_as_its_start_parameter() {
        let cmd = cavea_command(
            Path::new(r"C:\Program Files\Cavea\Cavea.exe"),
            "somestreamer",
        );
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(args, ["--kanal", "somestreamer"]);
    }

    #[tokio::test]
    async fn cavea_opens_the_channel_next_to_enter() {
        let programs = Programs {
            cavea: Some(starts()),
            ..Programs::default()
        };
        let (_s, p, desktop) = watching_with("", programs).await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(ids(&items), ["open", "cavea", "chat", "copy-url"]);
        assert_eq!(items[0].actions[1].title, "Open in Cavea");
        p.execute("somestreamer", "cavea", &serde_json::Value::Null)
            .await
            .unwrap();
        // Cavea is started, nothing is opened in the browser.
        assert!(desktop.calls.lock().is_empty());
        // Only channels of the list.
        for bad in ["not_listed", "bad login", "x&calc"] {
            let e = p
                .execute(bad, "cavea", &serde_json::Value::Null)
                .await
                .unwrap_err();
            assert_eq!(e.kind, ProviderErrorKind::InvalidRequest, "{bad}");
        }
        // A program that does not start: a failure, not a panic.
        let programs = Programs {
            cavea: Some(PathBuf::from(r"C:\nowhere\Cavea.exe")),
            ..Programs::default()
        };
        let (_s, p, _) = watching_with("", programs).await;
        let e = p
            .execute("somestreamer", "cavea", &serde_json::Value::Null)
            .await
            .unwrap_err();
        assert!(e.message.contains("Cavea does not start"), "{}", e.message);
        // Not found: no action, and asked for anyway it says so.
        let (_s, p, _) = watching("", None, None).await;
        assert!(!ids(&p.search(&q("")).await.unwrap()).contains(&"cavea"));
        let e = p
            .execute("somestreamer", "cavea", &serde_json::Value::Null)
            .await
            .unwrap_err();
        assert!(e.message.contains("Cavea was not found"), "{}", e.message);
    }

    #[tokio::test]
    async fn enter_on_cavea_opens_the_channel_there_without_a_second_chat() {
        let programs = Programs {
            cavea: Some(starts()),
            ..Programs::default()
        };
        let (_s, p, desktop) =
            watching_with("open_with = \"cavea\"\nchat = \"browser\"\n", programs).await;
        let items = p.search(&q("")).await.unwrap();
        // "watch" is Cavea: no action of its own for it.
        assert_eq!(ids(&items), ["watch", "browser", "chat", "copy-url"]);
        p.execute("somestreamer", "watch", &serde_json::Value::Null)
            .await
            .unwrap();
        // Cavea shows the chat itself: no browser window for it.
        assert!(
            desktop.calls.lock().is_empty(),
            "{:?}",
            desktop.calls.lock()
        );
        // Chosen but not found: the page, as without a player.
        let (_s, p, desktop) = watching("open_with = \"cavea\"\n", None, None).await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(ids(&items), ["open", "chat", "copy-url"]);
        assert!(items[0].gestures.is_empty());
        assert!(desktop.calls.lock().is_empty());
    }

    #[tokio::test]
    async fn each_way_to_open_names_the_action_of_its_player() {
        // Nothing set: no gestures, the launcher keeps its defaults.
        let (_s, p, _) = watching("", None, None).await;
        assert!(p.search(&q("")).await.unwrap()[0].gestures.is_empty());

        let programs = Programs {
            streamlink: Some(starts()),
            cavea: Some(starts()),
            chatterino: None,
        };
        let (_s, p, _) = watching_with(
            "open_with = \"cavea\"\nchat = \"browser\"\nclick = \"cavea\"\n\
             middle_click = \"browser\"\nctrl_enter = \"browser\"\nshift_enter = \"streamlink\"\n",
            programs,
        )
        .await;
        let items = p.search(&q("")).await.unwrap();
        let g = &items[0].gestures;
        // The player of Enter: Enter's action; the others: their own.
        assert_eq!(g.click.as_deref(), Some("watch"));
        assert_eq!(g.middle_click.as_deref(), Some("browser"));
        assert_eq!(g.ctrl_enter.as_deref(), Some("browser"));
        assert_eq!(g.shift_enter.as_deref(), Some("streamlink"));
        let actions = ids(&items);
        for id in [&g.click, &g.middle_click, &g.ctrl_enter, &g.shift_enter]
            .into_iter()
            .flatten()
        {
            assert!(actions.contains(&id.as_str()), "{id} in {actions:?}");
        }
        // A result of the recent list gets them too.
        let old = Item::new("twitch.me:somestreamer", "SomeStreamer")
            .action(Action::open(channel_url("somestreamer")));
        assert_eq!(&p.refresh("somestreamer", old).gestures, g);

        // A player that is not found opens the page, like Enter without one.
        let (_s, p, _) = watching(
            "click = \"streamlink\"\nmiddle_click = \"cavea\"\nctrl_enter = \"browser\"\n",
            None,
            None,
        )
        .await;
        let g = p.search(&q("")).await.unwrap()[0].gestures.clone();
        assert_eq!(g.click.as_deref(), Some("open"));
        assert_eq!(g.middle_click.as_deref(), Some("open"));
        assert_eq!(g.ctrl_enter.as_deref(), Some("open"));
        assert_eq!(g.shift_enter, None);
    }

    #[tokio::test]
    async fn the_client_id_comes_from_the_standard_entry_when_the_entry_has_none() {
        let server = MockServer::start().await;
        let store_ = Arc::new(MemoryStore::default());
        let ctx = Ctx {
            secrets: Secrets::new(store_.clone(), None),
            german: false,
        };
        store(&ctx, "access-1", "refresh-1", 3600);
        mock_streams(&server, "access-1").await;
        let cfg = scry_config::load_str("[[integrations.twitch]]\nname = \"me\"\n")
            .config
            .integrations
            .twitch
            .remove(0);
        assert_eq!(cfg.client_id, None);
        // Missing: the entry is named, with the Vault path Castellan copies it from.
        let e = resolve_client_id(&cfg, &ctx).await.unwrap_err();
        assert_eq!(e.code.as_deref(), Some("missing"));
        assert!(
            e.message.contains("apps/windows/scry/oauth/CLIENT_ID")
                && e.message.contains("apps/windows/scry/oauth#CLIENT_ID"),
            "{}",
            e.message
        );
        let write = |value: &str| {
            store_
                .write_as(
                    "apps/windows/scry/oauth/CLIENT_ID",
                    &SecretString::new(value),
                    None,
                    "latinum",
                )
                .unwrap();
        };
        write("cid123\n");
        assert_eq!(resolve_client_id(&cfg, &ctx).await.unwrap(), "cid123");
        // The list is read with it.
        let t = Twitch::with_players(
            cfg.clone(),
            ctx.clone(),
            &endpoints(&server),
            Programs::default(),
        )
        .unwrap();
        assert_eq!(t.inventory().await.unwrap().streams.len(), 2);
        // Something that is no Client ID is refused, not sent.
        write("cid 123&x=1");
        let e = resolve_client_id(&cfg, &ctx).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Config);
        assert!(!e.message.contains("cid 123"), "{}", e.message);
        // The message names where the value comes from; the settings show an empty field.
        assert!(
            e.message.contains("apps/windows/scry/oauth/CLIENT_ID"),
            "{}",
            e.message
        );
        // Neither the list nor a due renewal sends it, and the sign-in stays.
        store(&ctx, "access-1", "refresh-1", 5);
        let before = server.received_requests().await.unwrap().len();
        let fresh = Twitch::with_players(
            cfg.clone(),
            ctx.clone(),
            &endpoints(&server),
            Programs::default(),
        )
        .unwrap();
        assert_eq!(
            fresh.inventory().await.unwrap_err().kind,
            ProviderErrorKind::Config
        );
        assert_eq!(server.received_requests().await.unwrap().len(), before);
        assert!(Session::read(&ctx, "scry/twitch/me").unwrap().is_some());
        // An own value that is no Client ID is named as the entry's own.
        let bad = scry_config::load_str("[[integrations.twitch]]\nname = \"me\"\n")
            .config
            .integrations
            .twitch
            .remove(0);
        let bad = TwitchConfig {
            client_id: Some("cid 123".into()),
            ..bad
        };
        let e = resolve_client_id(&bad, &ctx).await.unwrap_err();
        assert!(!e.message.contains("apps/windows"), "{}", e.message);
        // The entry's own wins.
        let own = scry_config::load_str(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \" own456 \"\n",
        )
        .config
        .integrations
        .twitch
        .remove(0);
        assert_eq!(resolve_client_id(&own, &ctx).await.unwrap(), "own456");
    }

    #[test]
    fn names_numbers_and_durations() {
        assert!(valid_login("some_streamer42"));
        for bad in ["", "Some", "a b", "a&b", "a/b", &"x".repeat(26)] {
            assert!(!valid_login(bad), "{bad}");
        }
        assert_eq!(grouped(0, true), "0");
        assert_eq!(grouped(999, true), "999");
        assert_eq!(grouped(1_234_567, true), "1.234.567");
        assert_eq!(grouped(12_345, false), "12,345");
        let t0 = DateTime::parse_from_rfc3339("2026-10-16T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(live_for(t0, t0 + chrono::TimeDelta::minutes(45)), "45 min");
        assert_eq!(live_for(t0, t0 + chrono::TimeDelta::minutes(125)), "2:05 h");
        assert_eq!(live_for(t0 + chrono::TimeDelta::minutes(5), t0), "0 min");
        assert_eq!(credential_target("me"), "scry/twitch/me");
        assert_eq!(
            chat_url("a_b"),
            "https://www.twitch.tv/popout/a_b/chat?popout="
        );
    }
}
