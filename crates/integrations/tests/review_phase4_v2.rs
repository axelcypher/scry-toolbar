// Reviewer-Tests Phase 4 (Infrastructure), Versuch 2.
//
// Übernommen aus `review-tests/phase-4-attempt-2.rs` (Bericht: docs/reviews/phase-4-attempt-2.md).
//
// Geprüfter Stand: `601bb35`. Die Tests, die P4v2-M1 und N1 belegten (vorher mit dem Präfix
// `befund_`), bestehen nach der Behebung und tragen das Präfix nicht mehr. Angepasst: Die
// Konfigurationen setzen ein großzügiges Zeitlimit (P4v2-N4), damit ein ausgelasteter Rechner aus
// einer lokalen Antwort keine Zeitüberschreitung macht.
//
// Kein Test spricht mit einem echten System: alle Server sind wiremock-Instanzen auf 127.0.0.1.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use scry_core::{Provider, ProviderError, Query, async_trait};
use scry_integrations::{ConnectionError, Ctx, check_connection};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use scry_status::{Check, Health, Hub, StatusProvider, StatusSource};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

// --- Hilfen -------------------------------------------------------------------------------------

/// Spielt eine Folge von Abfrageergebnissen ab und wiederholt danach das letzte.
struct Script {
    id: &'static str,
    results: Mutex<VecDeque<Result<Vec<Check>, ProviderError>>>,
    last: Mutex<Option<Result<Vec<Check>, ProviderError>>>,
    polls: AtomicU32,
}

impl Script {
    fn new(id: &'static str, results: Vec<Result<Vec<Check>, ProviderError>>) -> Arc<Self> {
        Arc::new(Self {
            id,
            results: Mutex::new(results.into()),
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
        Duration::from_secs(10)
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

fn ctx_with(secrets: &[(&str, &str)]) -> Ctx {
    let store = Arc::new(MemoryStore::default());
    for (name, value) in secrets {
        store.write(name, &SecretString::new(*value), None).unwrap();
    }
    Ctx {
        secrets: Secrets::new(store, None),
        german: false,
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

const EMPTY: &str = r#"{"items":[]}"#;

const CRASHING_POD: &str = r#"{"items":[
    {"metadata":{"name":"web-5d4f8c7b9-abcde","namespace":"apps","creationTimestamp":"2026-10-15T08:00:00Z",
                 "ownerReferences":[{"kind":"ReplicaSet","name":"web-5d4f8c7b9","controller":true}]},
     "status":{"phase":"Running","containerStatuses":[{"name":"web","restartCount":12,"ready":false,
               "state":{"waiting":{"reason":"CrashLoopBackOff","message":"back-off 5m0s"}}}]}}
]}"#;

async fn mock_get(server: &MockServer, p: &str, status: u16, body: &str) {
    Mock::given(method("GET"))
        .and(path(p))
        .respond_with(
            ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json"),
        )
        .mount(server)
        .await;
}

// --- Teilausfälle und die Bestätigung im Hub ----------------------------------------------------

/// P4v2-M1: Ein einziger fehlgeschlagener Listenabruf (hier: `pods`, einmal HTTP 500) lässt eine
/// bestätigte Störung sofort verschwinden. Die Quelle meldet die Prüfung nicht mehr, der Hub
/// behandelt das wie eine Erholung und verwirft auch die Historie. Bei der nächsten Abfrage
/// erscheint die Prüfung als „neu“ und braucht wieder zwei Abfragen. Vor der Nacharbeit
/// scheiterte die ganze Abfrage; ein einzelner Fehlschlag war unbestätigt, der Zustand blieb.
#[test]
fn a_list_that_fails_once_keeps_its_confirmed_problems() {
    // Teil 1: echte Kubernetes-Abfragen gegen wiremock, erst mit dem Pod, dann mit Fehler.
    let net = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let (with_pod, pods_failed) = net.block_on(kubernetes_polls());

    // Teil 2: dieselben Antworten im Hub, mit angehaltener Uhr.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .unwrap();
    let pod_still_known = rt.block_on(async {
        let s = Script::new(
            "kubernetes.k3s",
            vec![
                Ok(with_pod.clone()),
                Ok(with_pod.clone()),
                Ok(pods_failed.clone()),
            ],
        );
        let hub = Hub::new(tokio::runtime::Handle::current());
        hub.set_sources(vec![s.clone()]);
        let snap = settle(&hub, &s, 2).await;
        assert_eq!(snap.summary.degraded, 1, "bestätigt: {snap:#?}");
        let snap = settle(&hub, &s, 3).await;
        hub.stop();
        snap.sources[0]
            .checks
            .iter()
            .find(|c| c.id.contains("web-5d4f8c7b9-abcde"))
            .map(|c| c.health)
    });
    assert_eq!(
        pod_still_known,
        Some(Health::Degraded),
        "ein einmal nicht lesbarer Pod-Abruf ist keine Erholung der Pods"
    );
}

/// Zwei Abfragen eines Clusters: erst mit einem Pod in `CrashLoopBackOff`, dann scheitert nur
/// die Pod-Liste (HTTP 500), alle anderen Listen antworten.
async fn kubernetes_polls() -> (Vec<Check>, Vec<Check>) {
    let server = MockServer::start().await;
    for p in [
        "/api/v1/nodes",
        "/apis/apps/v1/deployments",
        "/apis/apps/v1/statefulsets",
        "/apis/apps/v1/daemonsets",
        "/apis/networking.k8s.io/v1/ingresses",
    ] {
        mock_get(&server, p, 200, EMPTY).await;
    }
    Mock::given(method("GET"))
        .and(path("/api/v1/pods"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(CRASHING_POD, "application/json"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mock_get(
        &server,
        "/api/v1/pods",
        500,
        r#"{"message":"etcd leader changed"}"#,
    )
    .await;
    let toml = format!(
        "[[integrations.kubernetes]]\nname = \"k3s\"\nurl = \"{}\"\ntimeout = \"60s\"\ntoken = \"credman:scry/k8s\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .kubernetes
        .into_iter()
        .next()
        .unwrap();
    let k =
        scry_integrations::kubernetes::Kubernetes::new(cfg, ctx_with(&[("scry/k8s", "abc-123")]))
            .unwrap();
    let with_pod = k.poll().await.unwrap();
    assert!(
        with_pod
            .iter()
            .any(|c| c.health == Health::Degraded && c.id.contains("web-5d4f8c7b9-abcde")),
        "{with_pod:#?}"
    );
    let pods_failed = k.poll().await.unwrap();
    assert!(
        pods_failed
            .iter()
            .any(|c| c.id == "cluster" && c.health == Health::Unknown),
        "die Lücke wird gemeldet: {pods_failed:#?}"
    );
    (with_pod, pods_failed)
}

/// P4v2-N1: Eine Prüfung „unbekannt“ (nicht lesbarer Namespace, fehlender Datastore, unbekannter
/// Argo-CD-Zustand) zählt in der Zusammenfassung als `unknown`. Statuszeile und Tray nennen sie
/// („Homelab: 1 noch ohne Antwort“, „Scry – 1 unbekannt“), ein Klick führt zu `!`, und dort steht
/// „Alles in Ordnung“: `!` zeigt nur beeinträchtigte und gestörte Prüfungen.
#[tokio::test(start_paused = true)]
async fn an_unknown_check_counted_by_the_status_line_is_listed_by_bang() {
    let s = Script::new(
        "kubernetes.k3s",
        vec![Ok(vec![
            Check::new("node/k3s-1", "k3s-1", Health::Ok),
            Check::new("namespace/secret", "secret", Health::Unknown)
                .detail("not readable: pods (HTTP 403)"),
        ])],
    );
    let hub = Hub::new(tokio::runtime::Handle::current());
    hub.set_sources(vec![s.clone()]);
    let snap = settle(&hub, &s, 1).await;
    assert_eq!(snap.summary.unknown, 1, "die Statuszeile zählt sie");
    let items = StatusProvider::new(hub.clone(), false)
        .search(&q("!", ""))
        .await
        .unwrap();
    let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
    hub.stop();
    assert!(
        titles.contains(&"secret"),
        "`!` sollte zeigen, was die Statuszeile zählt: {titles:?}"
    );
}

/// Bestanden: Eine neu erscheinende schlechte Prüfung ist bis zur Bestätigung weder in der
/// Zusammenfassung (Statuszeile, Tray) noch in `!` noch in `! *` zu sehen; nach der zweiten
/// Abfrage überall. Eine neue Prüfung, die gut ist, erscheint sofort.
#[tokio::test(start_paused = true)]
async fn a_hidden_new_problem_is_nowhere_until_confirmed() {
    let base = Check::new("containers", "Containers", Health::Ok).detail("3/3 running");
    let restarting = Check::new("container/web", "web", Health::Down).detail("Restarting (1)");
    let fresh = Check::new("container/new", "new", Health::Ok);
    let s = Script::new(
        "docker.d1",
        vec![
            Ok(vec![base.clone()]),
            Ok(vec![base.clone(), restarting.clone(), fresh.clone()]),
            Ok(vec![base.clone(), restarting.clone(), fresh.clone()]),
        ],
    );
    let hub = Hub::new(tokio::runtime::Handle::current());
    hub.set_sources(vec![s.clone()]);
    settle(&hub, &s, 1).await;
    let snap = settle(&hub, &s, 2).await;
    assert_eq!(snap.summary.problems(), 0, "{snap:#?}");
    assert_eq!(snap.summary.ok, 2, "die gute neue Prüfung zählt sofort");
    let p = StatusProvider::new(hub.clone(), false);
    let all = p.search(&q("!", "*")).await.unwrap();
    assert!(all.iter().all(|i| i.title != "web"), "nicht in `! *`");
    assert!(all.iter().any(|i| i.title == "new"));
    let bang = p.search(&q("!", "")).await.unwrap();
    assert_eq!(bang[0].title, "Everything is fine");
    let snap = settle(&hub, &s, 3).await;
    assert_eq!(snap.summary.down, 1);
    let bang = p.search(&q("!", "")).await.unwrap();
    assert_eq!(bang[0].title, "web");
    assert_eq!(
        bang[0].subtitle.as_deref(),
        Some("DOCKER.D1 · Restarting (1)")
    );
    hub.stop();
}

// --- Abfragen ohne Wiederholung, Cache und „veraltet“ -------------------------------------------

const PX_RESOURCES: &str = r#"{"data":[
    {"id":"node/pve1","type":"node","node":"pve1","status":"online","cpu":0.1,"mem":1,"maxmem":4},
    {"id":"qemu/100","type":"qemu","node":"pve1","vmid":100,"name":"web","status":"running"}
]}"#;

fn px_toml(url: &str, extra: &str) -> String {
    format!(
        "[[integrations.proxmox]]\nname = \"lab\"\nurl = \"{url}\"\ntimeout = \"60s\"\ntoken_id = \"scry@pve!launcher\"\ntoken_secret = \"credman:scry/px\"\n{extra}"
    )
}

async fn proxmox(server: &MockServer) -> scry_integrations::proxmox::ProxmoxProvider {
    let cfg = scry_config::load_str(&px_toml(&server.uri(), ""))
        .config
        .integrations
        .proxmox
        .into_iter()
        .next()
        .unwrap();
    let p =
        scry_integrations::proxmox::Proxmox::new(cfg, ctx_with(&[("scry/px", "px-secret-0815")]))
            .unwrap();
    scry_integrations::proxmox::ProxmoxProvider(p)
}

/// Bestanden: Die Statusabfrage fragt genau einmal (kein Wiederholen), die Suche wiederholt
/// lesende Anfragen weiter.
#[tokio::test]
async fn status_polls_ask_once_and_searches_retry() {
    let server = MockServer::start().await;
    mock_get(&server, "/api2/json/cluster/resources", 503, "{}").await;
    let p = proxmox(&server).await;
    assert!(p.0.poll().await.is_err());
    let polled = server.received_requests().await.unwrap().len();
    assert_eq!(polled, 1, "die Statusabfrage wiederholt nicht");
    assert!(p.search(&q("px", "")).await.is_err());
    let searched = server.received_requests().await.unwrap().len() - polled;
    assert!(searched > 1, "die Suche wiederholt: {searched}");
}

/// Bestanden: Nach einer fehlgeschlagenen Statusabfrage liefert die Suche die letzte Liste mit
/// dem Hinweis „stale“; nach einer erfolgreichen Abfrage verschwindet der Hinweis.
#[tokio::test]
async fn stale_results_are_marked_until_the_system_answers_again() {
    let server = MockServer::start().await;
    mock_get(&server, "/api2/json/cluster/resources", 200, PX_RESOURCES).await;
    let p = proxmox(&server).await;
    let fresh = p.search(&q("px", "")).await.unwrap();
    assert!(
        fresh
            .iter()
            .all(|i| i.badges.iter().all(|b| b.text != "stale"))
    );
    server.reset().await;
    mock_get(&server, "/api2/json/cluster/resources", 503, "{}").await;
    assert!(p.0.poll().await.is_err());
    let stale = p.search(&q("px", "")).await.unwrap();
    assert_eq!(stale.len(), fresh.len());
    assert!(
        stale
            .iter()
            .all(|i| i.badges.iter().any(|b| b.text == "stale")),
        "{:?}",
        stale.iter().map(|i| &i.badges).collect::<Vec<_>>()
    );
    server.reset().await;
    mock_get(&server, "/api2/json/cluster/resources", 200, PX_RESOURCES).await;
    p.0.poll().await.unwrap();
    let again = p.search(&q("px", "")).await.unwrap();
    assert!(
        again
            .iter()
            .all(|i| i.badges.iter().all(|b| b.text != "stale"))
    );
}

// --- Verbindungsprüfung -----------------------------------------------------------------------

/// Bestanden: Die Verbindungsprüfung gibt weder im Ergebnis noch im Fehler das Token-Secret
/// preis, auch wenn der Server (oder ein Proxy davor) es wiederholt; ein deaktivierter Eintrag
/// wird geprüft, ein Name eines anderen Typs ist unbekannt.
#[tokio::test]
async fn a_connection_check_never_shows_the_secret() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401).set_body_raw(
            r#"{"data":null,"message":"token px-secret-0815 for PVEAPIToken=scry@pve!launcher=px-secret-0815 rejected"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let config = scry_config::load_str(&px_toml(&server.uri(), "enabled = false\n"))
        .config
        .integrations;
    let ctx = ctx_with(&[("scry/px", "px-secret-0815")]);
    let e = check_connection(&config, &ctx, "proxmox", "lab")
        .await
        .unwrap_err();
    let ConnectionError::Query(inner) = &e else {
        panic!("{e:?}");
    };
    for text in [e.to_string(), format!("{e:?}"), inner.message.clone()] {
        assert!(!text.contains("px-secret-0815"), "{text}");
    }
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        1,
        "einmal gefragt"
    );
    assert!(matches!(
        check_connection(&config, &ctx, "pbs", "lab").await,
        Err(ConnectionError::UnknownInstance { .. })
    ));
}

/// Bestanden: Eine erfolgreiche Prüfung zählt die Prüfungen und nennt die Probleme, das
/// schlimmste zuerst.
#[tokio::test]
async fn a_connection_check_reports_problems_worst_first() {
    let server = MockServer::start().await;
    mock_get(
        &server,
        "/api2/json/cluster/resources",
        200,
        r#"{"data":[
            {"id":"node/pve1","type":"node","node":"pve1","status":"online","cpu":0.95,"mem":1,"maxmem":4},
            {"id":"node/pve2","type":"node","node":"pve2","status":"offline"}
        ]}"#,
    )
    .await;
    let config = scry_config::load_str(&px_toml(&server.uri(), ""))
        .config
        .integrations;
    let report = check_connection(
        &config,
        &ctx_with(&[("scry/px", "px-secret-0815")]),
        "proxmox",
        "lab",
    )
    .await
    .unwrap();
    assert_eq!(report.checks, 2);
    assert_eq!(report.worst, Health::Down);
    let healths: Vec<Health> = report.problems.iter().map(|p| p.health).collect();
    assert_eq!(healths, [Health::Down, Health::Degraded]);
}
