//! Reviewer-Tests (P5v8), übernommen aus review-tests/phase-5-attempt-8.rs (Bericht: docs/reviews/phase-5-attempt-8.md).
//! Die Tests zu den Befunden (vorher mit dem Präfix `befund_`) bestehen nach der Behebung;
//! die übrigen sind Gegenproben. Kopf des Reviewers:
//!
// Reviewer-Tests Phase 5 (Network, home and services), Versuch 8 (Nachtrag, Twitch aus
// Zuletzt verwendet).
//
// Geprüfter Stand: 8f9bb6e (Zweig recent-and-panel). Gehört nach
// crates/integrations/tests/review_phase5_v8.rs. Tests mit dem Präfix `befund_` beschreiben das
// ERWARTETE Verhalten und schlagen mit diesem Stand fehl; sie belegen Befunde in
// docs/reviews/phase-5-attempt-8.md. Die übrigen Tests sind Gegenproben und bestehen.
//
// Kein Test spricht mit Twitch: alle Server sind wiremock-Instanzen auf 127.0.0.1, die
// Zugangsdaten sind Platzhalter in einem `MemoryStore`. Der Browser ist ein Stand-in
// (`FakeDesktop`); als „Streamlink“ dient `where.exe`, das sofort mit einem Fehler endet.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use indexmap::IndexMap;
use parking_lot::Mutex;
use scry_core::{
    Action, Badge, Engine, EngineConfig, History, Item, Provider, RecordingPlatform, SearchUpdate,
    Tone,
};
use scry_integrations::Ctx;
use scry_integrations::twitch::{Desktop, Endpoints, Running, Twitch, TwitchProvider};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use tokio::sync::mpsc::UnboundedReceiver;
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

/// Ein Twitch-Eintrag mit `extra`, angemeldet, die Liste bei wiremock (noch nicht gelesen).
async fn twitch(extra: &str, streamlink: Option<PathBuf>, mount_list: bool) -> Setup {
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
    if mount_list {
        Mock::given(method("GET"))
            .and(path("/helix/streams/followed"))
            .respond_with(json(LIVE))
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/helix/users"))
        .respond_with(json(r#"{"data":[]}"#))
        .mount(&server)
        .await;
    let cfg = scry_config::load_str(&format!(
        "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"cid123\"\n{extra}"
    ))
    .config
    .integrations
    .twitch
    .remove(0);
    let endpoints = Endpoints {
        api: format!("{}/helix/", server.uri()).parse().unwrap(),
        id: format!("{}/oauth2/", server.uri()).parse().unwrap(),
    };
    let t = Twitch::with_programs(cfg, ctx, &endpoints, streamlink, None).unwrap();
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

async fn last(mut rx: UnboundedReceiver<SearchUpdate>) -> SearchUpdate {
    let mut last = None;
    while let Ok(Some(u)) = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await {
        let done = u.done;
        last = Some(u);
        if done {
            break;
        }
    }
    last.expect("ein Update")
}

/// Die Kopie im Verlauf, wie sie entstand, als Enter noch die Seite öffnete.
fn old_copy(provider_id: &str, login: &str, title: &str) -> Item {
    Item::new(format!("{provider_id}:{login}"), title)
        .subtitle("Factorio · Megabase")
        .badge(Badge::new("1,234 viewers", Tone::Neutral))
        .action(Action::open(format!("https://www.twitch.tv/{login}")))
}

fn engine(p: &TwitchProvider) -> (Engine, Arc<History>) {
    let history = Arc::new(History::in_memory(Duration::from_secs(14 * 86_400)).unwrap());
    let e = Engine::new(
        Arc::new(RecordingPlatform::default()),
        Some(history.clone()),
        EngineConfig {
            remote_debounce: Duration::ZERO,
            ..EngineConfig::default()
        },
    );
    e.set_providers(vec![Arc::new(p.clone())], &IndexMap::new());
    (e, history)
}

// --- Gegenproben (bestehen) ---------------------------------------------------------------------

/// Der Weg des Auftraggebers Ende zu Ende über die Engine: eine alte Kopie im Verlauf (Enter
/// öffnete die Seite), Scry frisch gestartet, keine Suche mit `tw`. Die leere Eingabe zeigt den
/// Kanal mit „watch“ vorn, Enter liest die Liste und führt den Kanal im Provider aus, nicht im
/// Browser der Engine. Danach steht die frische Kopie im Verlauf.
#[tokio::test]
async fn zuletzt_verwendet_ueber_die_engine_fuehrt_die_heutige_aktion_aus() {
    let s = twitch("chat = \"browser\"\n", None, true).await;
    let id = s.provider.info().id;
    let (e, history) = engine(&s.provider);
    history
        .record(&old_copy(&id, "somestreamer", "SomeStreamer"), "tw some")
        .unwrap();
    let u = last(e.search("")).await;
    assert_eq!(u.items.len(), 1);
    let item = &u.items[0].item;
    assert_eq!(item.id, format!("{id}:somestreamer"));
    let actions: Vec<_> = item.actions.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(actions, ["watch", "browser", "chat", "copy-url"]);
    assert_eq!(count(&s.server, "/helix/streams/followed").await, 0);

    e.execute(&item.id, "watch", None, "").await.unwrap();
    assert_eq!(count(&s.server, "/helix/streams/followed").await, 1);
    assert_eq!(
        s.desktop.calls.lock().as_slice(),
        [
            "open https://www.twitch.tv/somestreamer",
            "open https://www.twitch.tv/popout/somestreamer/chat?popout="
        ]
    );
    let stored = &history.recent(1).unwrap()[0];
    assert_eq!(stored.actions[0].id, "watch");
}

/// Der Fall der Beschwerde: Enter öffnet Streamlink. Aus der Liste „Zuletzt verwendet“ ist die
/// erste Aktion „watch“, und Enter startet das Programm (hier `where.exe`, das sofort mit einem
/// Fehler endet), nicht den Browser.
#[cfg(windows)]
#[tokio::test]
async fn zuletzt_verwendet_mit_streamlink_startet_streamlink_nicht_den_browser() {
    let windir =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let fake = windir.join(r"System32\where.exe");
    assert!(fake.is_file());
    let s = twitch("open_with = \"streamlink\"\n", Some(fake), true).await;
    let id = s.provider.info().id;
    let (e, history) = engine(&s.provider);
    history
        .record(&old_copy(&id, "somestreamer", "SomeStreamer"), "tw some")
        .unwrap();
    let u = last(e.search("")).await;
    let item = &u.items[0].item;
    assert_eq!(item.actions[0].id, "watch");
    let r = e.execute(&item.id, "watch", None, "").await;
    match r {
        Ok(_) => {}
        Err(err) => assert!(err.to_string().contains("Streamlink"), "{err}"),
    }
    assert!(
        s.desktop.calls.lock().is_empty(),
        "Browser geöffnet: {:?}",
        s.desktop.calls.lock()
    );
}

/// Ein Kanal, der offline ist, sagt es; ein zweiter Versuch innerhalb der Cache-Zeit fragt
/// Twitch nicht erneut.
#[tokio::test]
async fn offline_kanal_sagt_es_und_fragt_nicht_bei_jedem_enter() {
    let s = twitch("chat = \"browser\"\n", None, true).await;
    for _ in 0..2 {
        let e = s
            .provider
            .execute("gone_offline", "watch", &serde_json::Value::Null)
            .await
            .unwrap_err();
        assert!(
            e.message.contains("gone_offline is not live right now"),
            "{}",
            e.message
        );
    }
    assert_eq!(count(&s.server, "/helix/streams/followed").await, 1);
    assert!(s.desktop.calls.lock().is_empty());
}

/// Ohne Anmeldung oder bei einem Fehler der Liste wird nichts geöffnet, die Meldung kommt vom
/// Abruf.
#[tokio::test]
async fn liste_nicht_lesbar_oeffnet_nichts() {
    let s = twitch("chat = \"browser\"\n", None, false).await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&s.server)
        .await;
    let r = s
        .provider
        .execute("somestreamer", "watch", &serde_json::Value::Null)
        .await;
    assert!(r.is_err());
    assert!(s.desktop.calls.lock().is_empty());
}

/// `refresh` lässt Kennung, Titel, Untertitel und Symbol der Kopie, ersetzt nur die Aktionen.
#[tokio::test]
async fn refresh_ersetzt_nur_die_aktionen() {
    let s = twitch("", None, true).await;
    let id = s.provider.info().id;
    let old = old_copy(&id, "somestreamer", "SomeStreamer");
    let fresh = s.provider.refresh("somestreamer", old.clone());
    assert_eq!(fresh.id, old.id);
    assert_eq!(fresh.title, old.title);
    assert_eq!(fresh.subtitle, old.subtitle);
    let ids: Vec<_> = fresh.actions.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["open", "chat", "copy-url"]);
}

// --- Befunde (schlagen fehl) --------------------------------------------------------------------

/// P5v8-N1: Ein Kanal der Liste „Zuletzt verwendet“ trägt weiter die Zuschauerzahl und den
/// Stream-Titel vom Tag der Nutzung. Ist er laut der geladenen Liste offline, sieht er dennoch
/// live aus, und Enter meldet erst danach „is not live right now“. Erwartet: Die alte
/// Zuschauerzahl erscheint nicht als aktuelle.
#[tokio::test]
async fn p5v8_n1_offline_kanal_zeigt_keine_alte_zuschauerzahl() {
    let s = twitch("chat = \"browser\"\n", None, true).await;
    let id = s.provider.info().id;
    // Die Liste ist geladen (eine Suche mit `tw`); `oldstreamer` ist nicht darin.
    s.provider.0.inventory().await.unwrap();
    let fresh = s
        .provider
        .refresh("oldstreamer", old_copy(&id, "oldstreamer", "OldStreamer"));
    assert!(
        fresh.badges.iter().all(|b| !b.text.contains("viewers")),
        "alte Zuschauerzahl: {:?}",
        fresh.badges
    );
}

/// P5v8-N2: Doku und CHANGELOG sagen, ein Kanal, der nicht in der geladenen Liste steht, werde
/// in einer frischen gesucht. `listed` nimmt aber `inventory()`, und das liefert die Liste aus
/// dem Cache, solange sie jünger als 30 s ist. Ein Kanal, der in dieser Zeit live geht, heißt
/// „is not live right now“, obwohl Twitch ihn schon meldet. Erwartet: bei fehlendem Kanal eine
/// wirklich frische Liste (`get_fresh`).
#[tokio::test]
async fn p5v8_n2_fehlender_kanal_wird_in_einer_frischen_liste_gesucht() {
    let s = twitch("chat = \"browser\"\n", None, false).await;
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
    // Die Liste wurde eben geladen (eine Suche), `latecomer` ging gerade danach live.
    s.provider.0.inventory().await.unwrap();
    let r = s
        .provider
        .execute("latecomer", "watch", &serde_json::Value::Null)
        .await;
    assert!(r.is_ok(), "{:?}", r.err().map(|e| e.message));
}
