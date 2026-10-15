// Reviewer-Tests Phase 4 (Infrastructure), Versuch 1.
//
// Übernommen aus `review-tests/phase-4-attempt-1.rs` (Bericht: docs/reviews/phase-4-attempt-1.md).
// Die früheren `befund_`-Tests zu P4-M2, P4-N3 und P4-N5 bestehen seit der Nacharbeit und tragen
// das Präfix nicht mehr. Die Tests zum Status-Hub (P4-H1, P4-M1, P4-N1, P4-N2, P4-N4) stehen am Ende
// der Datei, ebenfalls ohne das Präfix.
//
// Kein Test spricht mit einem echten System: alle Server sind wiremock-Instanzen auf 127.0.0.1.
// Die Konfigurationen setzen ein großzügiges Zeitlimit (P4v2-N4).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use scry_config::AccessMode;
use scry_core::{
    ActionKind, Engine, EngineConfig, ExecError, History, Provider, ProviderError, Query,
    RecordingPlatform, SearchUpdate, async_trait,
};
use scry_integrations::Ctx;
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use scry_status::{Check, Health, Hub, StatusProvider, StatusSource};
use tokio::runtime::Handle;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

// --- Hilfen -------------------------------------------------------------------------------------

/// Spielt eine Folge von Abfrageergebnissen ab und wiederholt danach das letzte.
struct Script {
    id: &'static str,
    interval: Duration,
    results: Mutex<VecDeque<Result<Vec<Check>, ProviderError>>>,
    last: Mutex<Option<Result<Vec<Check>, ProviderError>>>,
    polls: AtomicU32,
}

impl Script {
    fn new(id: &'static str, results: Vec<Result<Vec<Check>, ProviderError>>) -> Arc<Self> {
        Arc::new(Self {
            id,
            interval: Duration::from_secs(10),
            results: Mutex::new(results.into()),
            last: Mutex::new(None),
            polls: AtomicU32::new(0),
        })
    }

    fn slow(id: &'static str) -> Arc<Self> {
        Arc::new(Self {
            id,
            interval: Duration::from_secs(3600),
            results: Mutex::new(VecDeque::new()),
            last: Mutex::new(None),
            polls: AtomicU32::new(0),
        })
    }

    fn polls(&self) -> u32 {
        self.polls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl StatusSource for Script {
    fn id(&self) -> String {
        self.id.to_owned()
    }
    fn name(&self) -> String {
        self.id.to_uppercase()
    }
    fn interval(&self) -> Duration {
        self.interval
    }
    async fn poll(&self) -> Result<Vec<Check>, ProviderError> {
        self.polls.fetch_add(1, Ordering::SeqCst);
        let next = self.results.lock().pop_front();
        match next {
            Some(r) => {
                *self.last.lock() = Some(r.clone());
                r
            }
            None => self.last.lock().clone().unwrap_or(Ok(Vec::new())),
        }
    }
}

/// Lässt die angehaltene Uhr laufen, bis `source` mindestens `polls` Abfragen hinter sich hat.
async fn settle(hub: &Hub, source: &Script, polls: u32) -> Arc<scry_status::StatusSnapshot> {
    for _ in 0..400 {
        if source.polls() >= polls {
            break;
        }
        tokio::time::advance(Duration::from_secs(2)).await;
        tokio::task::yield_now().await;
    }
    assert!(source.polls() >= polls, "nur {} Abfragen", source.polls());
    for _ in 0..5 {
        tokio::task::yield_now().await;
    }
    hub.snapshot()
}

fn ctx_with(secrets: &[(&str, &str)], german: bool) -> Ctx {
    let store = Arc::new(MemoryStore::default());
    for (name, value) in secrets {
        store.write(name, &SecretString::new(*value), None).unwrap();
    }
    Ctx {
        secrets: Secrets::new(store, None),
        german,
    }
}

fn q(keyword: &str, text: &str) -> Query {
    Query {
        raw: format!("{keyword} {text}"),
        text: text.into(),
        keyword: Some(keyword.into()),
        generation: 1,
    }
}

/// Die Engine mit großzügigem Zeitlimit: Ein ausgelasteter Rechner soll aus einer lokalen
/// Antwort keinen ausgefallenen Provider machen (P4v2-N4).
fn patient() -> EngineConfig {
    EngineConfig {
        timeout: Duration::from_secs(30),
        ..EngineConfig::default()
    }
}

async fn last(mut rx: tokio::sync::mpsc::UnboundedReceiver<SearchUpdate>) -> SearchUpdate {
    let mut last = None;
    while let Some(u) = rx.recv().await {
        let done = u.done;
        last = Some(u);
        if done {
            break;
        }
    }
    last.expect("kein Update")
}

// --- Status-Hub -----------------------------------------------------------------------------

/// Die Bestätigung über zwei Abfragen, die sofortige Erholung und das Behalten des Zustands
/// beim Neuladen arbeiten wie beschrieben (bestanden).
#[tokio::test(start_paused = true)]
async fn confirmation_recovery_and_history_work() {
    let node = |h| Ok(vec![Check::new("node/pve1", "pve1", h)]);
    let s = Script::new(
        "proxmox.lab",
        vec![
            node(Health::Ok),
            node(Health::Down),
            node(Health::Down),
            node(Health::Ok),
        ],
    );
    let hub = Hub::new(Handle::current());
    hub.set_sources(vec![s.clone()]);
    assert_eq!(settle(&hub, &s, 2).await.summary.down, 0);
    assert_eq!(settle(&hub, &s, 3).await.summary.down, 1);
    let snap = settle(&hub, &s, 4).await;
    assert_eq!(snap.summary.down, 0, "Erholung sofort");
    let history = &snap.sources[0].checks[0].history;
    assert_eq!(history.len(), 2);
    assert_eq!((history[0].from, history[0].to), (Health::Down, Health::Ok));
    // Neuladen mit derselben Quelle: der Zustand bleibt.
    hub.set_sources(vec![s.clone()]);
    assert_eq!(hub.snapshot().sources[0].checks[0].history.len(), 2);
    hub.stop();
}

// --- Proxmox VE -----------------------------------------------------------------------------

const PX_RESOURCES: &str = r#"{"data":[
    {"id":"node/pve1","type":"node","node":"pve1","status":"online"},
    {"id":"qemu/100","type":"qemu","node":"pve1","vmid":100,"name":"web","status":"running"}
]}"#;

async fn proxmox(extra: &str) -> (MockServer, scry_integrations::proxmox::ProxmoxProvider) {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.proxmox]]\nname = \"lab\"\nurl = \"{}\"\ntimeout = \"60s\"\ntoken_id = \"scry@pve!launcher\"\ntoken_secret = \"credman:scry/px\"\n{extra}",
        server.uri()
    );
    let l = scry_config::load_str(&toml);
    let cfg = l.config.integrations.proxmox.clone();
    assert_eq!(cfg.len(), 1, "{:#?}", l.diagnostics);
    let ctx = ctx_with(&[("scry/px", "px-secret-0815")], false);
    let p = scry_integrations::proxmox::Proxmox::new(cfg.into_iter().next().unwrap(), ctx).unwrap();
    (server, scry_integrations::proxmox::ProxmoxProvider(p))
}

async fn mount_resources(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/api2/json/cluster/resources"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(PX_RESOURCES, "application/json"))
        .mount(server)
        .await;
}

/// `mode = "read-only"`: die Engine zeigt nur sichere Aktionen und verweigert ändernde, ohne den
/// Server zu fragen (bestanden).
#[tokio::test]
async fn read_only_proxmox_offers_and_runs_no_changes() {
    let (server, p) = proxmox("mode = \"read-only\"\n").await;
    mount_resources(&server).await;
    assert_eq!(p.info().mode, AccessMode::ReadOnly);
    let platform = Arc::new(RecordingPlatform::default());
    let history = Arc::new(History::in_memory(Duration::from_secs(86_400)).unwrap());
    let engine = Engine::new(platform, Some(history), patient());
    engine.set_providers(
        vec![Arc::new(p.clone())],
        &scry_config::Config::default().providers,
    );
    let update = last(engine.search("px web")).await;
    let vm = update
        .items
        .iter()
        .find(|r| r.item.id == "proxmox.lab:qemu/100")
        .expect("VM in den Ergebnissen");
    assert!(
        vm.item
            .actions
            .iter()
            .all(|a| a.risk == scry_core::Risk::Safe),
        "{:?}",
        vm.item.actions
    );
    let e = engine
        .execute("proxmox.lab:qemu/100", "vm.shutdown", None, "px web")
        .await
        .unwrap_err();
    assert!(
        matches!(e, ExecError::UnknownAction(_) | ExecError::ReadOnly { .. }),
        "{e:?}"
    );
    let posts = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.method.as_str() == "POST")
        .count();
    assert_eq!(posts, 0);
}

/// Gefährliche Aktionen brauchen eine Bestätigung, auch unter `confirm = "dangerous"`; erst mit
/// dem Token geht der POST hinaus (bestanden).
#[tokio::test]
async fn dangerous_proxmox_actions_ask_first() {
    let (server, p) = proxmox("").await;
    mount_resources(&server).await;
    Mock::given(method("POST"))
        .and(path("/api2/json/nodes/pve1/qemu/100/status/shutdown"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(r#"{"data":"UPID:x"}"#, "application/json"),
        )
        .expect(1)
        .mount(&server)
        .await;
    let platform = Arc::new(RecordingPlatform::default());
    let history = Arc::new(History::in_memory(Duration::from_secs(86_400)).unwrap());
    let engine = Engine::new(platform, Some(history.clone()), patient());
    engine.set_providers(vec![Arc::new(p)], &scry_config::Config::default().providers);
    let _ = last(engine.search("px web")).await;
    let token = match engine
        .execute("proxmox.lab:qemu/100", "vm.shutdown", None, "px web")
        .await
    {
        Err(ExecError::ConfirmationRequired { token, .. }) => token,
        other => panic!("ohne Rückfrage: {other:?}"),
    };
    engine
        .execute(
            "proxmox.lab:qemu/100",
            "vm.shutdown",
            Some(&token),
            "px web",
        )
        .await
        .unwrap();
    assert_eq!(history.audit_entries(10).unwrap().len(), 1, "im Audit-Log");
}

/// P4-N6: Proxmox meldet nur den ganzen Header-Wert als Secret an; ein Fehlertext, der nur das
/// Token-Secret wiederholt, erreicht Meldungen (PBS, Kubernetes, Argo CD und Glances melden den
/// nackten Wert zusätzlich an).
#[tokio::test]
async fn proxmox_removes_an_echoed_bare_token_secret() {
    let (server, p) = proxmox("").await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"data":null,"message":"token px-secret-0815 lacks Sys.Audit"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let e = p.search(&q("px", "")).await.unwrap_err();
    assert!(!e.message.contains("px-secret-0815"), "{}", e.message);
}

/// P4-N3: Die Statusabfrage verwirft den Such-Cache vor jedem Abruf. Fällt der Cluster aus,
/// ist damit auch die zuletzt bekannte Liste weg, die die Suche laut Changelog „behält, solange
/// ein System weg ist“.
#[tokio::test]
async fn search_keeps_the_last_inventory_after_a_failed_status_poll() {
    let (server, p) = proxmox("").await;
    mount_resources(&server).await;
    let before = p.search(&q("px", "")).await.unwrap().len();
    assert!(before > 0);
    server.reset().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    assert!(p.0.poll().await.is_err(), "der Status merkt den Ausfall");
    let after = p.search(&q("px", "")).await;
    assert_eq!(
        after.map(|i| i.len()).map_err(|e| e.message),
        Ok(before),
        "die letzte Liste"
    );
}

// --- Proxmox Backup Server ------------------------------------------------------------------

fn pbs_now() -> i64 {
    1_760_000_000
}

/// P4-M2: Ein einziger nicht lesbarer Datastore (Wechseldatenträger nicht eingehängt,
/// Wartungsmodus, fehlende Rechte) lässt die ganze Inventur scheitern: keine Suche, und der
/// Status meldet den ganzen Server als nicht erreichbar statt dieses einen Datastores.
#[tokio::test]
async fn pbs_one_unreadable_datastore_keeps_the_others() {
    let server = MockServer::start().await;
    let json = |body: String| ResponseTemplate::new(200).set_body_raw(body, "application/json");
    Mock::given(method("GET"))
        .and(path("/api2/json/admin/datastore"))
        .respond_with(json(
            r#"{"data":[{"store":"main"},{"store":"usb"}]}"#.into(),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api2/json/status/datastore-usage"))
        .respond_with(json(
            r#"{"data":[{"store":"main","total":1000,"used":100,"avail":900},{"store":"usb","error":"datastore 'usb' is not mounted"}]}"#.into(),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api2/json/admin/datastore/main/groups"))
        .respond_with(json(format!(
            r#"{{"data":[{{"backup-type":"vm","backup-id":"100","last-backup":{},"backup-count":3}}]}}"#,
            pbs_now() - 3600
        )))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api2/json/admin/datastore/usb/groups"))
        .respond_with(ResponseTemplate::new(400).set_body_raw(
            r#"{"data":null,"message":"datastore 'usb' is not mounted"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api2/json/nodes/localhost/tasks"))
        .respond_with(json(r#"{"data":[]}"#.into()))
        .mount(&server)
        .await;
    let toml = format!(
        "[[integrations.pbs]]\nname = \"backup\"\nurl = \"{}\"\ntimeout = \"60s\"\ntoken_id = \"scry@pbs!launcher\"\ntoken_secret = \"credman:scry/pbs\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .pbs
        .remove(0);
    let ctx = ctx_with(&[("scry/pbs", "pbs-secret-4711")], false);
    let pbs = scry_integrations::pbs::Pbs::with_clock(cfg, ctx, pbs_now).unwrap();
    let checks = pbs
        .poll()
        .await
        .map_err(|e| e.message)
        .expect("Status trotz usb");
    let health = |id: &str| checks.iter().find(|c| c.id == id).map(|c| c.health);
    assert_eq!(health("datastore/main"), Some(Health::Ok), "{checks:#?}");
    // Angepasst nach P4v2-N3: Ein ausgehängter Wechseldatenträger ist ein gewählter Zustand,
    // keine Störung (vorher `Down`).
    assert_eq!(
        health("datastore/usb"),
        Some(Health::Unknown),
        "{checks:#?}"
    );
    let items = scry_integrations::pbs::PbsProvider(pbs)
        .search(&q("pbs", ""))
        .await
        .map_err(|e| e.message)
        .expect("Suche trotz usb");
    assert!(items.iter().any(|i| i.id == "group/main/vm/100"));
}

// --- Entfernte Daten dürfen nichts Lokales öffnen --------------------------------------------

/// Komodo und Argo CD bieten Repository-Links nur für http(s) an; lokale Pfade, `file:` und
/// andere Schemata aus den Antworten werden verworfen (bestanden).
#[tokio::test]
async fn repository_links_of_remote_systems_are_web_addresses_only() {
    // Argo CD
    let server = MockServer::start().await;
    let apps = r#"{"items":[
        {"metadata":{"name":"a","namespace":"argocd"},"spec":{"source":{"repoURL":"file:///C:/Windows/System32/calc.exe"}}},
        {"metadata":{"name":"b","namespace":"argocd"},"spec":{"source":{"repoURL":"C:\\Windows\\System32\\calc.exe"}}},
        {"metadata":{"name":"c","namespace":"argocd"},"spec":{"source":{"repoURL":"\\\\host.example.internal\\share\\x"}}},
        {"metadata":{"name":"d","namespace":"argocd"},"spec":{"source":{"repoURL":"https://user:pw@git.example.internal/x.git"}}}
    ]}"#;
    Mock::given(method("GET"))
        .and(path("/api/v1/applications"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(apps, "application/json"))
        .mount(&server)
        .await;
    let toml = format!(
        "[[integrations.argocd]]\nname = \"gitops\"\nurl = \"{}\"\ntimeout = \"60s\"\ntoken = \"credman:scry/argo\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .argocd
        .remove(0);
    let argo = scry_integrations::argocd::ArgoCdProvider(
        scry_integrations::argocd::ArgoCd::new(
            cfg,
            ctx_with(&[("scry/argo", "argo-token-1")], false),
        )
        .unwrap(),
    );
    let items = argo.search(&q("argo", "")).await.unwrap();
    for item in &items {
        for a in &item.actions {
            if let ActionKind::Open { target } = &a.kind {
                let u = url::Url::parse(target).unwrap();
                assert!(matches!(u.scheme(), "http" | "https"), "{target}");
                assert!(
                    u.password().is_none() && u.username().is_empty(),
                    "{target}"
                );
            }
        }
    }
    let repo_links = items
        .iter()
        .filter(|i| i.actions.iter().any(|a| a.id == "open-repo"))
        .count();
    assert_eq!(repo_links, 1, "nur d");
}

/// Ein Fehlertext von Komodo, der Schlüssel und Secret wiederholt, enthält beide nicht mehr
/// (bestanden).
#[tokio::test]
async fn komodo_errors_never_echo_key_or_secret() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"error":"key K-review-0001 with secret S-review-0002 may not read"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let toml = format!(
        "[[integrations.komodo]]\nname = \"home\"\nurl = \"{}\"\ntimeout = \"60s\"\napi_key = \"credman:scry/ko-key\"\napi_secret = \"credman:scry/ko-secret\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .komodo
        .remove(0);
    let ctx = ctx_with(
        &[
            ("scry/ko-key", "K-review-0001"),
            ("scry/ko-secret", "S-review-0002"),
        ],
        false,
    );
    let ko = scry_integrations::komodo::Komodo::new(cfg, ctx).unwrap();
    let e = ko.poll().await.unwrap_err();
    assert!(!e.message.contains("K-review-0001"), "{}", e.message);
    assert!(!e.message.contains("S-review-0002"), "{}", e.message);
}

// ---------------------------------------------------------------------------------------------
// Status-Hub (P4-H1, M1, N1, N2, N4), nach der Behebung im Hub übernommen
// ---------------------------------------------------------------------------------------------

/// P4-H1: `Hub::refresh` (Launcher öffnet) nimmt erst `states` (lesen), dann `running`;
/// `Hub::set_sources` (Neuladen der Konfiguration) erst `running`, dann `states` (schreiben).
/// Laufen beide gleichzeitig, warten sie für immer aufeinander.
#[test]
fn refresh_and_reload_at_the_same_time_do_not_deadlock() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let hub = Hub::new(rt.handle().clone());
    let source = Script::slow("px");
    hub.set_sources(vec![source.clone()]);
    let (tx, rx) = std::sync::mpsc::channel();
    let opener = {
        let hub = hub.clone();
        let tx = tx.clone();
        std::thread::spawn(move || {
            for _ in 0..200_000 {
                hub.refresh();
            }
            let _ = tx.send("refresh");
        })
    };
    let reloader = {
        let hub = hub.clone();
        let source = source.clone();
        std::thread::spawn(move || {
            for _ in 0..20_000 {
                hub.set_sources(vec![source.clone()]);
            }
            let _ = tx.send("reload");
        })
    };
    let mut done = Vec::new();
    for _ in 0..2 {
        match rx.recv_timeout(Duration::from_secs(60)) {
            Ok(who) => done.push(who),
            Err(_) => {
                // Die hängenden Threads blockieren auch die Laufzeit; nicht aufräumen.
                std::mem::forget(rt);
                std::mem::forget(opener);
                std::mem::forget(reloader);
                panic!("Verklemmung: nach 60 s fertig nur {done:?}");
            }
        }
    }
    opener.join().unwrap();
    reloader.join().unwrap();
    hub.stop();
}

/// P4-M1: Eine Prüfung, die erst erscheint, wenn etwas schiefgeht (Container „restarting“,
/// Pod mit Problem, HA-Fehler, überfällige Backup-Gruppe), wird ohne Bestätigung gemeldet.
/// Laut `docs/integrations.md` zählt eine Verschlechterung erst nach zwei Abfragen.
#[tokio::test(start_paused = true)]
async fn a_check_that_appears_bad_is_confirmed_like_any_other() {
    let ok = || Check::new("containers", "Container", Health::Ok);
    let s = Script::new(
        "docker.d1",
        vec![
            Ok(vec![ok()]),
            Ok(vec![
                ok(),
                Check::new("container/web", "web", Health::Down).detail("Restarting (1)"),
            ]),
            Ok(vec![ok()]),
        ],
    );
    let hub = Hub::new(Handle::current());
    hub.set_sources(vec![s.clone()]);
    assert_eq!(settle(&hub, &s, 1).await.summary.problems(), 0);
    let snap = settle(&hub, &s, 2).await;
    assert_eq!(
        snap.summary.problems(),
        0,
        "ein einzelner Neustart ist noch keine Störung: {:?}",
        snap.sources[0].checks
    );
}

/// P4-N1: Wechselt eine Prüfung zwischen „beeinträchtigt“ und „gestört“, wird nie etwas
/// bestätigt, obwohl sie seit vier Abfragen schlecht ist.
#[tokio::test(start_paused = true)]
async fn alternating_bad_states_are_reported() {
    let node = |h| Ok(vec![Check::new("deploy/apps/web", "apps/web", h)]);
    let s = Script::new(
        "kubernetes.k3s",
        vec![
            node(Health::Ok),
            node(Health::Degraded),
            node(Health::Down),
            node(Health::Degraded),
            node(Health::Down),
        ],
    );
    let hub = Hub::new(Handle::current());
    hub.set_sources(vec![s.clone()]);
    let snap = settle(&hub, &s, 5).await;
    assert_ne!(
        snap.sources[0].checks[0].health,
        Health::Ok,
        "vier schlechte Abfragen in Folge"
    );
}

/// P4-N2: Vor der ersten Antwort (und nach einer einzelnen, noch nicht bestätigten
/// Zeitüberschreitung) gilt eine Quelle als „ok“; der Status meldet „Alles in Ordnung“.
#[tokio::test(start_paused = true)]
async fn a_source_without_any_answer_is_not_ok() {
    let s = Script::new(
        "proxmox.lab",
        vec![Err(ProviderError::failed("no answer within 10s"))],
    );
    let hub = Hub::new(Handle::current());
    hub.set_sources(vec![s.clone()]);
    let snap = settle(&hub, &s, 1).await;
    let items = StatusProvider::new(hub.clone(), true)
        .search(&q("!", ""))
        .await
        .unwrap();
    assert_ne!(
        items[0].title, "Alles in Ordnung",
        "über das System ist nichts bekannt"
    );
    assert_ne!(snap.sources[0].health, Health::Ok);
}

/// P4-M4: „Alle zeigen“ im Ergebnis „Alles in Ordnung“ setzt die Eingabe auf „! “. Die Engine
/// schneidet den Text ab, die Anfrage ist wieder leer, und es erscheint dasselbe Ergebnis.
#[tokio::test(start_paused = true)]
async fn show_all_lists_every_check() {
    let s = Script::new(
        "proxmox.lab",
        vec![Ok(vec![Check::new("node/pve1", "pve1", Health::Ok)])],
    );
    let hub = Hub::new(Handle::current());
    hub.set_sources(vec![s.clone()]);
    settle(&hub, &s, 1).await;
    let provider = StatusProvider::new(hub.clone(), false);
    let first = provider.search(&q("!", "")).await.unwrap();
    let ActionKind::SetQuery { text } = &first[0].actions[0].kind else {
        panic!("keine SetQuery-Aktion: {:?}", first[0].actions);
    };
    // Die Anfrage so, wie die Engine sie aus der neuen Eingabe bildet.
    let (keyword, rest) = scry_core::query::split_keyword(text, ["!"]).unwrap();
    let mut query = Query::new(rest, 2);
    query.raw = text.clone();
    query.keyword = Some(keyword);
    let all = provider.search(&query).await.unwrap();
    let titles: Vec<&str> = all.iter().map(|i| i.title.as_str()).collect();
    assert!(titles.contains(&"pve1"), "{titles:?}");
}
