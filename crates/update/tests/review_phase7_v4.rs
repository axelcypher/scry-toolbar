//! Reviewer-Tests zu Phase 7, Versuch 4 (Nachtrag: Auto-Update, `scry-update`).
//!
//! Übernommen aus `review-tests/phase-7-attempt-4.rs` (Abnahme Phase 7, Versuch 4; Bericht:
//! `docs/reviews/phase-7-attempt-4.md`). Braucht nur die Abhängigkeiten von `scry-update`
//! (normale und Dev-Abhängigkeiten); kein Netz, kein Windows. Die zwei Tests, die P7v4-N1
//! belegten (vorher mit dem Präfix `befund_`), prüfen jetzt das behobene Verhalten und tragen
//! das Präfix nicht mehr: Ein Tag mit Zusatz wird gar nicht erst angeboten, und eine
//! Vorabversion mit `prerelease: false` in `update.json` gilt nicht als echt.
//! Geprüfter Stand: `6201399`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use scry_config::{Update as UpdateConfig, UpdateChannel};
use scry_secrets::SecretString;
use scry_update::release::{
    ASSET_API_PREFIX, DOWNLOAD_PREFIX, RELEASES_API_URL, ReleaseInfo, Version, expected_sha256,
    installer_name, select_release,
};
use scry_update::schedule::{Clock, FIRST_RETRY_SECS};
use scry_update::updater::{
    Http, HttpRequest, HttpResponse, STARTUP_DELAY_SECS, System, TokenSource,
};
use scry_update::{Paths, Problem, Services, UpdateNotice, Updater};
use sha2::{Digest, Sha256};

const START: u64 = 1_800_000_000;
const STORAGE: &str = "https://objects.githubusercontent.com/github-production-release-asset/";
const TOKEN: &str = "github_pat_REVIEW_SECRET_4711";

fn hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Eine Anfrage, wie die Attrappe sie sah (Zeit nach der Uhr des Updaters).
#[derive(Debug, Clone)]
struct Seen {
    at: u64,
    url: String,
    etag: Option<String>,
    token: bool,
}

/// Antworten je Adresse; ohne Eintrag ein Netzfehler.
#[derive(Clone)]
struct FakeHttp {
    answers: Arc<Mutex<HashMap<String, HttpResponse>>>,
    seen: Arc<Mutex<Vec<Seen>>>,
    clock: Arc<dyn Clock>,
}

impl FakeHttp {
    fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            answers: Arc::default(),
            seen: Arc::default(),
            clock,
        }
    }
    fn answer(&self, url: &str, status: u16, body: &[u8], etag: Option<&str>) {
        self.answers.lock().unwrap().insert(
            url.to_owned(),
            HttpResponse {
                status,
                etag: etag.map(str::to_owned),
                location: None,
                body: body.to_vec(),
            },
        );
    }
    fn redirect(&self, url: &str, location: &str) {
        self.answers.lock().unwrap().insert(
            url.to_owned(),
            HttpResponse {
                status: 302,
                location: Some(location.to_owned()),
                ..HttpResponse::default()
            },
        );
    }
    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

#[async_trait]
impl Http for FakeHttp {
    async fn get(&self, request: &HttpRequest) -> Result<HttpResponse, Problem> {
        self.seen.lock().unwrap().push(Seen {
            at: self.clock.now(),
            url: request.url.clone(),
            etag: request.etag.clone(),
            token: request.token.is_some(),
        });
        self.answers
            .lock()
            .unwrap()
            .get(&request.url)
            .cloned()
            .ok_or_else(|| Problem::new("network", format!("no answer for {}", request.url)))
    }
}

/// Uhr aus Tokios (angehaltener) Zeit: so läuft die echte Schleife von `spawn`.
struct TokioClock(tokio::time::Instant);

impl Clock for TokioClock {
    fn now(&self) -> u64 {
        START + self.0.elapsed().as_secs()
    }
}

/// Feste Uhr.
struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> u64 {
        START
    }
}

#[derive(Clone, Default)]
struct FakeSystem(Arc<Mutex<Vec<Vec<u8>>>>);

impl System for FakeSystem {
    fn installable(&self) -> bool {
        true
    }
    fn install(&self, msi: &Path, _log: &Path, sha256: &str) -> Result<i32, Problem> {
        let data = std::fs::read(msi).unwrap();
        assert_eq!(hex(&data), sha256);
        self.0.lock().unwrap().push(data);
        Ok(0)
    }
}

struct FixedToken(Option<&'static str>);

impl TokenSource for FixedToken {
    fn token(&self) -> Result<Option<SecretString>, Problem> {
        Ok(self.0.map(SecretString::new))
    }
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("scry-review7v4-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn services(
    http: &FakeHttp,
    clock: Arc<dyn Clock>,
    system: &FakeSystem,
    token: Option<&'static str>,
) -> Services {
    Services {
        http: Arc::new(http.clone()),
        clock,
        system: Arc::new(system.clone()),
        token: Arc::new(FixedToken(token)),
    }
}

fn updater(dir: &Dir, services: Services, config: UpdateConfig, current: &str) -> Updater {
    Updater::new(
        services,
        Paths::in_data_dir(&dir.0),
        config,
        current,
        Arc::default(),
        Box::new(|_: UpdateNotice| {}),
    )
}

/// Die Asset-Adresse der API für die Kennung `id`.
fn asset(id: u64) -> String {
    format!("{ASSET_API_PREFIX}{id}")
}

/// Ein Release der API-Liste mit Installer (Kennung `id`) und Prüfsummen (`id + 1`).
fn api_release(tag: &str, prerelease: bool, id: u64, msi_size: usize) -> serde_json::Value {
    let version = Version::parse(tag.trim_start_matches('v'))
        .unwrap()
        .to_string();
    let msi = installer_name(&version);
    let base = format!("{DOWNLOAD_PREFIX}{tag}/");
    serde_json::json!({
        "tag_name": tag, "name": format!("Scry {version}"), "body": "Notes", "draft": false,
        "prerelease": prerelease,
        "html_url": format!("https://github.com/axelcypher/scry-toolbar/releases/tag/{tag}"),
        "assets": [
            {"name": msi, "url": asset(id), "browser_download_url": format!("{base}{msi}"),
             "size": msi_size, "state": "uploaded"},
            {"name": "SHA256SUMS.txt", "url": asset(id + 1),
             "browser_download_url": format!("{base}SHA256SUMS.txt"), "size": 80},
        ],
    })
}

/// Legt Installer und Prüfsummen eines Releases hinter je eine Weiterleitung zum Speicher.
fn serve_assets(http: &FakeHttp, version: &str, id: u64, msi: &[u8]) {
    let sums = format!("{}  {}\n", hex(msi), installer_name(version));
    for (asset_id, body) in [(id, msi.to_vec()), (id + 1, sums.into_bytes())] {
        let storage = format!("{STORAGE}{asset_id}?sig=x");
        http.redirect(&asset(asset_id), &storage);
        http.answer(&storage, 200, &body, None);
    }
}

/// Schreibt `update.json` mit diesem Release.
fn write_state(dir: &Dir, release: &ReleaseInfo) {
    let state = serde_json::json!({
        "version": 1,
        "release": release,
        "announced": release.version,
    });
    std::fs::write(
        dir.0.join("update.json"),
        serde_json::to_vec(&state).unwrap(),
    )
    .unwrap();
}

fn genuine(version: &str, installer_id: u64, checksums_id: u64, size: u64) -> ReleaseInfo {
    ReleaseInfo {
        version: version.into(),
        tag: format!("v{version}"),
        name: format!("Scry {version}"),
        notes: String::new(),
        page: format!("https://github.com/axelcypher/scry-toolbar/releases/tag/v{version}"),
        published_at: None,
        prerelease: Version::parse(version).unwrap().is_prerelease(),
        installer: installer_name(version),
        installer_url: asset(installer_id),
        installer_size: size,
        checksums_url: asset(checksums_id),
    }
}

// ---------------------------------------------------------------------------------------------
// Gegenproben
// ---------------------------------------------------------------------------------------------

/// Die echte Schleife (`spawn`): erste Prüfung 60 s nach dem Start, die nächste ein Intervall
/// (6 h) nach der letzten erfolgreichen.
#[tokio::test(start_paused = true)]
async fn erste_pruefung_nach_60_s_dann_im_intervall() {
    let dir = Dir::new("loop");
    let clock: Arc<dyn Clock> = Arc::new(TokioClock(tokio::time::Instant::now()));
    let http = FakeHttp::new(clock.clone());
    http.answer(RELEASES_API_URL, 200, b"[]", Some("\"e1\""));
    let handle = scry_update::spawn(
        &tokio::runtime::Handle::current(),
        services(&http, clock, &FakeSystem::default(), None),
        Paths::in_data_dir(&dir.0),
        UpdateConfig::default(),
        "0.2.0",
        Box::new(|_| {}),
    );
    tokio::time::sleep(Duration::from_secs(STARTUP_DELAY_SECS - 1)).await;
    assert!(http.seen().is_empty(), "nicht vor 60 s");
    tokio::time::sleep(Duration::from_secs(13 * 3600)).await;
    let at: Vec<u64> = http.seen().iter().map(|s| s.at - START).collect();
    assert_eq!(at, [60, 60 + 6 * 3600, 60 + 12 * 3600], "{at:?}");
    // Die zweite und dritte Anfrage tragen das ETag der ersten.
    assert!(
        http.seen()[1..]
            .iter()
            .all(|s| s.etag.as_deref() == Some("\"e1\""))
    );
    drop(handle);
}

/// Die echte Schleife bei Fehlern: 2 min, dann verdoppelt.
#[tokio::test(start_paused = true)]
async fn fehler_werden_mit_wachsender_wartezeit_wiederholt() {
    let dir = Dir::new("retry");
    let clock: Arc<dyn Clock> = Arc::new(TokioClock(tokio::time::Instant::now()));
    let http = FakeHttp::new(clock.clone());
    let handle = scry_update::spawn(
        &tokio::runtime::Handle::current(),
        services(&http, clock, &FakeSystem::default(), None),
        Paths::in_data_dir(&dir.0),
        UpdateConfig::default(),
        "0.2.0",
        Box::new(|_| {}),
    );
    tokio::time::sleep(Duration::from_secs(1000)).await;
    let at: Vec<u64> = http.seen().iter().map(|s| s.at - START).collect();
    let r = FIRST_RETRY_SECS;
    assert_eq!(at, [60, 60 + r, 60 + 3 * r, 60 + 7 * r], "{at:?}");
    assert_eq!(handle.status().checks, 4);
    assert!(handle.status().last_error.is_some());
}

/// Bekannte Grenze aus `SECURITY.md`: `update.json` zeigt auf Assets eines anderen Releases
/// desselben Repositorys. Die namensgebundene Zeile der Prüfsummen hält das auf.
#[tokio::test]
async fn getauschte_asset_adressen_in_update_json_scheitern_an_der_pruefsumme() {
    let dir = Dir::new("swap");
    let clock: Arc<dyn Clock> = Arc::new(FixedClock);
    let http = FakeHttp::new(clock.clone());
    let system = FakeSystem::default();
    let old = b"installer 0.2.1".to_vec();
    let new = b"installer 0.3.0, the real one".to_vec();
    serve_assets(&http, "0.2.1", 200, &old);
    serve_assets(&http, "0.3.0", 300, &new);

    // a) Installer und Prüfsummen eines älteren Releases: keine Zeile für den Namen.
    write_state(&dir, &genuine("0.3.0", 200, 201, old.len() as u64));
    let mut u = updater(
        &dir,
        services(&http, clock.clone(), &system, None),
        UpdateConfig::default(),
        "0.2.0",
    );
    assert!(u.status().available.is_some(), "die Datei gilt als echt");
    u.install("0.3.0").await;
    assert_eq!(
        u.status().install_error.map(|p| p.code),
        Some("checksum-missing".into())
    );

    // b) Echte Prüfsummen, fremder Installer mit passender Größe: Prüfsumme falsch.
    write_state(&dir, &genuine("0.3.0", 200, 301, old.len() as u64));
    let mut u = updater(
        &dir,
        services(&http, clock.clone(), &system, None),
        UpdateConfig::default(),
        "0.2.0",
    );
    u.install("0.3.0").await;
    assert_eq!(
        u.status().install_error.map(|p| p.code),
        Some("checksum-mismatch".into())
    );

    // c) Dasselbe mit der Größe des echten Installers: Größe falsch.
    write_state(&dir, &genuine("0.3.0", 200, 301, new.len() as u64));
    let mut u = updater(
        &dir,
        services(&http, clock, &system, None),
        UpdateConfig::default(),
        "0.2.0",
    );
    u.install("0.3.0").await;
    assert_eq!(
        u.status().install_error.map(|p| p.code),
        Some("size-mismatch".into())
    );

    assert!(system.0.lock().unwrap().is_empty(), "nichts installiert");
}

/// Eine Weiterleitung des Asset-Abrufs auf `api.github.com` selbst (dort ginge das Token mit)
/// wird nicht verfolgt; eine zweite Weiterleitung vom Speicher auch nicht. Das Token steht in
/// keinem Status, keinem Fehler und nicht in `update.json`.
#[tokio::test]
async fn keine_weiterleitung_zurueck_zur_api_und_kein_token_in_status_oder_datei() {
    let dir = Dir::new("api-redirect");
    let clock: Arc<dyn Clock> = Arc::new(FixedClock);
    let http = FakeHttp::new(clock.clone());
    let system = FakeSystem::default();
    let msi = b"installer".to_vec();
    let list = serde_json::to_vec(&[api_release("v0.2.1", false, 500, msi.len())]).unwrap();
    http.answer(RELEASES_API_URL, 200, &list, Some("\"e\""));
    serve_assets(&http, "0.2.1", 500, &msi);
    http.redirect(
        &asset(501),
        "https://api.github.com/repos/axelcypher/scry-toolbar/releases/assets/9",
    );
    let mut u = updater(
        &dir,
        services(&http, clock, &system, Some(TOKEN)),
        UpdateConfig::default(),
        "0.2.0",
    );
    u.check().await;
    u.install("0.2.1").await;
    let s = u.status();
    assert_eq!(
        s.install_error.as_ref().map(|p| p.code.as_str()),
        Some("redirect-refused")
    );
    assert!(!http.seen().iter().any(|r| r.url.ends_with("/assets/9")));
    // Speicher leitet weiter: nicht verfolgt, Download gescheitert.
    http.redirect(&asset(501), &format!("{STORAGE}501?sig=x"));
    http.redirect(
        &format!("{STORAGE}501?sig=x"),
        &format!("{STORAGE}777?sig=y"),
    );
    u.install("0.2.1").await;
    let s = u.status();
    assert_eq!(
        s.install_error.as_ref().map(|p| p.code.as_str()),
        Some("download-failed")
    );
    assert!(!http.seen().iter().any(|r| r.url.contains("777")));
    // Das Token ging nur an die API.
    for r in http.seen() {
        assert_eq!(
            r.token,
            r.url.starts_with("https://api.github.com/"),
            "{r:?}"
        );
    }
    let status = serde_json::to_string(&s).unwrap();
    let saved = std::fs::read_to_string(dir.0.join("update.json")).unwrap();
    assert!(!status.contains(TOKEN) && !saved.contains(TOKEN));
    assert!(system.0.lock().unwrap().is_empty());
}

/// Die Zeile der Prüfsummen ist an genau den Dateinamen gebunden.
#[test]
fn pruefsummen_nur_fuer_genau_den_dateinamen() {
    let h = "AB".repeat(32);
    let name = "Scry-0.2.1-windows-x64.msi";
    for other in [
        format!("{h}  {name}.sig"),
        format!("{h}  ./{name}"),
        format!("{h}  dist/{name}"),
        format!("{h}  scry-0.2.1-windows-x64.msi"),
        format!("{}  {name}", &h[..63]),
    ] {
        assert_eq!(expected_sha256(&other, name), None, "{other}");
    }
    assert_eq!(
        expected_sha256(&format!("{h} *{name}"), name),
        Some("ab".repeat(32))
    );
    assert_eq!(
        expected_sha256(&format!("{h}\t{name}\r\n"), name),
        Some("ab".repeat(32))
    );
}

// ---------------------------------------------------------------------------------------------
// Behobene Befunde
// ---------------------------------------------------------------------------------------------

/// P7v4-N1 (Teil, behoben): Ein Tag mit Build-Metadaten (`v0.2.1+build.7`) oder doppeltem `v`
/// wird nicht mehr angeboten; `select_release` verlangt wie `is_genuine` genau `v<version>`.
/// Vorher wurde das Update gemeldet und die Installation endete mit „Es gibt kein Update“.
#[tokio::test]
async fn ein_tag_mit_zusatz_wird_nicht_angeboten() {
    for tag in ["v0.2.1+build.7", "vv0.2.1"] {
        let dir = Dir::new("tag");
        let clock: Arc<dyn Clock> = Arc::new(FixedClock);
        let http = FakeHttp::new(clock.clone());
        let system = FakeSystem::default();
        let msi = b"installer".to_vec();
        let list = serde_json::to_vec(&[api_release(tag, false, 600, msi.len())]).unwrap();
        http.answer(RELEASES_API_URL, 200, &list, None);
        serve_assets(&http, "0.2.1", 600, &msi);
        let selected = select_release(
            &list,
            UpdateChannel::Stable,
            &Version::parse("0.2.0").unwrap(),
        )
        .unwrap();
        let mut u = updater(
            &dir,
            services(&http, clock, &system, None),
            UpdateConfig::default(),
            "0.2.0",
        );
        u.check().await;
        let offered = u.status().available.is_some();
        u.install("0.2.1").await;
        let error = u.status().install_error.map(|p| p.code);
        assert!(
            !offered || error.is_none(),
            "{tag}: angeboten, select_release liefert is_genuine = {:?}, Installation: {error:?}",
            selected.as_ref().map(ReleaseInfo::is_genuine)
        );
        // Nach der Behebung: weder ausgewählt noch angeboten, und nichts geladen.
        assert!(selected.is_none(), "{tag}: ausgewählt");
        assert!(!offered, "{tag}: angeboten");
        assert_eq!(error.as_deref(), Some("no-update"), "{tag}");
        assert!(system.0.lock().unwrap().is_empty());
        assert_eq!(http.seen().len(), 1, "{tag}: nur die Liste abgefragt");
    }
}

/// P7v4-N1 (Teil, behoben): Eine Vorabversion aus `update.json` mit `prerelease: false` gilt
/// nicht mehr als echt und wird in keinem Kanal angeboten; mit `prerelease: true` nur im Kanal
/// `prerelease`. Vorher wurde sie im Kanal `stable` angeboten.
#[test]
fn eine_vorabversion_aus_update_json_nie_im_kanal_stable() {
    let clock: Arc<dyn Clock> = Arc::new(FixedClock);
    let http = FakeHttp::new(clock.clone());
    let prerelease = UpdateConfig {
        channel: UpdateChannel::Prerelease,
        ..UpdateConfig::default()
    };
    let offered = |release: &ReleaseInfo, config: &UpdateConfig| {
        let dir = Dir::new("pre");
        write_state(&dir, release);
        let u = updater(
            &dir,
            services(&http, clock.clone(), &FakeSystem::default(), None),
            config.clone(),
            "0.2.0",
        );
        u.status().available.map(|r| r.version)
    };
    let mut release = genuine("0.3.0-rc.1", 700, 701, 9);
    release.prerelease = false;
    assert!(
        !release.is_genuine(),
        "das Kennzeichen widerspricht der Version"
    );
    assert_eq!(
        offered(&release, &UpdateConfig::default()),
        None,
        "eine Vorabversion im Kanal stable"
    );
    assert_eq!(offered(&release, &prerelease), None, "nicht echt");
    release.prerelease = true;
    assert!(release.is_genuine());
    assert_eq!(offered(&release, &UpdateConfig::default()), None);
    assert_eq!(
        offered(&release, &prerelease).as_deref(),
        Some("0.3.0-rc.1")
    );
}
