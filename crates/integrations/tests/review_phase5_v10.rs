//! Reviewer-Tests (P5v10), übernommen aus review-tests/phase-5-attempt-10.rs (Bericht: docs/reviews/phase-5-attempt-10.md).
//! Die Messung zu P5v10-N2 (vorher `messung_ein_leerer_text_bei_client_id_verwirft_den_eintrag`)
//! ist nach der Behebung umgedreht; die übrigen Tests sind Gegenproben. Kopf des Reviewers:
//!
// Reviewer-Tests Phase 5 (Network, home and services), Versuch 10 (Nachtrag, Twitch: Cavea,
// eine Einstellung je Öffnungsweg, Client-ID aus Vault).
//
// Geprüfter Stand: 571bee8 (Zweig claude/project-thread-cvy8ts, PR #21 nach dev). Gehört nach
// crates/integrations/tests/review_phase5_v10.rs. Tests ohne Präfix sind Gegenproben und
// bestehen mit diesem Stand. Tests mit dem Präfix `messung_` halten den heutigen Stand fest, den
// docs/reviews/phase-5-attempt-10.md als Befund nennt; sie bestehen ebenfalls und sind nach
// einer Behebung umzudrehen.
//
// Kein Test spricht mit Twitch: alle Server sind wiremock-Instanzen auf 127.0.0.1, die
// Zugangsdaten sind Platzhalter in einem `MemoryStore`. Der Browser ist ein Stand-in
// (`FakeDesktop`). Als Streamlink, Cavea und Chatterino dienen auf Unix kleine Shell-Skripte,
// die ihren Namen und ihre Argumente in eine Datei schreiben (`#[cfg(unix)]`; auf Windows
// laufen diese Tests nicht).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use indexmap::IndexMap;
use parking_lot::Mutex;
use scry_config::AccessMode;
use scry_core::{
    Action, ActionKind, ActionOutcome, Engine, EngineConfig, Gestures, History, Item, Provider,
    ProviderError, ProviderErrorKind, ProviderInfo, Query, RecordingPlatform, Risk, SearchUpdate,
    async_trait,
};
use scry_integrations::Ctx;
use scry_integrations::twitch::{
    Desktop, Endpoints, Programs, Running, Twitch, TwitchProvider, sign_out, start_sign_in,
};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use tokio::sync::mpsc::UnboundedReceiver;
use wiremock::matchers::{header, method, path};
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

const CHANNEL: &str = "https://www.twitch.tv/somestreamer";
const CHAT: &str = "https://www.twitch.tv/popout/somestreamer/chat?popout=";

fn endpoints(server: &MockServer) -> Endpoints {
    Endpoints {
        api: format!("{}/helix/", server.uri()).parse().unwrap(),
        id: format!("{}/oauth2/", server.uri()).parse().unwrap(),
    }
}

/// Eine Anmeldung für `scry/twitch/me`, die in `expires_in` Sekunden abläuft.
fn session(store: &MemoryStore, expires_in: i64) {
    let now = chrono::Utc::now().timestamp();
    let s = format!(
        r#"{{"user_id":"42","login":"viewer","access_token":"access-1","refresh_token":"refresh-1","expires_at":{}}}"#,
        now + expires_in
    );
    store
        .write("scry/twitch/me", &SecretString::new(s), None)
        .unwrap();
}

fn standard_client_id(store: &MemoryStore, value: &str) {
    store
        .write_as(
            "apps/windows/scry/oauth/CLIENT_ID",
            &SecretString::new(value),
            None,
            "latinum",
        )
        .unwrap();
}

fn cfg(toml: &str) -> scry_config::integrations::TwitchConfig {
    let l = scry_config::load_str(&format!("[[integrations.twitch]]\nname = \"me\"\n{toml}"));
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
    l.config.integrations.twitch.into_iter().next().unwrap()
}

async fn requests(server: &MockServer) -> usize {
    server.received_requests().await.unwrap_or_default().len()
}

fn ids(item: &Item) -> Vec<&str> {
    item.actions.iter().map(|a| a.id.as_str()).collect()
}

// --- Gegenprobe: jede Geste nennt eine vorhandene Aktion mit dem richtigen Programm -------------

/// Ein Ordner mit Skripten `streamlink`, `cavea` und `chatterino`, die eine Zeile
/// `<name> <argumente>` in `log` anhängen.
#[cfg(unix)]
struct Recorder {
    dir: PathBuf,
    log: PathBuf,
}

#[cfg(unix)]
impl Recorder {
    fn new(tag: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let dir =
            std::env::temp_dir().join(format!("scry-review-p5v10-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("log");
        for name in ["streamlink", "cavea", "chatterino"] {
            let p = dir.join(name);
            std::fs::write(
                &p,
                format!("#!/bin/sh\necho \"{name} $*\" >> '{}'\n", log.display()),
            )
            .unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { dir, log }
    }

    fn program(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn take(&self) -> Vec<String> {
        let lines = std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        let _ = std::fs::remove_file(&self.log);
        lines
    }

    fn lines(&self) -> usize {
        std::fs::read_to_string(&self.log)
            .map(|s| s.lines().count())
            .unwrap_or(0)
    }
}

#[cfg(unix)]
impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Player {
    Browser,
    Streamlink,
    Cavea,
}

#[cfg(unix)]
impl Player {
    fn key(self) -> &'static str {
        match self {
            Player::Browser => "browser",
            Player::Streamlink => "streamlink",
            Player::Cavea => "cavea",
        }
    }
}

/// Was ein Programm-Start oder ein Browser-Aufruf hinterlässt.
#[cfg(unix)]
fn effect(p: Player) -> String {
    match p {
        Player::Browser => format!("open {CHANNEL}"),
        Player::Streamlink => format!("streamlink {CHANNEL} best"),
        Player::Cavea => "cavea --kanal somestreamer".to_owned(),
    }
}

/// Führt eine Aktion aus wie die Engine: `open` öffnet das Ziel, `invoke` geht an den Provider.
/// Liefert die Wirkungen sortiert (Browser-Aufrufe und gestartete Programme).
#[cfg(unix)]
async fn run(
    p: &TwitchProvider,
    desktop: &FakeDesktop,
    rec: &Recorder,
    action: &Action,
    expect: usize,
) -> Vec<String> {
    let mut out = match &action.kind {
        ActionKind::Open { target } => vec![format!("open {target}")],
        ActionKind::Invoke { command, .. } => {
            p.execute("somestreamer", command, &serde_json::Value::Null)
                .await
                .unwrap_or_else(|e| panic!("{command}: {}", e.message));
            // Cavea und Chatterino laufen ohne Warten: auf die Zeilen warten.
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while desktop
                .calls
                .lock()
                .iter()
                .filter(|c| !c.starts_with("front "))
                .count()
                + rec.lines()
                < expect
                && std::time::Instant::now() < deadline
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            // Nichts darf nachkommen.
            tokio::time::sleep(Duration::from_millis(60)).await;
            let mut v: Vec<String> = desktop
                .calls
                .lock()
                .drain(..)
                .filter(|c| !c.starts_with("front "))
                .collect();
            v.extend(rec.take());
            v
        }
        other => panic!("unerwartete Aktion {other:?}"),
    };
    out.sort();
    out
}

/// Alle Kombinationen aus Enter (`open_with`), Chat und gefundenen Programmen; Klick, Mittelklick
/// und Strg+Enter stehen auf Browser, Streamlink und Cavea, Umschalt+Enter bleibt leer. Jede
/// gesetzte Geste nennt eine Aktion des Ergebnisses, und diese Aktion öffnet den Kanal mit dem
/// Programm, das die Doku verspricht: das Programm von Enter → genau das, was Enter tut (mit
/// Chat, außer bei Cavea); ein anderes → nur der Kanal dort; ein fehlendes → der Browser.
#[cfg(unix)]
#[tokio::test]
async fn jede_geste_oeffnet_das_versprochene_programm_in_allen_kombinationen() {
    let players = [Player::Browser, Player::Streamlink, Player::Cavea];
    let mut n = 0;
    for open_with in players {
        for chat in ["none", "browser", "chatterino"] {
            for streamlink_found in [false, true] {
                for cavea_found in [false, true] {
                    n += 1;
                    let rec = Recorder::new(&format!("m{n}"));
                    let server = MockServer::start().await;
                    Mock::given(method("GET"))
                        .and(path("/helix/streams/followed"))
                        .respond_with(json(LIVE))
                        .mount(&server)
                        .await;
                    Mock::given(method("GET"))
                        .and(path("/helix/users"))
                        .respond_with(json(r#"{"data":[]}"#))
                        .mount(&server)
                        .await;
                    let store = Arc::new(MemoryStore::default());
                    session(&store, 3600);
                    let ctx = Ctx {
                        secrets: Secrets::new(store, None),
                        german: false,
                    };
                    let c = cfg(&format!(
                        "client_id = \"cid123\"\nopen_with = \"{}\"\nchat = \"{chat}\"\n\
                         click = \"browser\"\nmiddle_click = \"streamlink\"\nctrl_enter = \"cavea\"\n",
                        open_with.key()
                    ));
                    let programs = Programs {
                        streamlink: streamlink_found.then(|| rec.program("streamlink")),
                        cavea: cavea_found.then(|| rec.program("cavea")),
                        chatterino: Some(rec.program("chatterino")),
                    };
                    let t = Twitch::with_players(c, ctx, &endpoints(&server), programs).unwrap();
                    let desktop = Arc::new(FakeDesktop::default());
                    t.set_desktop(desktop.clone());
                    let p = TwitchProvider(t);
                    let label = format!(
                        "open_with={open_with:?} chat={chat} streamlink={streamlink_found} cavea={cavea_found}"
                    );

                    let items = p.search(&Query::parse("tw ", 1)).await.unwrap();
                    let item = items
                        .iter()
                        .find(|i| i.id == "somestreamer")
                        .unwrap_or_else(|| panic!("{label}: kein Kanal"));
                    let g = item.gestures.clone();
                    assert_eq!(g.shift_enter, None, "{label}");
                    // Keine Aktion doppelt, jede Geste in der Liste.
                    let mut seen = ids(item);
                    seen.sort_unstable();
                    seen.dedup();
                    assert_eq!(seen.len(), item.actions.len(), "{label}: {:?}", ids(item));

                    let found = |pl: Player| match pl {
                        Player::Browser => Player::Browser,
                        Player::Streamlink if streamlink_found => Player::Streamlink,
                        Player::Cavea if cavea_found => Player::Cavea,
                        _ => Player::Browser,
                    };
                    let enter = found(open_with);
                    let mut enter_effect = vec![effect(enter)];
                    if enter != Player::Cavea {
                        match chat {
                            "browser" => enter_effect.push(format!("open {CHAT}")),
                            "chatterino" => {
                                enter_effect.push("chatterino --activate t:somestreamer".into());
                            }
                            _ => {}
                        }
                    }
                    enter_effect.sort();

                    // Enter selbst.
                    let first = item.actions[0].clone();
                    let got = run(&p, &desktop, &rec, &first, enter_effect.len()).await;
                    assert_eq!(got, enter_effect, "{label}: Enter ({})", first.id);

                    for (gesture, id, wanted) in [
                        ("click", &g.click, Player::Browser),
                        ("middle_click", &g.middle_click, Player::Streamlink),
                        ("ctrl_enter", &g.ctrl_enter, Player::Cavea),
                    ] {
                        let id = id
                            .as_deref()
                            .unwrap_or_else(|| panic!("{label}: {gesture} nicht gesetzt"));
                        let action = item
                            .find_action(id)
                            .unwrap_or_else(|| {
                                panic!("{label}: {gesture} nennt {id}, nicht in {:?}", ids(item))
                            })
                            .clone();
                        let expected = if found(wanted) == enter {
                            enter_effect.clone()
                        } else {
                            vec![effect(found(wanted))]
                        };
                        let got = run(&p, &desktop, &rec, &action, expected.len()).await;
                        assert_eq!(got, expected, "{label}: {gesture} → {id}");
                    }
                }
            }
        }
    }
    assert_eq!(n, 36);
}

/// Cavea bekommt genau `--kanal <login>`; ein Kanal, der nicht in der Liste steht, startet
/// nichts, auch nicht über Enter.
#[cfg(unix)]
#[tokio::test]
async fn cavea_startet_nur_fuer_kanaele_der_liste_und_mit_genau_zwei_argumenten() {
    let rec = Recorder::new("args");
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(json(LIVE))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/helix/users"))
        .respond_with(json(r#"{"data":[]}"#))
        .mount(&server)
        .await;
    let store = Arc::new(MemoryStore::default());
    session(&store, 3600);
    let ctx = Ctx {
        secrets: Secrets::new(store, None),
        german: false,
    };
    let programs = Programs {
        cavea: Some(rec.program("cavea")),
        ..Programs::default()
    };
    let t = Twitch::with_players(
        cfg("client_id = \"cid123\"\nopen_with = \"cavea\"\n"),
        ctx,
        &endpoints(&server),
        programs,
    )
    .unwrap();
    t.set_desktop(Arc::new(FakeDesktop::default()));
    let p = TwitchProvider(t);
    for bad in [
        "not_listed",
        "--kanal",
        "x y",
        "a&calc",
        "somestreamer --update",
    ] {
        for cmd in ["watch", "cavea"] {
            assert!(
                p.execute(bad, cmd, &serde_json::Value::Null).await.is_err(),
                "{bad} {cmd}"
            );
        }
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(rec.lines(), 0);
    p.execute("somestreamer", "watch", &serde_json::Value::Null)
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while rec.lines() == 0 && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(rec.take(), ["cavea --kanal somestreamer"]);
}

// --- Gegenprobe: Gesten über Engine und Verlauf -------------------------------------------------

fn engine(providers: Vec<Arc<dyn Provider>>) -> (Engine, Arc<History>) {
    let history = Arc::new(History::in_memory(Duration::from_secs(14 * 86_400)).unwrap());
    let e = Engine::new(
        Arc::new(RecordingPlatform::default()),
        Some(history.clone()),
        EngineConfig {
            remote_debounce: Duration::ZERO,
            ..EngineConfig::default()
        },
    );
    e.set_providers(providers, &IndexMap::new());
    (e, history)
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

/// Eine alte Kopie im Verlauf (ohne Gesten, aus der Zeit vor dem Nachtrag) bekommt in „Zuletzt
/// verwendet“ die Gesten der heutigen Einstellung; jede nennt eine Aktion der Kopie. Nach dem
/// Ausführen über die Engine steht die Kopie mit den Gesten im Verlauf.
#[tokio::test]
async fn zuletzt_verwendet_bekommt_die_heutigen_gesten() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(json(LIVE))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/helix/users"))
        .respond_with(json(r#"{"data":[]}"#))
        .mount(&server)
        .await;
    let store = Arc::new(MemoryStore::default());
    session(&store, 3600);
    let ctx = Ctx {
        secrets: Secrets::new(store, None),
        german: false,
    };
    // Cavea ist da (ein Pfad genügt, ausgeführt wird hier nur der Browser).
    let programs = Programs {
        cavea: Some(PathBuf::from("/nonexistent/Cavea.exe")),
        ..Programs::default()
    };
    let t = Twitch::with_players(
        cfg(
            "client_id = \"cid123\"\nchat = \"browser\"\nclick = \"cavea\"\n\
             middle_click = \"browser\"\nshift_enter = \"cavea\"\n",
        ),
        ctx,
        &endpoints(&server),
        programs,
    )
    .unwrap();
    let desktop = Arc::new(FakeDesktop::default());
    t.set_desktop(desktop.clone());
    let p = TwitchProvider(t);
    let id = p.info().id;
    let (e, history) = engine(vec![Arc::new(p.clone())]);
    let old = Item::new(format!("{id}:somestreamer"), "SomeStreamer")
        .action(Action::open(CHANNEL.to_owned()));
    history.record(&old, "tw some").unwrap();

    let u = last(e.search("")).await;
    assert_eq!(u.items.len(), 1);
    let item = &u.items[0].item;
    assert_eq!(ids(item), ["watch", "browser", "cavea", "chat", "copy-url"]);
    let expected = Gestures {
        click: Some("cavea".into()),
        // Gleiches Programm wie Enter: Enter samt Chat.
        middle_click: Some("watch".into()),
        ctrl_enter: None,
        shift_enter: Some("cavea".into()),
    };
    assert_eq!(item.gestures, expected);

    // Der Mittelklick über die Engine: Seite und Chat.
    e.execute(&item.id, "watch", None, "").await.unwrap();
    assert_eq!(
        desktop.calls.lock().as_slice(),
        [format!("open {CHANNEL}"), format!("open {CHAT}")]
    );
    let stored = &history.recent(1).unwrap()[0];
    assert_eq!(stored.gestures, expected);
}

/// Ein entfernter Provider im Nur-Lesen-Modus: Die Engine verwirft Programmstarts und
/// Änderungen, und mit ihnen die Gesten, die darauf zeigten. Eine Geste auf eine bleibende
/// Aktion bleibt. Im Verlauf gilt dasselbe für die Aktionen, die „Zuletzt verwendet“ nicht
/// ausführt (nur sichere).
struct Remote {
    info: ProviderInfo,
}

#[async_trait]
impl Provider for Remote {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn search(&self, _query: &Query) -> Result<Vec<Item>, ProviderError> {
        Ok(vec![
            Item::new("vm", "vm-01")
                .action(Action::open("https://pve.example.internal/#vm"))
                .action(Action::new(
                    "run",
                    "Run",
                    Risk::Safe,
                    ActionKind::Launch {
                        program: r"\\host.example.internal\share\x.exe".into(),
                        args: Vec::new(),
                        cwd: None,
                        elevated: false,
                    },
                ))
                .action(Action::invoke(
                    "stop",
                    "Stop",
                    Risk::Dangerous,
                    serde_json::Value::Null,
                ))
                .action(Action::invoke(
                    "restart",
                    "Restart",
                    Risk::Change,
                    serde_json::Value::Null,
                ))
                .action(Action::copy(
                    "copy-url",
                    "Copy",
                    "https://pve.example.internal/",
                ))
                .gestures(Gestures {
                    click: Some("run".into()),
                    middle_click: Some("stop".into()),
                    ctrl_enter: Some("copy-url".into()),
                    shift_enter: Some("restart".into()),
                }),
        ])
    }

    async fn execute(
        &self,
        _item_id: &str,
        _command: &str,
        _args: &serde_json::Value,
    ) -> Result<ActionOutcome, ProviderError> {
        Ok(ActionOutcome::closed())
    }
}

#[tokio::test]
async fn die_engine_nimmt_gesten_verworfener_aktionen_mit() {
    // Nur lesen: Stop und Restart fallen, Launch fällt als entfernter Provider immer.
    let ro = Arc::new(Remote {
        info: ProviderInfo::remote("pve", "PVE").mode(AccessMode::ReadOnly),
    });
    let (e, _) = engine(vec![ro]);
    let u = last(e.search("vm")).await;
    let item = &u.items[0].item;
    assert_eq!(ids(item), ["open", "copy-url"]);
    assert_eq!(
        item.gestures,
        Gestures {
            ctrl_enter: Some("copy-url".into()),
            ..Gestures::default()
        }
    );

    // Voller Zugriff: Stop und Restart bleiben in der Suche; im Verlauf nur sichere Aktionen.
    let full = Arc::new(Remote {
        info: ProviderInfo::remote("pve", "PVE"),
    });
    let (e, history) = engine(vec![full]);
    let u = last(e.search("vm")).await;
    let item = u.items[0].item.clone();
    assert_eq!(ids(&item), ["open", "stop", "restart", "copy-url"]);
    assert_eq!(item.gestures.click, None);
    assert_eq!(item.gestures.middle_click.as_deref(), Some("stop"));
    assert_eq!(item.gestures.shift_enter.as_deref(), Some("restart"));
    e.execute(&item.id, "copy-url", None, "vm").await.unwrap();
    let stored = &history.recent(1).unwrap()[0];
    assert_eq!(ids(stored), ["open", "copy-url"]);
    assert_eq!(
        stored.gestures,
        Gestures {
            ctrl_enter: Some("copy-url".into()),
            ..Gestures::default()
        }
    );
    let recent = last(e.search("")).await;
    assert_eq!(recent.items[0].item.gestures, stored.gestures);
}

// --- Client-ID -----------------------------------------------------------------------------------

async fn provider_without_client_id(
    store: Arc<MemoryStore>,
    server: &MockServer,
) -> TwitchProvider {
    let ctx = Ctx {
        secrets: Secrets::new(store, None),
        german: true,
    };
    let t = Twitch::with_players(cfg(""), ctx, &endpoints(server), Programs::default()).unwrap();
    t.set_desktop(Arc::new(FakeDesktop::default()));
    TwitchProvider(t)
}

/// Ein Wert im Standardeintrag, der keine Client-ID ist, geht nie hinaus: weder an die Liste
/// noch an die Erneuerung. Die Meldung nennt ihn nicht.
#[tokio::test]
async fn eine_ungueltige_client_id_aus_dem_tresor_wird_nicht_gesendet() {
    let server = MockServer::start().await;
    let store = Arc::new(MemoryStore::default());
    standard_client_id(&store, "cid123\r\nX-Evil: 1");
    session(&store, 3600);
    let p = provider_without_client_id(store.clone(), &server).await;
    let e = p.search(&Query::parse("tw ", 1)).await.unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Config);
    assert!(!e.message.contains("Evil"), "{}", e.message);
    // P5v10-N2 (behoben): Die Meldung nennt die Herkunft des Werts.
    assert!(
        e.message.contains("apps/windows/scry/oauth/CLIENT_ID"),
        "{}",
        e.message
    );
    // Auch mit fälliger Erneuerung.
    session(&store, 5);
    let p = provider_without_client_id(store.clone(), &server).await;
    let e = p.search(&Query::parse("tw ", 1)).await.unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Config);
    assert_eq!(requests(&server).await, 0);
    // Die Anmeldung bleibt.
    assert!(store.read("scry/twitch/me").unwrap().is_some());
}

/// Fehlt der Standardeintrag, meldet sich die Anmeldung nicht ab (keine Anfrage, die mit einer
/// 400 die Anmeldung löschen könnte), und die Meldung nennt den Eintrag und die Vault-Quelle.
#[tokio::test]
async fn ein_fehlender_standardeintrag_loescht_keine_anmeldung() {
    let server = MockServer::start().await;
    let store = Arc::new(MemoryStore::default());
    session(&store, 5);
    let p = provider_without_client_id(store.clone(), &server).await;
    let e = p.search(&Query::parse("tw ", 1)).await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some("missing"));
    assert!(
        e.message.contains("apps/windows/scry/oauth/CLIENT_ID")
            && e.message.contains("apps/windows/scry/oauth#CLIENT_ID"),
        "{}",
        e.message
    );
    assert_eq!(requests(&server).await, 0);
    assert!(store.read("scry/twitch/me").unwrap().is_some());

    // Anmelden ohne Client-ID: keine Anfrage an Twitch.
    let ctx = Ctx {
        secrets: Secrets::new(store.clone(), None),
        german: false,
    };
    let e = start_sign_in(&cfg(""), &ctx, &endpoints(&server))
        .await
        .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("missing"));
    // Abmelden ohne Client-ID: kein Widerruf, der Eintrag geht trotzdem.
    assert!(sign_out(&cfg(""), &ctx, &endpoints(&server)).await.is_ok());
    assert!(store.read("scry/twitch/me").unwrap().is_none());
    assert_eq!(requests(&server).await, 0);
}

/// Der Standardeintrag wird bei jeder Abfrage gelesen: Ein neuer Wert gilt ohne Neustart, und
/// genau er steht im Header `Client-Id`.
#[tokio::test]
async fn ein_neuer_wert_im_standardeintrag_gilt_sofort() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/oauth2/validate"))
        .respond_with(json(r#"{"user_id":"42","login":"viewer"}"#))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .and(header("Client-Id", "cidA"))
        .respond_with(json(LIVE))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .and(header("Client-Id", "cidB"))
        .respond_with(json(LIVE_TOO))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/helix/users"))
        .respond_with(json(r#"{"data":[]}"#))
        .mount(&server)
        .await;
    let store = Arc::new(MemoryStore::default());
    session(&store, 3600);
    standard_client_id(&store, "cidA");
    let ctx = Ctx {
        secrets: Secrets::new(store.clone(), None),
        german: false,
    };
    let t = Twitch::with_players(cfg(""), ctx, &endpoints(&server), Programs::default()).unwrap();
    let detail = |c: &[scry_status::Check]| c[1].detail.clone();
    assert_eq!(detail(&t.check().await.unwrap()).as_deref(), Some("1 live"));
    standard_client_id(&store, "cidB");
    assert_eq!(detail(&t.check().await.unwrap()).as_deref(), Some("2 live"));
}

/// Die App-Liste für Castellan nennt den Standardeintrag, solange `client_id` leer ist, und nur
/// dann.
#[test]
fn die_app_liste_nennt_den_eintrag_der_client_id() {
    let targets = |toml: &str| -> Vec<String> {
        let l = scry_config::load_str(toml);
        scry_config::standard::needed(&l.config, false)
            .into_iter()
            .map(|n| n.target)
            .collect()
    };
    let empty = targets("[[integrations.twitch]]\nname = \"me\"\n");
    assert!(
        empty.contains(&"apps/windows/scry/oauth/CLIENT_ID".to_owned()),
        "{empty:?}"
    );
    let own = targets("[[integrations.twitch]]\nname = \"me\"\nclient_id = \"abc123\"\n");
    assert!(!own.iter().any(|t| t.contains("oauth")), "{own:?}");
    let off = targets("[[integrations.twitch]]\nname = \"me\"\nenabled = false\n");
    assert!(!off.iter().any(|t| t.contains("oauth")), "{off:?}");
}

/// P5v10-N2 (behoben): `client_id = ""` von Hand gilt wie „nicht gesetzt“ und liest den
/// Standardeintrag; der Eintrag bleibt ohne Meldung.
#[test]
fn ein_leerer_text_bei_client_id_liest_den_standardeintrag() {
    let l = scry_config::load_str("[[integrations.twitch]]\nname = \"me\"\nclient_id = \"\"\n");
    assert_eq!(l.config.integrations.twitch.len(), 1);
    assert!(l.diagnostics.is_empty(), "{:?}", l.diagnostics);
    let targets: Vec<String> = scry_config::standard::needed(&l.config, false)
        .into_iter()
        .map(|n| n.target)
        .collect();
    assert!(
        targets.contains(&"apps/windows/scry/oauth/CLIENT_ID".to_owned()),
        "{targets:?}"
    );
}

/// Hilfe für `Query::parse` (nicht öffentlich in jeder Fassung): eine Anfrage mit Stichwort `tw`.
trait ParseQuery {
    fn parse(raw: &str, generation: u64) -> Query;
}

impl ParseQuery for Query {
    fn parse(raw: &str, generation: u64) -> Query {
        let text = raw.strip_prefix("tw ").unwrap_or(raw).to_owned();
        Query {
            raw: raw.to_owned(),
            text,
            keyword: Some("tw".into()),
            generation,
        }
    }
}
