//! The update task: when to look for a new version, what was found, the download, the checks
//! and the installation.
//!
//! Modelled on Tessera's updater: Scry looks for a new version quietly every `[update]
//! interval_hours` (default six hours) after the last successful check, which `update.json`
//! remembers across restarts, and never earlier than [`STARTUP_DELAY_SECS`] after the start
//! (the first check is due at `max(start + 60 s, last check + interval)`). It tells you once per
//! version when it found one (a notification, an entry in the tray menu and the settings page
//! *Updates*) and installs it only after you confirm:
//!
//! 1. **Check:** `GET` the GitHub API's list of releases ([`RELEASES_API_URL`]) with the ETag of
//!    the last answer (an unchanged list costs a "304 Not Modified", which GitHub does not count
//!    against its limit of requests) and, when the Credential Manager holds one under
//!    [`TOKEN_TARGET`], the token (read again for every check). [`select_release`] picks the
//!    newest release of the channel that is newer than the running version. Network and API
//!    errors are only logged; failures are retried with a growing delay
//!    ([`crate::schedule::retry_delay`]).
//! 2. **Confirm:** the settings window shows the version and its release notes and sends the
//!    version the user confirmed ([`Handle::install`]).
//! 3. **Download and verify:** the release's `SHA256SUMS.txt` and the installer
//!    (`Scry-<version>-windows-x64.msi`), both only as assets of this release, through their API
//!    address with `Accept: application/octet-stream`. GitHub answers with a redirect to its
//!    storage; the updater follows it itself, only to `https://` on [`STORAGE_HOSTS`] and
//!    without the token. The installer is used only if its size and its SHA-256 checksum match.
//! 4. **Install:** `msiexec /i … /passive` (Windows asks for administrator rights). The
//!    installer closes Scry (Windows Installer's Restart Manager) and starts it again
//!    (`AUTOLAUNCHAPP`, with [`crate::restart::AFTER_UPDATE_ARG`]; a Scry that comes back
//!    elevated starts itself again with the user's rights, see [`crate::restart`]). Exit code
//!    3010 (installed, Windows must be restarted) is shown on the settings page
//!    ([`UpdateStatus::restart_required`]). A copy that was not installed with the installer is
//!    never replaced: the settings offer the release page instead.
//!
//! What a check found survives restarts in `update.json` in the data folder, so the tray entry
//! is back at once and a version is announced only once. Every process of the user can write
//! that file, so a release read back from it is used only if it names exactly the files of its
//! tag and is still offered ([`ReleaseInfo::offered`], the test [`select_release`] passes); it is
//! checked again before an installation. The token is never written there, never logged and
//! never sent to another host than [`API_HOST`].
//!
//! The task's decisions are a plain state machine ([`Updater`]) over the [`Http`], [`Clock`],
//! [`System`] and [`TokenSource`] traits, tested without a network.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use scry_config::{Update as UpdateConfig, UpdateChannel};
use scry_secrets::SecretString;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

use crate::release::{
    CHECKSUM_FILE, MAX_API_SIZE, MAX_CHECKSUM_SIZE, MAX_INSTALLER_SIZE, RELEASES_API_URL,
    RELEASES_PAGE, REPOSITORY, ReleaseInfo, STORAGE_HOSTS, TOKEN_TARGET, Version, expected_sha256,
    hex, select_release, storage_url,
};
use crate::schedule::{Clock, Schedule, next_check};

#[cfg(doc)]
use crate::release::API_HOST;

/// Delay of the first check after the start (the network may not be up yet after signing in).
pub const STARTUP_DELAY_SECS: u64 = 60;
/// Longest time the download of the installer may take.
pub const DOWNLOAD_DEADLINE: Duration = Duration::from_secs(15 * 60);
/// How far two readings of the start of Windows may differ and still be the same start.
const BOOT_TOLERANCE_SECS: u64 = 120;
/// Version of `update.json`.
const STATE_VERSION: u32 = 1;
/// Exit code of `msiexec` when the user cancelled (also at the administrator prompt).
pub const MSI_CANCELLED: i32 = 1602;
/// Exit code of `msiexec` when Windows must be restarted to finish.
pub const MSI_RESTART_REQUIRED: i32 = 3010;

/// A problem the updater reports: a stable code the settings window words in the user's
/// language, the English text (logs, and wherever the window does not know the code) and the
/// values of the placeholders.
///
/// Codes: `network`, `bad-answer`, `bad-status`, `rate-limited`, `repo-private`,
/// `token-no-access`, `token-invalid`, `token-unreadable`, `no-update`, `not-offered`,
/// `not-installable`, `elevated`, `busy`, `not-running`, `checksum-missing`, `download-failed`,
/// `redirect-refused`, `too-large`, `size-mismatch`, `checksum-mismatch`, `changed`,
/// `cancelled`, `installer-failed`, `io`, `unsupported`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Problem {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
}

impl Problem {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
            args: BTreeMap::new(),
        }
    }

    /// Adds the value of a placeholder.
    #[must_use]
    pub fn arg(mut self, name: &str, value: impl ToString) -> Self {
        self.args.insert(name.to_owned(), value.to_string());
        self
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Problem {}

/// What a request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accept {
    /// The API's JSON (`application/vnd.github+json`).
    Json,
    /// The file of an asset (`application/octet-stream`).
    Binary,
}

impl Accept {
    pub fn header(self) -> &'static str {
        match self {
            Self::Json => "application/vnd.github+json",
            Self::Binary => "application/octet-stream",
        }
    }
}

/// A GET request.
#[derive(Debug, Clone)]
pub struct HttpRequest {
    /// The `https://` address.
    pub url: String,
    /// `If-None-Match`.
    pub etag: Option<String>,
    pub accept: Accept,
    /// Sent as `Authorization: Bearer …`, and only to [`API_HOST`].
    pub token: Option<SecretString>,
    /// Larger bodies are an error.
    pub max_size: usize,
}

/// An answer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HttpResponse {
    /// The status code.
    pub status: u16,
    /// The `ETag` header.
    pub etag: Option<String>,
    /// The `Location` header (redirects are never followed by the client).
    pub location: Option<String>,
    /// The body (empty for a 304, a redirect and errors).
    pub body: Vec<u8>,
}

/// An HTTP client (`scry-net` in Scry, a fake in tests). It never follows redirects.
#[async_trait]
pub trait Http: Send + Sync {
    /// Performs a GET request. Transport errors, timeouts and bodies larger than
    /// [`HttpRequest::max_size`] are errors; every status code is an answer.
    async fn get(&self, request: &HttpRequest) -> Result<HttpResponse, Problem>;

    /// Like [`Self::get`], for large files (the installer): the whole request may take up to
    /// `deadline`, and `progress` is told the bytes read so far and the size, once known.
    async fn download(
        &self,
        request: &HttpRequest,
        deadline: Duration,
        progress: &(dyn Fn(u64, Option<u64>) + Send + Sync),
    ) -> Result<HttpResponse, Problem> {
        let _ = (deadline, progress);
        self.get(request).await
    }
}

/// Where the token for the releases comes from (the Credential Manager in Scry).
pub trait TokenSource: Send + Sync {
    /// The token, `None` if there is none. Read again for every check and download.
    fn token(&self) -> Result<Option<SecretString>, Problem>;
}

/// The parts of the operating system the updater needs (a fake in tests).
pub trait System: Send + Sync {
    /// Whether this copy of Scry was installed with the installer (only then it is replaced).
    fn installable(&self) -> bool;
    /// Whether Scry runs with administrator rights (it then installs no updates itself: the
    /// installer would inherit them, and it writes into folders the user's processes can
    /// change).
    fn elevated(&self) -> bool {
        false
    }
    /// When Windows was started (Unix time, `None` if unknown): tells a restart of Windows from
    /// a restart of Scry alone after exit code 3010.
    fn booted_at(&self) -> Option<u64> {
        None
    }
    /// Runs the installer with the user's normal rights (Windows asks for administrator rights),
    /// writing its log to `log`, and waits for it: returns its exit code. The file must still
    /// have the SHA-256 checksum `sha256` (lower case hex) when the installer starts, and must
    /// not change until it ended. (When the installation succeeds, the installer usually closes
    /// Scry before this returns.) Blocks; runs on a blocking thread.
    fn install(&self, msi: &Path, log: &Path, sha256: &str) -> Result<i32, Problem>;
}

/// The services the updater uses.
#[derive(Clone)]
pub struct Services {
    pub http: Arc<dyn Http>,
    pub clock: Arc<dyn Clock>,
    pub system: Arc<dyn System>,
    pub token: Arc<dyn TokenSource>,
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Services").finish_non_exhaustive()
    }
}

/// What the update task tells the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateNotice {
    /// The version offered (`None`: none, or no longer).
    pub available: Option<String>,
    /// Announce it (a notification): the version was found just now for the first time.
    pub announce: bool,
}

/// What the updater is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateActivity {
    /// Nothing (waiting for the next check).
    #[default]
    Idle,
    /// Asking GitHub for the releases.
    Checking,
    /// Downloading and verifying the installer.
    Downloading,
    /// The installer runs (it closes Scry and starts it again).
    Installing,
}

/// The updater's status (the settings page *Updates*).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateStatus {
    /// The running version.
    pub current: String,
    /// `[update] enabled`.
    pub enabled: bool,
    /// `[update] channel`.
    pub channel: UpdateChannel,
    /// `[update] interval_hours`.
    pub interval_hours: u32,
    pub activity: UpdateActivity,
    /// The newest release that is newer than the running version (from the last successful
    /// check).
    pub available: Option<ReleaseInfo>,
    /// When the last check succeeded (Unix time).
    pub last_check: Option<u64>,
    /// When the next automatic check is due (Unix time; `None` while they are off).
    pub next_check: Option<u64>,
    /// Why the last check failed (cleared by the next successful one).
    pub last_error: Option<Problem>,
    /// Why the last installation failed or was cancelled.
    pub install_error: Option<Problem>,
    /// The version the installer installed with exit code 3010: Windows must be restarted to
    /// finish (files in use are replaced then). Until then the running version stays, and this
    /// version is not offered again (also after a restart of Scry alone).
    pub restart_required: Option<String>,
    /// Bytes of the installer downloaded so far.
    pub downloaded: u64,
    /// The installer's size, once known.
    pub total: Option<u64>,
    /// Whether this copy was installed with the installer (only then Scry installs an update
    /// itself; otherwise it offers the release page).
    pub installable: bool,
    /// Scry runs with administrator rights: it installs no update itself.
    pub elevated: bool,
    /// Whether the last request carried a token (`None`: not known yet). Never the token.
    pub token: Option<bool>,
    /// The Credential Manager entry the token is read from.
    pub token_target: String,
    /// Checks finished since Scry started (successful or not).
    pub checks: u64,
    /// Installation requests finished since Scry started.
    pub installs: u64,
    /// The web page of the releases.
    pub releases_page: String,
    /// The GitHub repository (`owner/name`).
    pub repository: String,
}

/// Where the updater keeps its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// What the updater remembers between starts (`update.json`).
    pub state: PathBuf,
    /// The folder the installer and its log are downloaded to.
    pub downloads: PathBuf,
}

impl Paths {
    /// The standard locations in Scry's data folder.
    pub fn in_data_dir(data_dir: &Path) -> Self {
        Self {
            state: data_dir.join("update.json"),
            downloads: data_dir.join("updates"),
        }
    }
}

/// What the updater remembers between starts.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedState {
    version: u32,
    /// The last successful check.
    last_check: Option<u64>,
    /// The ETag of the last answer, with the channel and running version it was selected for
    /// (another version may be offered something the stored answer did not select).
    etag: Option<String>,
    etag_channel: Option<UpdateChannel>,
    etag_version: Option<String>,
    /// The release that check found.
    release: Option<ReleaseInfo>,
    /// The last version announced.
    announced: Option<String>,
    /// The version installed with exit code 3010, and when Windows was started then.
    restart_required: Option<String>,
    restart_boot: Option<u64>,
}

/// A request to the update task.
#[derive(Debug)]
enum Cmd {
    Configure(UpdateConfig),
    Check,
    Install(String),
}

/// The update task's state machine.
pub struct Updater {
    services: Services,
    paths: Paths,
    config: UpdateConfig,
    current: Version,
    saved: SavedState,
    failures: u32,
    last_failure: Option<u64>,
    not_before: u64,
    status: UpdateStatus,
    shared: Arc<Mutex<UpdateStatus>>,
    notify: Box<dyn FnMut(UpdateNotice) + Send + Sync>,
    /// Set by [`Handle`] when it sent an installation request, cleared once it was carried out.
    install_pending: Arc<AtomicBool>,
}

impl std::fmt::Debug for Updater {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Updater")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

fn lock(shared: &Mutex<UpdateStatus>) -> std::sync::MutexGuard<'_, UpdateStatus> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The problem an answer of the API with `status` means (`token`: the request carried one).
fn api_problem(status: u16, token: bool) -> Problem {
    match (status, token) {
        (401, true) => Problem::new(
            "token-invalid",
            format!(
                "GitHub refused the token (status 401): it is invalid or expired; replace it in \
                 the Windows Credential Manager under {TOKEN_TARGET}"
            ),
        )
        .arg("target", TOKEN_TARGET),
        (403 | 429, _) => Problem::new(
            "rate-limited",
            format!(
                "GitHub refused the request (status {status}); the limit of requests per hour \
                 may be reached"
            ),
        )
        .arg("status", status),
        (404, false) => Problem::new(
            "repo-private",
            format!(
                "GitHub does not show the releases of {REPOSITORY} (status 404): the repository \
                 is private; store a token in the Windows Credential Manager under \
                 {TOKEN_TARGET}"
            ),
        )
        .arg("target", TOKEN_TARGET),
        (404, true) => Problem::new(
            "token-no-access",
            format!("the token has no access to {REPOSITORY} (status 404)"),
        )
        .arg("repository", REPOSITORY),
        _ => Problem::new(
            "bad-status",
            format!("GitHub answered with status {status}"),
        )
        .arg("status", status),
    }
}

fn not_installable(release: &ReleaseInfo) -> Problem {
    Problem::new(
        "not-installable",
        format!(
            "this copy of Scry was not installed with the installer; download version {} from {}",
            release.version, release.page
        ),
    )
    .arg("version", &release.version)
    .arg("page", &release.page)
}

fn elevated_problem() -> Problem {
    Problem::new(
        "elevated",
        "Scry runs with administrator rights and installs no update itself; start it normally, \
         or download the installer from the release page",
    )
}

fn not_offered(version: &str, available: &str) -> Problem {
    Problem::new(
        "not-offered",
        format!("version {version} is not offered (available: {available})"),
    )
    .arg("version", version)
    .arg("available", available)
}

fn no_update() -> Problem {
    Problem::new("no-update", "no update is available")
}

fn io_problem(what: &str, path: &Path, e: &std::io::Error) -> Problem {
    Problem::new("io", format!("cannot {what} {}: {e}", path.display()))
        .arg("path", path.display())
        .arg("detail", e)
}

impl Updater {
    /// Creates the updater for the running version `current`, which publishes its status in
    /// `shared`, and reads what it remembers.
    pub fn new(
        services: Services,
        paths: Paths,
        config: UpdateConfig,
        current: &str,
        shared: Arc<Mutex<UpdateStatus>>,
        notify: Box<dyn FnMut(UpdateNotice) + Send + Sync>,
    ) -> Self {
        let parsed = Version::parse(current).unwrap_or(Version {
            major: 0,
            minor: 0,
            patch: 0,
            pre: Vec::new(),
        });
        let mut saved = load_state(&paths.state);
        if saved.version != STATE_VERSION {
            saved = SavedState::default();
        }
        // After an update (or a change of the channel) the release found may no longer be newer.
        // A release that names other files than those of its tag was not written by Scry.
        if let Some(r) = &saved.release
            && !r.offered(config.channel, &parsed)
        {
            if !r.is_genuine() {
                tracing::warn!(path = %paths.state.display(), "the release in the update state is not used");
            }
            saved.release = None;
            // The ETag goes with it: a 304 would otherwise keep offering nothing.
            saved.etag = None;
        }
        // Exit code 3010 is done once this version runs or Windows was started again.
        if let Some(pending) = &saved.restart_required {
            let installed = Version::parse(pending).is_ok_and(|v| v <= parsed);
            let rebooted = saved
                .restart_boot
                .zip(services.system.booted_at())
                .is_some_and(|(then, now)| then.abs_diff(now) > BOOT_TOLERANCE_SECS);
            if installed || rebooted {
                saved.restart_required = None;
                saved.restart_boot = None;
                // The stored answer was selected without that version: ask without the ETag.
                saved.etag = None;
            }
        }
        if saved.release.as_ref().map(|r| &r.version) == saved.restart_required.as_ref() {
            saved.release = None;
        }
        let now = services.clock.now();
        let token = services.token.token().ok().map(|t| t.is_some());
        let status = UpdateStatus {
            current: current.to_owned(),
            installable: services.system.installable(),
            elevated: services.system.elevated(),
            token,
            restart_required: saved.restart_required.clone(),
            token_target: TOKEN_TARGET.to_owned(),
            releases_page: RELEASES_PAGE.to_owned(),
            repository: REPOSITORY.to_owned(),
            ..UpdateStatus::default()
        };
        let mut updater = Self {
            services,
            paths,
            config,
            current: parsed,
            saved,
            failures: 0,
            last_failure: None,
            not_before: now.saturating_add(STARTUP_DELAY_SECS),
            status,
            shared,
            notify,
            install_pending: Arc::default(),
        };
        // The status first: the application reads it when it hears of the release.
        updater.publish();
        if let Some(r) = &updater.saved.release {
            (updater.notify)(UpdateNotice {
                available: Some(r.version.clone()),
                announce: false,
            });
        }
        updater
    }

    fn schedule(&self) -> Schedule {
        Schedule {
            interval_secs: self.config.interval_secs(),
            last_check: self.saved.last_check,
            failures: self.failures,
            last_failure: self.last_failure,
            not_before: self.not_before,
        }
    }

    /// When the next automatic check is due (`None` while they are off).
    pub fn next_due(&self, now: u64) -> Option<u64> {
        self.config
            .enabled
            .then(|| next_check(&self.schedule(), now))
    }

    /// The status as the task published it last.
    pub fn status(&self) -> UpdateStatus {
        lock(&self.shared).clone()
    }

    /// Copies the status to the shared one.
    fn publish(&mut self) {
        let now = self.services.clock.now();
        self.status.enabled = self.config.enabled;
        self.status.channel = self.config.channel;
        self.status.interval_hours = self.config.interval_hours;
        self.status.available.clone_from(&self.saved.release);
        self.status.last_check = self.saved.last_check;
        self.status.next_check = self.next_due(now);
        *lock(&self.shared) = self.status.clone();
    }

    fn set_activity(&mut self, activity: UpdateActivity) {
        self.status.activity = activity;
        self.publish();
    }

    fn save(&self) {
        let state = SavedState {
            version: STATE_VERSION,
            ..self.saved.clone()
        };
        let result = serde_json::to_vec_pretty(&state)
            .map_err(std::io::Error::other)
            .and_then(|data| write_atomic(&self.paths.state, &data));
        if let Err(e) = result {
            tracing::warn!(path = %self.paths.state.display(), error = %e, "cannot save the update state");
        }
    }

    /// Sets the release offered and tells the application when it changed.
    fn set_release(&mut self, release: Option<ReleaseInfo>) {
        let before = self.saved.release.as_ref().map(|r| r.version.clone());
        let after = release.as_ref().map(|r| r.version.clone());
        self.saved.release = release;
        if before == after {
            return;
        }
        let announce = after.is_some() && self.saved.announced != after;
        if announce {
            self.saved.announced.clone_from(&after);
        }
        if let Some(v) = &after {
            tracing::info!(version = %v, current = %self.status.current, "a new version of Scry is available");
        }
        (self.notify)(UpdateNotice {
            available: after,
            announce,
        });
    }

    /// Applies a changed `[update]` section.
    pub fn configure(&mut self, config: UpdateConfig) {
        if config.channel != self.config.channel {
            // The list is selected for the new channel at once (after the start delay).
            self.saved.last_check = None;
            self.saved.etag = None;
            self.saved.etag_version = None;
            let keep = self
                .saved
                .release
                .clone()
                .filter(|r| r.offered(config.channel, &self.current));
            self.set_release(keep);
            self.failures = 0;
            self.last_failure = None;
        }
        self.config = config;
        self.save();
        self.publish();
    }

    /// Reads the token and notes whether there is one.
    fn read_token(&mut self) -> Result<Option<SecretString>, Problem> {
        let token = self.services.token.token();
        self.status.token = token.as_ref().ok().map(Option::is_some);
        token
    }

    /// Asks GitHub for the releases (automatically or on request).
    pub async fn check(&mut self) {
        self.set_activity(UpdateActivity::Checking);
        let now = self.services.clock.now();
        // Only a failure of a due check counts for the retry delay; an early one ("Check now")
        // leaves the regular check and its retries as they are.
        let due = next_check(&self.schedule(), now) <= now;
        match self.fetch().await {
            Ok(release) => {
                self.saved.last_check = Some(now);
                self.failures = 0;
                self.last_failure = None;
                self.status.last_error = None;
                self.set_release(release);
                tracing::debug!(available = ?self.saved.release.as_ref().map(|r| &r.version), "update check done");
            }
            Err(e) => {
                if due {
                    self.failures = self.failures.saturating_add(1);
                    self.last_failure = Some(now);
                }
                tracing::info!(error = %e, failures = self.failures, "the check for a new version of Scry failed");
                self.status.last_error = Some(e);
            }
        }
        self.status.checks += 1;
        self.save();
        self.set_activity(UpdateActivity::Idle);
    }

    async fn fetch(&mut self) -> Result<Option<ReleaseInfo>, Problem> {
        let channel = self.config.channel;
        let token = self.read_token()?;
        let version = self.current.to_string();
        let etag = self.saved.etag.clone().filter(|_| {
            self.saved.etag_channel == Some(channel)
                && self.saved.etag_version.as_deref() == Some(version.as_str())
        });
        let request = HttpRequest {
            url: RELEASES_API_URL.to_owned(),
            etag,
            accept: Accept::Json,
            token: token.clone(),
            max_size: MAX_API_SIZE,
        };
        let response = self.services.http.get(&request).await?;
        match response.status {
            200 => {
                let release = select_release(&response.body, channel, &self.current)
                    .map_err(|e| Problem::new("bad-answer", e))?;
                self.saved.etag = response.etag;
                self.saved.etag_channel = Some(channel);
                self.saved.etag_version = Some(version);
                Ok(release.filter(|r| !self.restart_pending(r)))
            }
            304 => Ok(self
                .saved
                .release
                .clone()
                .filter(|r| r.offered(channel, &self.current) && !self.restart_pending(r))),
            status => Err(api_problem(status, token.is_some())),
        }
    }

    /// Whether `release` was installed with exit code 3010 and waits for the restart of Windows.
    fn restart_pending(&self, release: &ReleaseInfo) -> bool {
        self.saved.restart_required.as_ref() == Some(&release.version)
    }

    /// Installs the release offered, which the user confirmed as `confirmed`.
    pub async fn install(&mut self, confirmed: &str) {
        self.try_install(confirmed).await;
        self.status.installs += 1;
        self.set_activity(UpdateActivity::Idle);
    }

    async fn try_install(&mut self, confirmed: &str) {
        let (channel, current) = (self.config.channel, &self.current);
        let Some(release) = self
            .saved
            .release
            .clone()
            .filter(|r| r.offered(channel, current))
        else {
            self.status.install_error = Some(no_update());
            self.publish();
            return;
        };
        if confirmed != release.version {
            self.status.install_error = Some(not_offered(confirmed, &release.version));
            self.publish();
            return;
        }
        // A confirmation counts once: an earlier error is not reported for this one.
        self.status.install_error = None;
        if !self.status.installable {
            self.status.install_error = Some(not_installable(&release));
            self.publish();
            return;
        }
        if self.status.elevated {
            self.status.install_error = Some(elevated_problem());
            self.publish();
            return;
        }
        match self.download_and_install(&release).await {
            Ok(code) => {
                if code == MSI_RESTART_REQUIRED {
                    // Installed: not offered again until Windows was restarted (remembered,
                    // also when only Scry is started again).
                    self.saved.restart_required = Some(release.version.clone());
                    self.saved.restart_boot = self.services.system.booted_at();
                    self.status.restart_required = Some(release.version.clone());
                    self.set_release(None);
                    self.save();
                }
            }
            Err(e) => {
                tracing::warn!(version = %release.version, error = %e, "the update was not installed");
                self.status.install_error = Some(e);
            }
        }
    }

    /// Downloads an asset through its API address: the token goes to the API only, the
    /// redirect to GitHub's storage is followed here, without it.
    async fn fetch_asset(
        &self,
        url: &str,
        file: &str,
        max_size: usize,
        token: Option<SecretString>,
        progress: Option<&(dyn Fn(u64, Option<u64>) + Send + Sync)>,
    ) -> Result<Vec<u8>, Problem> {
        let with_token = token.is_some();
        let api = HttpRequest {
            url: url.to_owned(),
            etag: None,
            accept: Accept::Binary,
            token,
            max_size,
        };
        // With progress the installer is downloaded: also when the API serves it itself (200),
        // the download's deadline and progress apply.
        let started = std::time::Instant::now();
        let first = match progress {
            Some(p) => {
                self.services
                    .http
                    .download(&api, DOWNLOAD_DEADLINE, p)
                    .await?
            }
            None => self.services.http.get(&api).await?,
        };
        let response = match first.status {
            200 => first,
            301 | 302 | 303 | 307 | 308 => {
                let Some(location) = first.location else {
                    return Err(download_failed(file, first.status));
                };
                let Some(target) = storage_url(&location) else {
                    let host = url::Url::parse(&location)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_owned))
                        .unwrap_or_else(|| location.chars().take(80).collect());
                    return Err(Problem::new(
                        "redirect-refused",
                        format!(
                            "GitHub sent the download of {file} to {host}; only https on {} is \
                             accepted",
                            STORAGE_HOSTS.join(", ")
                        ),
                    )
                    .arg("file", file)
                    .arg("host", host));
                };
                let request = HttpRequest {
                    url: target.to_string(),
                    etag: None,
                    accept: Accept::Binary,
                    token: None,
                    max_size,
                };
                match progress {
                    Some(p) => {
                        // One deadline for both requests.
                        let left = DOWNLOAD_DEADLINE.saturating_sub(started.elapsed());
                        if left.is_zero() {
                            return Err(download_timeout());
                        }
                        self.services.http.download(&request, left, p).await?
                    }
                    None => self.services.http.get(&request).await?,
                }
            }
            status => {
                let problem = api_problem(status, with_token);
                return Err(if problem.code == "bad-status" {
                    download_failed(file, status)
                } else {
                    problem
                });
            }
        };
        if response.status != 200 {
            return Err(download_failed(file, response.status));
        }
        Ok(response.body)
    }

    /// Downloads, verifies and installs `release`; returns the installer's exit code when it
    /// succeeded (0, or [`MSI_RESTART_REQUIRED`]).
    async fn download_and_install(&mut self, release: &ReleaseInfo) -> Result<i32, Problem> {
        self.status.downloaded = 0;
        self.status.total = (release.installer_size > 0).then_some(release.installer_size);
        self.set_activity(UpdateActivity::Downloading);
        let token = self.read_token()?;
        let sums = self
            .fetch_asset(
                &release.checksums_url,
                CHECKSUM_FILE,
                MAX_CHECKSUM_SIZE,
                token.clone(),
                None,
            )
            .await?;
        let expected = expected_sha256(&String::from_utf8_lossy(&sums), &release.installer)
            .ok_or_else(|| {
                Problem::new(
                    "checksum-missing",
                    format!(
                        "{CHECKSUM_FILE} lists no checksum for {}",
                        release.installer
                    ),
                )
                .arg("file", &release.installer)
            })?;
        let shared = Arc::clone(&self.shared);
        let progress = move |done: u64, total: Option<u64>| {
            let mut s = lock(&shared);
            s.downloaded = done;
            if total.is_some() {
                s.total = total;
            }
        };
        let msi = self
            .fetch_asset(
                &release.installer_url,
                &release.installer,
                MAX_INSTALLER_SIZE,
                token,
                Some(&progress),
            )
            .await?;
        self.status.downloaded = msi.len() as u64;
        if release.installer_size > 0 && msi.len() as u64 != release.installer_size {
            return Err(Problem::new(
                "size-mismatch",
                format!(
                    "the installer has {} bytes instead of {}; it was not installed",
                    msi.len(),
                    release.installer_size
                ),
            )
            .arg("size", msi.len())
            .arg("expected", release.installer_size));
        }
        let actual = hex(&Sha256::digest(&msi));
        if actual != expected {
            return Err(Problem::new(
                "checksum-mismatch",
                format!(
                    "the installer does not match its checksum in {CHECKSUM_FILE} (expected \
                     {expected}, got {actual}); it was not installed"
                ),
            )
            .arg("expected", &expected)
            .arg("actual", &actual));
        }
        let path = write_installer(&self.paths.downloads, &release.installer, &msi)?;
        drop(msi);
        let log = self
            .paths
            .downloads
            .join(format!("install-{}.log", release.version));
        self.set_activity(UpdateActivity::Installing);
        tracing::info!(version = %release.version, installer = %path.display(), "installing the update");
        let system = Arc::clone(&self.services.system);
        let (msi_path, log_path) = (path.clone(), log.clone());
        let code =
            tokio::task::spawn_blocking(move || system.install(&msi_path, &log_path, &expected))
                .await
                .map_err(|e| {
                    Problem::new(
                        "installer-not-run",
                        format!("the installer did not run: {e}"),
                    )
                    .arg("detail", e)
                })??;
        match code {
            0 => {
                tracing::info!(version = %release.version, "the update was installed");
                Ok(code)
            }
            MSI_RESTART_REQUIRED => {
                tracing::info!(version = %release.version, "the update was installed; Windows must be restarted");
                Ok(code)
            }
            MSI_CANCELLED => Err(Problem::new("cancelled", "the installation was cancelled")),
            code => Err(Problem::new(
                "installer-failed",
                format!(
                    "the installer failed with exit code {code}; see {}",
                    log.display()
                ),
            )
            .arg("code", code)
            .arg("log", log.display())),
        }
    }

    async fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Configure(config) => self.configure(config),
            Cmd::Check => self.check().await,
            Cmd::Install(confirmed) => {
                self.install(&confirmed).await;
                self.install_pending.store(false, Ordering::SeqCst);
            }
        }
    }

    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Cmd>) {
        loop {
            let now = self.services.clock.now();
            let max_sleep = self.services.clock.max_sleep();
            let wait = match self.next_due(now) {
                Some(due) if due <= now => {
                    self.check().await;
                    continue;
                }
                Some(due) => Duration::from_secs(due - now).min(max_sleep),
                None => max_sleep,
            };
            tokio::select! {
                cmd = commands.recv() => match cmd {
                    Some(cmd) => self.handle(cmd).await,
                    None => return,
                },
                () = tokio::time::sleep(wait) => {}
            }
        }
    }
}

fn download_timeout() -> Problem {
    Problem::new(
        "network",
        format!(
            "the download took longer than {} s",
            DOWNLOAD_DEADLINE.as_secs()
        ),
    )
}

fn download_failed(file: &str, status: u16) -> Problem {
    Problem::new(
        "download-failed",
        format!("{file} could not be downloaded (status {status})"),
    )
    .arg("file", file)
    .arg("status", status)
}

fn load_state(path: &Path) -> SavedState {
    match std::fs::read(path) {
        Ok(data) => serde_json::from_slice(&data).unwrap_or_else(|e| {
            tracing::debug!(path = %path.display(), error = %e, "update state not read");
            SavedState::default()
        }),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::debug!(path = %path.display(), error = %e, "update state not read");
            }
            SavedState::default()
        }
    }
}

/// Writes `data` to a temporary file next to `path` and renames it over `path`.
fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

/// Writes the verified installer to `dir`, removing older installers and logs.
fn write_installer(dir: &Path, name: &str, data: &[u8]) -> Result<PathBuf, Problem> {
    if name.contains(['/', '\\', ':']) || name.starts_with('.') {
        return Err(
            Problem::new("bad-file-name", format!("'{name}' is not a file name")).arg("name", name),
        );
    }
    std::fs::create_dir_all(dir).map_err(|e| io_problem("create", dir, &e))?;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let old = (file.starts_with("Scry-") && file.ends_with(".msi"))
                || (file.starts_with("install-") && file.ends_with(".log"));
            if old {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let path = dir.join(name);
    std::fs::write(&path, data).map_err(|e| io_problem("write", &path, &e))?;
    Ok(path)
}

/// The application's handle on the update task. Dropping it ends the task at its next wake-up.
#[derive(Debug, Clone)]
pub struct Handle {
    commands: mpsc::UnboundedSender<Cmd>,
    shared: Arc<Mutex<UpdateStatus>>,
    /// An installation request was sent and not yet carried out (one at a time).
    install_pending: Arc<AtomicBool>,
}

fn busy() -> Problem {
    Problem::new("busy", "an update is being installed")
}

impl Handle {
    /// The current status.
    pub fn status(&self) -> UpdateStatus {
        lock(&self.shared).clone()
    }

    /// Applies a changed `[update]` section.
    pub fn configure(&self, config: UpdateConfig) {
        let _ = self.commands.send(Cmd::Configure(config));
    }

    fn send(&self, cmd: Cmd) -> Result<(), Problem> {
        self.commands
            .send(cmd)
            .map_err(|_| Problem::new("not-running", "the updater is not running"))
    }

    fn idle(&self) -> Result<UpdateStatus, Problem> {
        if self.install_pending.load(Ordering::SeqCst) {
            return Err(busy());
        }
        let status = self.status();
        match status.activity {
            UpdateActivity::Downloading | UpdateActivity::Installing => Err(busy()),
            UpdateActivity::Idle | UpdateActivity::Checking => Ok(status),
        }
    }

    /// Looks for a new version now ("Check now", also while the automatic checks are off).
    pub fn check(&self) -> Result<(), Problem> {
        self.idle()?;
        self.send(Cmd::Check)
    }

    /// Installs `version`, which the user confirmed.
    pub fn install(&self, version: &str) -> Result<(), Problem> {
        let status = self.idle()?;
        let Some(release) = status.available else {
            return Err(no_update());
        };
        if release.version != version {
            return Err(not_offered(version, &release.version));
        }
        if !status.installable {
            return Err(not_installable(&release));
        }
        if status.elevated {
            return Err(elevated_problem());
        }
        if self
            .install_pending
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(busy());
        }
        let sent = self.send(Cmd::Install(version.to_owned()));
        if sent.is_err() {
            self.install_pending.store(false, Ordering::SeqCst);
        }
        sent
    }
}

/// Starts the update task on `runtime`.
pub fn spawn(
    runtime: &tokio::runtime::Handle,
    services: Services,
    paths: Paths,
    config: UpdateConfig,
    current: &str,
    notify: Box<dyn FnMut(UpdateNotice) + Send + Sync>,
) -> Handle {
    let (commands, receiver) = mpsc::unbounded_channel();
    // Until the task has read its state, the status names only the running version.
    let shared = Arc::new(Mutex::new(UpdateStatus {
        current: current.to_owned(),
        token_target: TOKEN_TARGET.to_owned(),
        releases_page: RELEASES_PAGE.to_owned(),
        repository: REPOSITORY.to_owned(),
        ..UpdateStatus::default()
    }));
    let install_pending: Arc<AtomicBool> = Arc::default();
    let (task_shared, task_pending) = (Arc::clone(&shared), Arc::clone(&install_pending));
    let current = current.to_owned();
    let task = runtime.spawn(async move {
        // The first status asks Windows Installer and the credential manager: on a blocking
        // thread, not on the caller's (the start of the application).
        let built = tokio::task::spawn_blocking(move || {
            let mut updater = Updater::new(services, paths, config, &current, task_shared, notify);
            updater.install_pending = task_pending;
            updater
        })
        .await;
        match built {
            Ok(updater) => updater.run(receiver).await,
            Err(e) => tracing::error!(error = %e, "the updater did not start"),
        }
    });
    runtime.spawn(async move {
        if let Err(e) = task.await
            && e.is_panic()
        {
            tracing::error!("the updater stopped after an internal error");
        }
    });
    Handle {
        commands,
        shared,
        install_pending,
    }
}

#[cfg(test)]
mod tests;
