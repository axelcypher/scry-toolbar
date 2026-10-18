// Reviewer-Tests (P5v9), übernommen aus review-tests/phase-5-attempt-9.rs (Bericht: docs/reviews/phase-5-attempt-9.md); Gegenproben.
//
// Reviewer-Tests Phase 5 (Network, home and services), Versuch 9 (Nachtrag, Twitch aus
// Zuletzt verwendet).
//
// Geprüfter Stand: c7d3332 (Zweig recent-and-panel). Gehört nach
// crates/integrations/tests/review_phase5_v9.rs. Alle Tests sind Gegenproben oder Messungen und
// bestehen mit diesem Stand; sie prüfen die Offline-Merkliste in `listed` und `refresh` über die
// übernommenen Tests hinaus. Die Messung zu gleichzeitigen Aufrufen hält fest, was ist (zwei
// Abrufe), und belegt P5v9-N1 in docs/reviews/phase-5-attempt-9.md; der Launcher selbst ruft
// nicht gleichzeitig auf.
//
// Kein Test spricht mit Twitch: alle Server sind wiremock-Instanzen auf 127.0.0.1, die
// Zugangsdaten sind Platzhalter in einem `MemoryStore`. Der Browser ist ein Stand-in
// (`FakeDesktop`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use scry_core::{Action, Badge, Item, Provider, Tone};
use scry_integrations::Ctx;
use scry_integrations::twitch::{Desktop, Endpoints, Running, Twitch, TwitchProvider};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

// --- Hilfen -------------------------------------------------------------------------------------

#[derive(Debug, Default)]
struct FakeDesktop {
    calls: Mutex<Vec<String>>,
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
        Ok(Running::No)
    }
}

fn json(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
}

const LIVE: &str = r#"{"data":[{"user_id":"7","user_login":"somestreamer","user_name":"SomeStreamer",
  "game_name":"Factorio","title":"Megabase","viewer_count":12,"tags":[]}],"pagination":{}}"#;
const LIVE_TOO: &str = r#"{"data":[{"user_id":"7","user_login":"somestreamer","user_name":"SomeStreamer",
  "game_name":"Factorio","title":"Megabase","viewer_count":12,"tags":[]},
  {"user_id":"8","user_login":"latecomer","user_name":"Latecomer",
  "game_name":"Chess","title":"Blitz","viewer_count":3,"tags":[]}],"pagination":{}}"#;

struct Setup {
    server: MockServer,
    provider: TwitchProvider,
    desktop: Arc<FakeDesktop>,
}

/// Ein Twitch-Eintrag mit Chat im Browser, angemeldet, ohne Liste bei wiremock.
async fn twitch() -> Setup {
    let server = MockServer::start().await;
    let store = Arc::new(MemoryStore::default());
    let now = chrono::Utc::now().timestamp();
    let session = format!(
        r#"{{"user_id":"42","login":"viewer","access_token":"access-1","refresh_token":"refresh-1","expires_at":{}}}"#,
        now + 3600
    );
    store
        .write("scry/twitch/me", &SecretString::new(session), None)
        .unwrap();
    let ctx = Ctx {
        secrets: Secrets::new(store, None),
        german: false,
    };
    Mock::given(method("GET"))
        .and(path("/helix/users"))
        .respond_with(json(r#"{"data":[]}"#))
        .mount(&server)
        .await;
    let cfg = scry_config::load_str(
        "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"cid123\"\nchat = \"browser\"\n",
    )
    .config
    .integrations
    .twitch
    .remove(0);
    let endpoints = Endpoints {
        api: format!("{}/helix/", server.uri()).parse().unwrap(),
        id: format!("{}/oauth2/", server.uri()).parse().unwrap(),
    };
    let t = Twitch::with_programs(cfg, ctx, &endpoints, None, None).unwrap();
    let desktop = Arc::new(FakeDesktop::default());
    t.set_desktop(desktop.clone());
    Setup {
        server,
        provider: TwitchProvider(t),
        desktop,
    }
}

async fn count(server: &MockServer, p: &str) -> usize {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|r| r.url.path() == p)
        .count()
}

async fn watch(s: &Setup, login: &str) -> Result<(), String> {
    s.provider
        .execute(login, "watch", &serde_json::Value::Null)
        .await
        .map(|_| ())
        .map_err(|e| e.message)
}

// --- Gegenproben (bestehen) ---------------------------------------------------------------------

/// Die Merkliste gilt je Kanal und steht hinter der geladenen Liste:
///
/// 1. `latecomer` fehlt in der ersten Liste: ein Abruf, „not live“, gemerkt.
/// 2. Noch einmal `latecomer`: kein Abruf.
/// 3. `gone_offline` ist nicht gemerkt: ein frischer Abruf. Diese Liste zeigt `latecomer` live.
/// 4. `latecomer` steht jetzt in der geladenen Liste und startet, obwohl er gemerkt ist.
#[tokio::test]
async fn merkliste_je_kanal_und_die_geladene_liste_geht_vor() {
    let s = twitch().await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(json(LIVE))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&s.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(json(LIVE_TOO))
        .with_priority(2)
        .mount(&s.server)
        .await;
    let followed = "/helix/streams/followed";

    let e = watch(&s, "latecomer").await.unwrap_err();
    assert!(e.contains("latecomer is not live right now"), "{e}");
    assert_eq!(count(&s.server, followed).await, 1);

    watch(&s, "latecomer").await.unwrap_err();
    assert_eq!(count(&s.server, followed).await, 1, "gemerkt: kein Abruf");

    watch(&s, "gone_offline").await.unwrap_err();
    assert_eq!(count(&s.server, followed).await, 2, "anderer Kanal: frisch");

    watch(&s, "latecomer").await.unwrap();
    assert_eq!(count(&s.server, followed).await, 2);
    assert_eq!(
        s.desktop.calls.lock().as_slice(),
        [
            "open https://www.twitch.tv/latecomer",
            "open https://www.twitch.tv/popout/latecomer/chat?popout="
        ]
    );
}

/// Ein Kanal in der geladenen Liste fragt Twitch beim Start gar nicht; nur der fehlende tut es.
#[tokio::test]
async fn kanal_in_der_geladenen_liste_fragt_nicht() {
    let s = twitch().await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(json(LIVE))
        .mount(&s.server)
        .await;
    s.provider.0.inventory().await.unwrap();
    assert_eq!(count(&s.server, "/helix/streams/followed").await, 1);
    watch(&s, "somestreamer").await.unwrap();
    assert_eq!(count(&s.server, "/helix/streams/followed").await, 1);
}

/// Ein ungültiger Name kommt nicht in die Merkliste und fragt Twitch nicht.
#[tokio::test]
async fn ungueltiger_name_fragt_nicht() {
    let s = twitch().await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(json(LIVE))
        .mount(&s.server)
        .await;
    for _ in 0..2 {
        let e = watch(&s, "Bad Name").await.unwrap_err();
        assert!(e.contains("is no Twitch channel"), "{e}");
    }
    assert_eq!(count(&s.server, "/helix/streams/followed").await, 0);
}

/// `refresh` nimmt die Zuschauerzahl weg, lässt aber den Untertitel („Spiel · Titel“) vom Tag
/// der Nutzung stehen, auch wenn der Kanal laut geladener Liste etwas anderes spielt. Hält den
/// Rest von P5v8-N1 fest.
#[tokio::test]
async fn refresh_laesst_den_alten_untertitel() {
    let s = twitch().await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(json(LIVE))
        .mount(&s.server)
        .await;
    s.provider.0.inventory().await.unwrap();
    let id = s.provider.info().id;
    let old = Item::new(format!("{id}:somestreamer"), "SomeStreamer")
        .subtitle("Chess · Old title")
        .badge(Badge::new("1,234 viewers", Tone::Neutral))
        .action(Action::open("https://www.twitch.tv/somestreamer"));
    let fresh = s.provider.refresh("somestreamer", old);
    assert!(fresh.badges.is_empty());
    assert_eq!(fresh.subtitle.as_deref(), Some("Chess · Old title"));
}

// --- Messung ------------------------------------------------------------------------------------

/// P5v9-N1: Zwei gleichzeitige Starts desselben fehlenden Kanals fragen Twitch zweimal:
/// `get_fresh` reiht die Abrufe hinter der Sperre auf, bündelt sie aber nicht, und die
/// Merkliste wird erst nach dem Abruf geschrieben. Gemessen: 2 Abrufe. Beide melden „not live“,
/// nichts öffnet. Der Launcher selbst wartet mit dem nächsten Enter auf das vorige.
#[tokio::test]
async fn gleichzeitige_starts_fragen_zweimal() {
    let s = twitch().await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(json(LIVE).set_delay(Duration::from_millis(300)))
        .mount(&s.server)
        .await;
    let (a, b) = tokio::join!(watch(&s, "gone_offline"), watch(&s, "gone_offline"));
    assert!(a.is_err() && b.is_err());
    let n = count(&s.server, "/helix/streams/followed").await;
    assert_eq!(n, 2, "Abrufe für zwei gleichzeitige Starts");
    assert!(s.desktop.calls.lock().is_empty());
}
