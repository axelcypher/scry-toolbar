// Tests may unwrap: a failed unwrap is a failed test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::sync::atomic::AtomicU64;

use crate::release::{ASSET_API_PREFIX, DOWNLOAD_PREFIX, installer_name};
use crate::schedule::FIRST_RETRY_SECS;

use super::*;

const START: u64 = 1_800_000_000;
const STORAGE: &str = "https://objects.githubusercontent.com/github-production-release-asset/";

/// A request as the fake saw it (the token only as "there was one").
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    url: String,
    etag: Option<String>,
    accept: Accept,
    token: bool,
}

#[derive(Default)]
struct Net {
    responses: HashMap<String, Result<HttpResponse, Problem>>,
    requests: Vec<Seen>,
    /// The addresses asked for with `download` (deadline and progress).
    downloads: Vec<String>,
    /// Answer 304 to a request with this ETag (like GitHub for an unchanged list).
    not_modified: Option<String>,
}

#[derive(Clone, Default)]
struct FakeHttp(Arc<Mutex<Net>>);

impl FakeHttp {
    fn answer(&self, url: &str, status: u16, body: &[u8], etag: Option<&str>) {
        let response = HttpResponse {
            status,
            etag: etag.map(str::to_owned),
            location: None,
            body: body.to_vec(),
        };
        self.0
            .lock()
            .unwrap()
            .responses
            .insert(url.to_owned(), Ok(response));
    }
    fn redirect(&self, url: &str, location: &str) {
        let response = HttpResponse {
            status: 302,
            location: Some(location.to_owned()),
            ..HttpResponse::default()
        };
        self.0
            .lock()
            .unwrap()
            .responses
            .insert(url.to_owned(), Ok(response));
    }
    fn fail(&self, url: &str, error: &str) {
        self.0
            .lock()
            .unwrap()
            .responses
            .insert(url.to_owned(), Err(Problem::new("network", error)));
    }
    fn requests(&self) -> Vec<Seen> {
        self.0.lock().unwrap().requests.clone()
    }
    fn downloads(&self) -> Vec<String> {
        self.0.lock().unwrap().downloads.clone()
    }
    fn not_modified_for(&self, etag: &str) {
        self.0.lock().unwrap().not_modified = Some(etag.to_owned());
    }
}

#[async_trait]
impl Http for FakeHttp {
    async fn get(&self, request: &HttpRequest) -> Result<HttpResponse, Problem> {
        let mut net = self.0.lock().unwrap();
        net.requests.push(Seen {
            url: request.url.clone(),
            etag: request.etag.clone(),
            accept: request.accept,
            token: request.token.is_some(),
        });
        if request.etag.is_some() && request.etag == net.not_modified {
            return Ok(HttpResponse {
                status: 304,
                etag: request.etag.clone(),
                ..HttpResponse::default()
            });
        }
        net.responses.get(&request.url).cloned().unwrap_or_else(|| {
            Err(Problem::new(
                "network",
                format!("no answer for {}", request.url),
            ))
        })
    }

    async fn download(
        &self,
        request: &HttpRequest,
        _deadline: Duration,
        progress: &(dyn Fn(u64, Option<u64>) + Send + Sync),
    ) -> Result<HttpResponse, Problem> {
        self.0.lock().unwrap().downloads.push(request.url.clone());
        let response = self.get(request).await?;
        progress(response.body.len() as u64, Some(response.body.len() as u64));
        Ok(response)
    }
}

#[derive(Clone)]
struct FakeClock(Arc<AtomicU64>);

impl FakeClock {
    fn advance(&self, secs: u64) {
        self.0.fetch_add(secs, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
struct Os {
    installable: bool,
    elevated: bool,
    installs: Vec<(PathBuf, PathBuf, Vec<u8>)>,
    exit_code: i32,
    booted: Option<u64>,
}

#[derive(Clone, Default)]
struct FakeSystem(Arc<Mutex<Os>>);

impl System for FakeSystem {
    fn installable(&self) -> bool {
        self.0.lock().unwrap().installable
    }
    fn elevated(&self) -> bool {
        self.0.lock().unwrap().elevated
    }
    fn booted_at(&self) -> Option<u64> {
        self.0.lock().unwrap().booted
    }
    fn install(&self, msi: &Path, log: &Path, sha256: &str) -> Result<i32, Problem> {
        let data = std::fs::read(msi).unwrap();
        assert_eq!(hex(&Sha256::digest(&data)), sha256, "the checksum checked");
        let mut os = self.0.lock().unwrap();
        os.installs.push((msi.to_owned(), log.to_owned(), data));
        Ok(os.exit_code)
    }
}

#[derive(Clone, Default)]
struct FakeToken(Arc<Mutex<Option<String>>>);

impl FakeToken {
    fn set(&self, token: Option<&str>) {
        *self.0.lock().unwrap() = token.map(str::to_owned);
    }
}

impl TokenSource for FakeToken {
    fn token(&self) -> Result<Option<SecretString>, Problem> {
        Ok(self.0.lock().unwrap().clone().map(SecretString::new))
    }
}

struct Env {
    dir: PathBuf,
    http: FakeHttp,
    clock: FakeClock,
    system: FakeSystem,
    token: FakeToken,
    notices: Arc<Mutex<Vec<UpdateNotice>>>,
}

/// The API address of the installer (`file` 0) or the checksum file (1) of `tag`.
fn asset_url(tag: &str, file: u64) -> String {
    let id = tag
        .bytes()
        .fold(3u64, |a, b| (a * 31 + u64::from(b)) % 1_000_000);
    format!("{ASSET_API_PREFIX}{}", id * 10 + file)
}

fn storage_url_of(tag: &str, file: u64) -> String {
    format!(
        "{STORAGE}{}?sig=abc",
        asset_url(tag, file).trim_start_matches(ASSET_API_PREFIX)
    )
}

impl Env {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("scry-updater-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let system = FakeSystem::default();
        system.0.lock().unwrap().installable = true;
        Self {
            dir,
            http: FakeHttp::default(),
            clock: FakeClock(Arc::new(AtomicU64::new(START))),
            system,
            token: FakeToken::default(),
            notices: Arc::default(),
        }
    }

    fn paths(&self) -> Paths {
        Paths::in_data_dir(&self.dir)
    }

    fn services(&self) -> Services {
        Services {
            http: Arc::new(self.http.clone()),
            clock: Arc::new(self.clock.clone()),
            system: Arc::new(self.system.clone()),
            token: Arc::new(self.token.clone()),
        }
    }

    fn updater_with(&self, current: &str, config: UpdateConfig) -> Updater {
        let notices = Arc::clone(&self.notices);
        Updater::new(
            self.services(),
            self.paths(),
            config,
            current,
            Arc::default(),
            Box::new(move |n| notices.lock().unwrap().push(n)),
        )
    }

    fn updater(&self, current: &str) -> Updater {
        self.updater_with(current, UpdateConfig::default())
    }

    fn spawn(&self) -> Handle {
        let notices = Arc::clone(&self.notices);
        spawn(
            &tokio::runtime::Handle::current(),
            self.services(),
            self.paths(),
            UpdateConfig {
                enabled: false,
                ..UpdateConfig::default()
            },
            "0.2.0",
            Box::new(move |n| notices.lock().unwrap().push(n)),
        )
    }

    fn notices(&self) -> Vec<UpdateNotice> {
        std::mem::take(&mut *self.notices.lock().unwrap())
    }

    /// Serves a release list with the given versions (`(tag, prerelease)`), each with an
    /// installer `data` and a checksum file that matches it, both behind a redirect to GitHub's
    /// storage.
    fn serve(&self, releases: &[(&str, bool)], data: &[u8]) {
        let list: Vec<serde_json::Value> = releases
            .iter()
            .map(|(tag, prerelease)| {
                let version = tag.trim_start_matches('v');
                let base = format!("{DOWNLOAD_PREFIX}{tag}/");
                let msi = installer_name(version);
                self.http.redirect(&asset_url(tag, 0), &storage_url_of(tag, 0));
                self.http.answer(&storage_url_of(tag, 0), 200, data, None);
                let sums = format!("{}  {msi}\n", hex(&Sha256::digest(data)));
                self.http.redirect(&asset_url(tag, 1), &storage_url_of(tag, 1));
                self.http.answer(&storage_url_of(tag, 1), 200, sums.as_bytes(), None);
                serde_json::json!({
                    "tag_name": tag, "name": format!("Scry {version}"), "body": "What changed",
                    "prerelease": prerelease,
                    "html_url": format!("https://github.com/axelcypher/scry-toolbar/releases/tag/{tag}"),
                    "assets": [
                        {"name": msi, "url": asset_url(tag, 0), "browser_download_url": format!("{base}{msi}"), "size": data.len()},
                        {"name": "SHA256SUMS.txt", "url": asset_url(tag, 1), "browser_download_url": format!("{base}SHA256SUMS.txt"), "size": 1},
                    ],
                })
            })
            .collect();
        self.http.answer(
            RELEASES_API_URL,
            200,
            &serde_json::to_vec(&list).unwrap(),
            Some("\"etag-1\""),
        );
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn notice(version: Option<&str>, announce: bool) -> UpdateNotice {
    UpdateNotice {
        available: version.map(str::to_owned),
        announce,
    }
}

fn code(p: Option<&Problem>) -> Option<&str> {
    p.map(|p| p.code.as_str())
}

/// Waits until the handle's status satisfies `done`.
async fn wait(handle: &Handle, done: impl Fn(&UpdateStatus) -> bool) {
    for _ in 0..500 {
        if done(&handle.status()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("timed out: {:?}", handle.status());
}

#[tokio::test]
async fn a_new_version_is_announced_once() {
    let env = Env::new("announce");
    env.serve(&[("v0.2.1", false), ("v0.2.0", false)], b"msi");
    let mut u = env.updater("0.2.0");
    u.check().await;
    assert_eq!(env.notices(), vec![notice(Some("0.2.1"), true)]);
    let s = u.status();
    assert_eq!(
        s.available.as_ref().map(|r| r.version.as_str()),
        Some("0.2.1")
    );
    assert_eq!(
        (s.last_check, s.checks, s.last_error.clone()),
        (Some(START), 1, None)
    );
    assert_eq!(s.next_check, Some(START + 6 * 3600));
    // The same version at the next check: no second announcement.
    u.check().await;
    assert!(env.notices().is_empty());
    // After a restart the tray entry comes back without an announcement.
    drop(u);
    let u = env.updater("0.2.0");
    assert_eq!(env.notices(), vec![notice(Some("0.2.1"), false)]);
    assert_eq!(
        u.status().available.map(|r| r.version),
        Some("0.2.1".into())
    );
}

#[tokio::test]
async fn nothing_is_offered_when_scry_is_up_to_date() {
    let env = Env::new("current");
    env.serve(&[("v0.2.0", false), ("v0.3.0-rc.1", true)], b"msi");
    let mut u = env.updater("0.2.0");
    u.check().await;
    assert!(env.notices().is_empty());
    assert_eq!(u.status().available, None);
    // After the update the release found before is no longer offered.
    env.serve(&[("v0.2.1", false)], b"msi");
    u.check().await;
    drop(u);
    let _ = env.notices();
    let u = env.updater("0.2.1");
    assert!(env.notices().is_empty());
    assert_eq!(u.status().available, None);
}

#[tokio::test]
async fn the_prerelease_channel_offers_prereleases() {
    let env = Env::new("channel");
    env.serve(&[("v0.3.0-rc.1", true), ("v0.2.1", false)], b"msi");
    let mut u = env.updater_with(
        "0.2.0",
        UpdateConfig {
            channel: UpdateChannel::Prerelease,
            ..UpdateConfig::default()
        },
    );
    u.check().await;
    assert_eq!(env.notices(), vec![notice(Some("0.3.0-rc.1"), true)]);
    // Back to stable: the prerelease is dropped, and the list is asked for again at once
    // (after the start delay, without the ETag of the other channel).
    u.configure(UpdateConfig::default());
    assert_eq!(env.notices(), vec![notice(None, false)]);
    assert_eq!(u.status().available, None);
    assert_eq!(u.next_due(START), Some(START + STARTUP_DELAY_SECS));
    env.clock.advance(STARTUP_DELAY_SECS);
    u.check().await;
    assert_eq!(env.notices(), vec![notice(Some("0.2.1"), true)]);
    assert_eq!(
        env.http.requests().last().map(|r| r.etag.clone()),
        Some(None)
    );
}

#[tokio::test]
async fn an_unchanged_list_is_asked_for_with_its_etag() {
    let env = Env::new("etag");
    env.serve(&[("v0.2.1", false)], b"msi");
    let mut u = env.updater("0.2.0");
    u.check().await;
    let _ = env.notices();
    env.http.answer(RELEASES_API_URL, 304, b"", None);
    env.clock.advance(7 * 3600);
    u.check().await;
    let last = env.http.requests().last().cloned().unwrap();
    assert_eq!(last.etag.as_deref(), Some("\"etag-1\""));
    assert_eq!(last.accept, Accept::Json);
    assert!(env.notices().is_empty());
    let s = u.status();
    assert_eq!(s.available.map(|r| r.version), Some("0.2.1".into()));
    assert_eq!(s.last_check, Some(START + 7 * 3600));
}

#[tokio::test]
async fn after_the_upgrade_a_304_offers_nothing() {
    let env = Env::new("upgrade");
    env.serve(&[("v0.2.1", false)], b"msi");
    let mut u = env.updater("0.2.0");
    u.check().await;
    drop(u);
    env.notices();
    env.http
        .answer(RELEASES_API_URL, 304, b"", Some("\"etag-1\""));
    let mut u = env.updater("0.2.1");
    assert!(
        env.notices().is_empty(),
        "no stale tray entry after the upgrade"
    );
    u.check().await;
    let s = u.status();
    assert_eq!((s.available, s.last_error), (None, None));
}

#[tokio::test]
async fn failures_are_only_logged_and_retried_later() {
    let env = Env::new("failure");
    env.http.fail(RELEASES_API_URL, "the operation timed out");
    let mut u = env.updater("0.2.0");
    assert_eq!(
        u.next_due(START),
        Some(START + STARTUP_DELAY_SECS),
        "never at once after the start"
    );
    env.clock.advance(STARTUP_DELAY_SECS);
    u.check().await;
    assert!(env.notices().is_empty());
    let s = u.status();
    assert_eq!(
        s.last_error.as_ref().map(|p| p.message.as_str()),
        Some("the operation timed out")
    );
    assert_eq!(
        (s.last_check, s.checks, s.activity),
        (None, 1, UpdateActivity::Idle)
    );
    let now = START + STARTUP_DELAY_SECS;
    assert_eq!(u.next_due(now), Some(now + FIRST_RETRY_SECS));
    env.http.answer(RELEASES_API_URL, 403, b"{}", None);
    u.check().await;
    assert_eq!(code(u.status().last_error.as_ref()), Some("rate-limited"));
    env.http.answer(RELEASES_API_URL, 429, b"{}", None);
    u.check().await;
    assert_eq!(code(u.status().last_error.as_ref()), Some("rate-limited"));
    env.http.answer(RELEASES_API_URL, 200, b"not json", None);
    u.check().await;
    let s = u.status();
    assert_eq!(code(s.last_error.as_ref()), Some("bad-answer"));
    assert!(s.last_error.unwrap().message.contains("unexpected answer"));
    env.http.answer(RELEASES_API_URL, 500, b"", None);
    u.check().await;
    let s = u.status();
    assert_eq!(code(s.last_error.as_ref()), Some("bad-status"));
    assert_eq!(
        s.last_error.unwrap().args.get("status").map(String::as_str),
        Some("500")
    );
}

#[tokio::test]
async fn automatic_checks_can_be_switched_off() {
    let env = Env::new("off");
    let u = env.updater_with(
        "0.2.0",
        UpdateConfig {
            enabled: false,
            ..UpdateConfig::default()
        },
    );
    assert_eq!(u.next_due(START + 1_000_000), None);
    assert_eq!(u.status().next_check, None);
}

/// Without a token GitHub answers 404 for a private repository; with one, a 404 or 401 means
/// the token does not work. The status says whether a token is used.
#[tokio::test]
async fn the_token_is_explained() {
    let env = Env::new("token");
    env.http
        .answer(RELEASES_API_URL, 404, b"{\"message\":\"Not Found\"}", None);
    let mut u = env.updater("0.2.0");
    assert_eq!(u.status().token, Some(false));
    u.check().await;
    let s = u.status();
    assert_eq!(code(s.last_error.as_ref()), Some("repo-private"));
    assert!(s.last_error.unwrap().message.contains(TOKEN_TARGET));
    assert!(!env.http.requests()[0].token);
    // Stored later: read again at the next check, without a restart.
    env.token.set(Some("github_pat_secret"));
    u.check().await;
    let s = u.status();
    assert_eq!(s.token, Some(true));
    assert_eq!(code(s.last_error.as_ref()), Some("token-no-access"));
    assert!(env.http.requests()[1].token);
    env.http.answer(RELEASES_API_URL, 401, b"", None);
    u.check().await;
    assert_eq!(code(u.status().last_error.as_ref()), Some("token-invalid"));
    // Neither the status nor the state file contain the token.
    let status = serde_json::to_string(&u.status()).unwrap();
    let saved = std::fs::read_to_string(env.dir.join("update.json")).unwrap();
    assert!(!status.contains("github_pat_secret") && !saved.contains("github_pat_secret"));
}

/// The token goes to the API only: the list and the asset addresses, never to the storage
/// host GitHub redirects the download to.
#[tokio::test]
async fn the_token_is_sent_to_the_api_only() {
    let env = Env::new("token-api");
    env.token.set(Some("github_pat_secret"));
    env.serve(&[("v0.2.1", false)], b"the installer");
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    assert_eq!(u.status().install_error, None);
    let requests = env.http.requests();
    assert_eq!(requests.len(), 5, "{requests:#?}");
    for r in &requests {
        let api = r.url.starts_with("https://api.github.com/");
        assert_eq!(r.token, api, "{r:?}");
        if r.url != RELEASES_API_URL {
            assert_eq!(r.accept, Accept::Binary, "{r:?}");
        }
    }
    assert!(
        requests
            .iter()
            .filter(|r| r.url.starts_with(STORAGE))
            .count()
            == 2
    );
}

/// A redirect anywhere else than to GitHub's storage over HTTPS is not followed.
#[tokio::test]
async fn foreign_redirects_are_refused() {
    let env = Env::new("redirect");
    env.serve(&[("v0.2.1", false)], b"msi");
    env.http.redirect(
        &asset_url("v0.2.1", 1),
        "https://evil.example/SHA256SUMS.txt",
    );
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    let s = u.status();
    assert_eq!(code(s.install_error.as_ref()), Some("redirect-refused"));
    assert_eq!(
        s.install_error
            .unwrap()
            .args
            .get("host")
            .map(String::as_str),
        Some("evil.example")
    );
    assert!(
        !env.http
            .requests()
            .iter()
            .any(|r| r.url.contains("evil.example"))
    );
    env.http.redirect(
        &asset_url("v0.2.1", 1),
        "http://objects.githubusercontent.com/x",
    );
    u.install("0.2.1").await;
    assert_eq!(
        code(u.status().install_error.as_ref()),
        Some("redirect-refused")
    );
    assert!(env.system.0.lock().unwrap().installs.is_empty());
}

/// GitHub may also answer the asset address with the file itself.
#[tokio::test]
async fn an_asset_without_redirect_is_accepted() {
    let env = Env::new("direct");
    env.serve(&[("v0.2.1", false)], b"msi");
    let sums = format!(
        "{}  Scry-0.2.1-windows-x64.msi\n",
        hex(&Sha256::digest(b"msi"))
    );
    env.http
        .answer(&asset_url("v0.2.1", 1), 200, sums.as_bytes(), None);
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    assert_eq!(u.status().install_error, None);
    assert_eq!(env.system.0.lock().unwrap().installs.len(), 1);
}

#[tokio::test]
async fn a_confirmed_update_is_verified_and_installed() {
    let env = Env::new("install");
    env.serve(&[("v0.2.1", false)], b"the installer");
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    let os = env.system.0.lock().unwrap();
    let [(msi, log, data)] = os.installs.as_slice() else {
        panic!("{:?}", os.installs.len())
    };
    assert_eq!(
        msi,
        &env.dir.join("updates").join("Scry-0.2.1-windows-x64.msi")
    );
    assert_eq!(log, &env.dir.join("updates").join("install-0.2.1.log"));
    assert_eq!(data, b"the installer");
    drop(os);
    let s = u.status();
    assert_eq!(
        (s.activity, s.install_error.clone(), s.downloaded),
        (UpdateActivity::Idle, None, 13)
    );
}

#[tokio::test]
async fn a_copy_without_the_installer_gets_the_release_page() {
    let env = Env::new("portable");
    env.system.0.lock().unwrap().installable = false;
    env.serve(&[("v0.2.1", false)], b"msi");
    let mut u = env.updater("0.2.0");
    u.check().await;
    assert!(!u.status().installable);
    u.install("0.2.1").await;
    let problem = u.status().install_error.unwrap();
    assert_eq!(problem.code, "not-installable");
    assert_eq!(
        problem.args.get("page").map(String::as_str),
        Some("https://github.com/axelcypher/scry-toolbar/releases/tag/v0.2.1")
    );
    assert!(env.system.0.lock().unwrap().installs.is_empty());
    assert!(
        !env.http
            .requests()
            .iter()
            .any(|r| r.accept == Accept::Binary)
    );
}

#[tokio::test]
async fn an_elevated_scry_installs_nothing_itself() {
    let env = Env::new("elevated");
    env.system.0.lock().unwrap().elevated = true;
    env.serve(&[("v0.2.1", false)], b"msi");
    let mut u = env.updater("0.2.0");
    u.check().await;
    assert!(u.status().elevated);
    u.install("0.2.1").await;
    assert_eq!(code(u.status().install_error.as_ref()), Some("elevated"));
    assert!(env.system.0.lock().unwrap().installs.is_empty());
}

#[tokio::test]
async fn a_damaged_download_is_not_installed() {
    let env = Env::new("damaged");
    env.serve(&[("v0.2.1", false)], b"the installer");
    let msi = storage_url_of("v0.2.1", 0);
    env.http.answer(&msi, 200, b"the inst4ller", None);
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    assert!(env.system.0.lock().unwrap().installs.is_empty());
    let error = u.status().install_error.unwrap();
    assert_eq!(error.code, "checksum-mismatch");
    assert!(
        error.message.contains("does not match its checksum"),
        "{error:?}"
    );
    // A truncated file, a missing checksum and a failed download are refused as well.
    env.http.answer(&msi, 200, b"short", None);
    u.install("0.2.1").await;
    assert_eq!(
        code(u.status().install_error.as_ref()),
        Some("size-mismatch")
    );
    env.http.answer(&msi, 500, b"", None);
    u.install("0.2.1").await;
    assert_eq!(
        code(u.status().install_error.as_ref()),
        Some("download-failed")
    );
    env.http
        .answer(&storage_url_of("v0.2.1", 1), 200, b"", None);
    u.install("0.2.1").await;
    assert_eq!(
        code(u.status().install_error.as_ref()),
        Some("checksum-missing")
    );
    assert!(env.system.0.lock().unwrap().installs.is_empty());
}

#[tokio::test]
async fn installer_exit_codes_are_reported() {
    let env = Env::new("exit");
    env.serve(&[("v0.2.1", false)], b"msi");
    let mut u = env.updater("0.2.0");
    u.check().await;
    env.system.0.lock().unwrap().exit_code = MSI_CANCELLED;
    u.install("0.2.1").await;
    let s = u.status();
    assert_eq!(code(s.install_error.as_ref()), Some("cancelled"));
    assert!(s.available.is_some(), "a cancelled update stays offered");
    assert_eq!(s.restart_required, None);
    env.system.0.lock().unwrap().exit_code = 1603;
    u.install("0.2.1").await;
    let error = u.status().install_error.unwrap();
    assert_eq!(error.code, "installer-failed");
    assert!(error.message.contains("exit code 1603"), "{error:?}");
    assert!(
        error
            .args
            .get("log")
            .is_some_and(|l| l.ends_with("install-0.2.1.log"))
    );
    env.system.0.lock().unwrap().exit_code = MSI_RESTART_REQUIRED;
    u.install("0.2.1").await;
    let s = u.status();
    assert_eq!(s.install_error, None);
    // Installed, but Windows must be restarted: the settings page says so, and the version is
    // no longer offered (code review).
    assert_eq!(s.restart_required.as_deref(), Some("0.2.1"));
    assert!(s.available.is_none(), "not installed a second time");
    // Only the newest installer is kept (the fake installer writes no log).
    let files = std::fs::read_dir(env.dir.join("updates")).unwrap().count();
    assert_eq!(files, 1);
}

/// Code review: after exit code 3010 the version is not offered again until Windows was started
/// again or the version runs, also when only Scry is started again.
#[tokio::test]
async fn after_exit_code_3010_the_version_waits_for_the_restart_of_windows() {
    let env = Env::new("restart-pending");
    env.serve(&[("v0.2.1", false)], b"msi");
    {
        let mut os = env.system.0.lock().unwrap();
        os.booted = Some(START - 3_600);
        os.exit_code = MSI_RESTART_REQUIRED;
    }
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    let s = u.status();
    assert_eq!(
        (s.restart_required.as_deref(), s.available),
        (Some("0.2.1"), None)
    );
    assert_eq!(env.notices().last(), Some(&notice(None, false)));

    // Only Scry started again: still waiting, and a check offers nothing.
    let mut again = env.updater("0.2.0");
    assert_eq!(again.status().restart_required.as_deref(), Some("0.2.1"));
    again.check().await;
    assert_eq!(
        (again.status().available, again.status().last_error),
        (None, None)
    );

    // The installed version runs: done.
    assert_eq!(env.updater("0.2.1").status().restart_required, None);

    // Windows was started again, but the old version runs: offered again.
    env.system.0.lock().unwrap().booted = Some(START + 600);
    let mut rebooted = env.updater("0.2.0");
    assert_eq!(rebooted.status().restart_required, None);
    rebooted.check().await;
    assert_eq!(
        rebooted.status().available.map(|r| r.version).as_deref(),
        Some("0.2.1")
    );
}

/// Code review: the ETag only counts for the running version it was selected for.
#[tokio::test]
async fn an_etag_selected_for_another_running_version_is_not_sent() {
    let env = Env::new("etag-version");
    env.serve(&[("v0.2.1", false)], b"msi");
    let list_etags = || -> Vec<Option<String>> {
        env.http
            .requests()
            .into_iter()
            .filter(|r| r.url == RELEASES_API_URL)
            .map(|r| r.etag)
            .collect()
    };
    let mut newer = env.updater("0.3.0");
    newer.check().await;
    newer.check().await;
    assert_eq!(newer.status().available, None);
    assert_eq!(list_etags(), [None, Some("\"etag-1\"".to_owned())]);

    // An older version runs (a downgrade): the list is selected again for it.
    let mut older = env.updater("0.2.0");
    older.check().await;
    assert_eq!(list_etags().last(), Some(&None));
    assert_eq!(
        older.status().available.map(|r| r.version).as_deref(),
        Some("0.2.1")
    );
}

/// Code review: an installer the API serves itself (200 instead of a redirect) is downloaded
/// with the download's deadline and progress.
#[tokio::test]
async fn an_installer_served_by_the_api_itself_is_downloaded_with_progress() {
    let env = Env::new("direct-progress");
    env.serve(&[("v0.2.1", false)], b"msi");
    env.http.answer(&asset_url("v0.2.1", 0), 200, b"msi", None);
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    assert_eq!(u.status().install_error, None);
    assert_eq!(env.http.downloads(), [asset_url("v0.2.1", 0)]);
    assert_eq!(env.system.0.lock().unwrap().installs.len(), 1);
}

/// Code review: a redirect without an address is a failed download, not a refused host.
#[tokio::test]
async fn a_redirect_without_a_location_is_a_failed_download() {
    let env = Env::new("no-location");
    env.serve(&[("v0.2.1", false)], b"msi");
    env.http.answer(&asset_url("v0.2.1", 0), 302, b"", None);
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    let e = u.status().install_error.unwrap();
    assert_eq!(
        (e.code.as_str(), e.args.get("status").map(String::as_str)),
        ("download-failed", Some("302"))
    );
}

/// Code review: a failed "Check now" before the check is due does not lengthen the retries.
#[tokio::test]
async fn a_failed_early_check_does_not_lengthen_the_retries() {
    let env = Env::new("early");
    env.http.fail(RELEASES_API_URL, "offline");
    let mut u = env.updater("0.2.0");
    u.check().await;
    assert_eq!(u.next_due(START), Some(START + STARTUP_DELAY_SECS));
    env.clock.advance(STARTUP_DELAY_SECS);
    u.check().await;
    let now = START + STARTUP_DELAY_SECS;
    assert_eq!(u.next_due(now), Some(now + FIRST_RETRY_SECS));
}

/// Review of phase 7, attempt 6 (P7v6-N1): after 3010 and a restart of Windows that still runs
/// the old version, the version is offered again, also when GitHub's list did not change.
#[tokio::test]
async fn after_a_restart_of_windows_with_the_old_version_an_unchanged_list_offers_again() {
    let env = Env::new("reboot-304");
    env.serve(&[("v0.2.1", false)], b"msi");
    env.http.not_modified_for("\"etag-1\"");
    {
        let mut os = env.system.0.lock().unwrap();
        os.booted = Some(START - 3_600);
        os.exit_code = MSI_RESTART_REQUIRED;
    }
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    assert_eq!(u.status().restart_required.as_deref(), Some("0.2.1"));

    // Only Scry again (60 s off is the same start of Windows): an unchanged list offers nothing.
    env.system.0.lock().unwrap().booted = Some(START - 3_540);
    let mut again = env.updater("0.2.0");
    assert_eq!(again.status().restart_required.as_deref(), Some("0.2.1"));
    again.check().await;
    assert_eq!(again.status().available, None);

    env.system.0.lock().unwrap().booted = Some(START + 600);
    let mut rebooted = env.updater("0.2.0");
    assert_eq!(rebooted.status().restart_required, None);
    rebooted.check().await;
    let sent = env
        .http
        .requests()
        .into_iter()
        .rfind(|r| r.url == RELEASES_API_URL)
        .and_then(|r| r.etag);
    assert_eq!(
        (sent, rebooted.status().available.map(|r| r.version)),
        (None, Some("0.2.1".to_owned()))
    );
}

/// Review of phase 7, attempt 6: without the start time of Windows the version waits until it
/// runs.
#[tokio::test]
async fn without_the_start_time_of_windows_3010_waits_for_the_version() {
    let env = Env::new("no-boot-time");
    env.serve(&[("v0.2.1", false)], b"msi");
    env.system.0.lock().unwrap().exit_code = MSI_RESTART_REQUIRED;
    let mut u = env.updater("0.2.0");
    u.check().await;
    u.install("0.2.1").await;
    assert_eq!(
        env.updater("0.2.0").status().restart_required.as_deref(),
        Some("0.2.1")
    );
    assert_eq!(env.updater("0.2.2").status().restart_required, None);
}

/// Review of phase 7, attempt 6: an early check while a retry is pending keeps the retry time.
#[tokio::test]
async fn an_early_check_during_a_retry_keeps_the_retry_time() {
    let env = Env::new("retry-early");
    env.http.fail(RELEASES_API_URL, "offline");
    let mut u = env.updater("0.2.0");
    env.clock.advance(STARTUP_DELAY_SECS);
    u.check().await;
    let first = START + STARTUP_DELAY_SECS;
    assert_eq!(u.next_due(first), Some(first + FIRST_RETRY_SECS));
    env.clock.advance(10);
    u.check().await;
    assert_eq!(u.next_due(first + 10), Some(first + FIRST_RETRY_SECS));
}

#[tokio::test]
async fn a_version_that_is_not_offered_is_refused() {
    let env = Env::new("other-version");
    env.serve(&[("v0.2.1", false)], b"msi");
    let mut u = env.updater("0.2.0");
    u.install("0.2.1").await;
    assert_eq!(code(u.status().install_error.as_ref()), Some("no-update"));
    u.check().await;
    u.install("0.9.0").await;
    assert_eq!(code(u.status().install_error.as_ref()), Some("not-offered"));
    assert!(env.system.0.lock().unwrap().installs.is_empty());
}

/// A confirmation counts once: `installs` grows by one per request, also for a refused one,
/// and the error of an earlier attempt is not reported for a later confirmation.
#[tokio::test]
async fn installation_requests_are_counted() {
    let env = Env::new("installs");
    env.serve(&[("v0.2.1", false)], b"msi");
    let mut u = env.updater("0.2.0");
    u.install("0.2.1").await;
    assert_eq!(u.status().installs, 1);
    u.check().await;
    env.system.0.lock().unwrap().exit_code = MSI_CANCELLED;
    u.install("0.2.1").await;
    let s = u.status();
    assert_eq!(
        (s.installs, code(s.install_error.as_ref())),
        (2, Some("cancelled"))
    );
    env.system.0.lock().unwrap().exit_code = 0;
    u.install("0.2.1").await;
    let s = u.status();
    assert_eq!((s.installs, s.install_error), (3, None));
}

/// `update.json` lies in the user's data folder, which every process of the user can write. A
/// saved release that `select_release` would not have produced is dropped: nothing is
/// requested outside the repository's assets and nothing is installed.
#[tokio::test]
async fn a_saved_release_is_checked_again() {
    let env = Env::new("saved");
    let data = b"not the real installer";
    env.http
        .answer("https://evil.example/x.msi", 200, data, None);
    let sums = format!("{}  ..\\evil.msi\n", hex(&Sha256::digest(data)));
    env.http
        .answer("https://evil.example/sums", 200, sums.as_bytes(), None);
    let saved = SavedState {
        version: STATE_VERSION,
        release: Some(ReleaseInfo {
            version: "9.9.9".into(),
            tag: "v9.9.9".into(),
            name: "Scry 9.9.9".into(),
            page: "C:\\Windows\\System32\\calc.exe".into(),
            installer: "..\\evil.msi".into(),
            installer_url: "https://evil.example/x.msi".into(),
            installer_size: data.len() as u64,
            checksums_url: "https://evil.example/sums".into(),
            ..ReleaseInfo::default()
        }),
        ..SavedState::default()
    };
    std::fs::write(
        env.dir.join("update.json"),
        serde_json::to_vec(&saved).unwrap(),
    )
    .unwrap();
    let mut u = env.updater("0.2.0");
    assert!(env.notices().is_empty());
    u.install("9.9.9").await;
    assert_eq!(code(u.status().install_error.as_ref()), Some("no-update"));
    assert!(env.http.requests().is_empty());
    assert!(env.system.0.lock().unwrap().installs.is_empty());
}

#[tokio::test]
async fn the_handle_checks_requests_before_sending_them() {
    let env = Env::new("handle");
    env.serve(&[("v0.2.1", false)], b"msi");
    let handle = env.spawn();
    wait(&handle, |s| s.current == "0.2.0").await;
    assert_eq!(handle.install("0.2.1").unwrap_err().code, "no-update");
    handle.check().unwrap();
    wait(&handle, |s| {
        s.checks == 1 && s.activity == UpdateActivity::Idle
    })
    .await;
    assert_eq!(handle.install("0.3.0").unwrap_err().code, "not-offered");
    handle.install("0.2.1").unwrap();
    for _ in 0..500 {
        if !env.system.0.lock().unwrap().installs.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(env.system.0.lock().unwrap().installs.len(), 1);
    assert_eq!(
        env.notices.lock().unwrap().first(),
        Some(&notice(Some("0.2.1"), true))
    );
}

/// Two confirmations sent before the task took the first (a double click) install once, and a
/// check is refused while the installation is queued.
#[tokio::test]
async fn a_queued_installation_blocks_other_requests() {
    let env = Env::new("queued");
    env.serve(&[("v0.2.1", false)], b"msi");
    env.system.0.lock().unwrap().exit_code = MSI_CANCELLED;
    let handle = env.spawn();
    handle.check().unwrap();
    wait(&handle, |s| {
        s.checks == 1 && s.activity == UpdateActivity::Idle
    })
    .await;
    let before = handle.status().installs;
    handle.install("0.2.1").unwrap();
    let second = handle.install("0.2.1");
    let check = handle.check();
    assert_eq!(second.unwrap_err().code, "busy");
    assert_eq!(check.unwrap_err().code, "busy");
    wait(&handle, |s| {
        s.installs > before && s.activity == UpdateActivity::Idle
    })
    .await;
    assert_eq!(env.system.0.lock().unwrap().installs.len(), 1);
    // Afterwards the update can be confirmed again (it was cancelled and stays offered).
    handle.install("0.2.1").unwrap();
    wait(&handle, |s| s.installs > before + 1).await;
    assert_eq!(env.system.0.lock().unwrap().installs.len(), 2);
}

/// The handle refuses a copy that cannot install before anything is queued.
#[tokio::test]
async fn the_handle_refuses_what_the_task_would_refuse() {
    let env = Env::new("handle-refuse");
    env.system.0.lock().unwrap().installable = false;
    env.serve(&[("v0.2.1", false)], b"msi");
    let handle = env.spawn();
    handle.check().unwrap();
    wait(&handle, |s| {
        s.checks == 1 && s.activity == UpdateActivity::Idle
    })
    .await;
    assert_eq!(handle.install("0.2.1").unwrap_err().code, "not-installable");
}
