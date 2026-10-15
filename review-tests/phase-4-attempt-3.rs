// Reviewer-Tests Phase 4 (Infrastructure), Versuch 3 (Nachtrag).
//
// Gehört nach `crates/integrations/tests/review_phase4_v3.rs` (nur Abhängigkeiten von
// `scry-integrations`). Bericht: docs/reviews/phase-4-attempt-3.md.
//
// Geprüfter Stand: `7711a03`. Die Tests prüfen die Nacharbeit zu P4v2-M1 (ein einmal
// fehlgeschlagener Teil wird aus der letzten Inventur übernommen) für Kubernetes, Komodo und PBS,
// die neue Einstufung nicht lesbarer Datastores (N3) und das Auslassen von „jetzt abfragen“
// während einer laufenden Abfrage (N5). Tests mit dem Präfix `befund_` beschreiben das ERWARTETE
// Verhalten und schlagen mit diesem Stand fehl; sie belegen Befunde im Bericht.
//
// Kein Test spricht mit einem echten System: alle Server sind wiremock-Instanzen auf 127.0.0.1.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::time::Duration;

use scry_core::{Provider, ProviderError, Query, async_trait};
use scry_integrations::Ctx;
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use scry_status::{Check, Health, Hub, StatusSource};
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

// --- Hilfen -------------------------------------------------------------------------------------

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

fn json(body: impl Into<String>) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.into(), "application/json")
}

async fn mock_get(server: &MockServer, p: &str, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(p))
        .respond_with(response)
        .mount(server)
        .await;
}

/// Lässt die angehaltene Uhr von Tokio um `d` weiterlaufen (die Zeit, die der Cache misst).
async fn later(d: Duration) {
    tokio::time::pause();
    tokio::time::advance(d).await;
    tokio::time::resume();
}

fn health_of(checks: &[Check], id_part: &str) -> Option<Health> {
    checks
        .iter()
        .find(|c| c.id.contains(id_part))
        .map(|c| c.health)
}

// --- Kubernetes ---------------------------------------------------------------------------------

const EMPTY: &str = r#"{"items":[]}"#;

const CRASHING_POD: &str = r#"{"items":[
    {"metadata":{"name":"web-5d4f8c7b9-abcde","namespace":"apps","creationTimestamp":"2026-10-15T08:00:00Z",
                 "ownerReferences":[{"kind":"ReplicaSet","name":"web-5d4f8c7b9","controller":true}]},
     "status":{"phase":"Running","containerStatuses":[{"name":"web","restartCount":12,"ready":false,
               "state":{"waiting":{"reason":"CrashLoopBackOff","message":"back-off 5m0s"}}}]}}
]}"#;

/// Ein Cluster, dessen Pod-Liste einmal antwortet (mit einem Pod in `CrashLoopBackOff`) und
/// danach immer HTTP 500 liefert; alle anderen Listen antworten leer.
async fn cluster_whose_pods_fail_after_one_answer()
-> (MockServer, Arc<scry_integrations::kubernetes::Kubernetes>) {
    let server = MockServer::start().await;
    for p in [
        "/api/v1/nodes",
        "/apis/apps/v1/deployments",
        "/apis/apps/v1/statefulsets",
        "/apis/apps/v1/daemonsets",
        "/apis/networking.k8s.io/v1/ingresses",
    ] {
        mock_get(&server, p, json(EMPTY)).await;
    }
    Mock::given(method("GET"))
        .and(path("/api/v1/pods"))
        .respond_with(json(CRASHING_POD))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mock_get(
        &server,
        "/api/v1/pods",
        ResponseTemplate::new(500)
            .set_body_raw(r#"{"message":"etcd leader changed"}"#, "application/json"),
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
        .remove(0);
    let k =
        scry_integrations::kubernetes::Kubernetes::new(cfg, ctx_with(&[("scry/k8s", "abc-123")]))
            .unwrap();
    (server, k)
}

/// Gegenprobe zur Behebung von P4v2-M1: Nach einem einzelnen Fehlschlag der Pod-Liste bleibt der
/// Pod mit Problem stehen, die Lücke wird als „unbekannt“ gemeldet (bestanden).
#[tokio::test]
async fn kubernetes_keeps_the_pods_of_a_list_that_failed_once() {
    let (_server, k) = cluster_whose_pods_fail_after_one_answer().await;
    let first = k.poll().await.unwrap();
    assert_eq!(
        health_of(&first, "web-5d4f8c7b9-abcde"),
        Some(Health::Degraded)
    );
    let second = k.poll().await.unwrap();
    assert_eq!(
        health_of(&second, "web-5d4f8c7b9-abcde"),
        Some(Health::Degraded),
        "{second:#?}"
    );
    assert_eq!(health_of(&second, "cluster"), Some(Health::Unknown));
}

/// `Cache::last` verspricht „höchstens zehnmal die Lebensdauer alt“ (bei Kubernetes 150 s). Die
/// übernommene Liste wird aber mit dem neuen Inventar gespeichert und bekommt dabei einen neuen
/// Zeitstempel (`Cache::store`). Bei der nächsten Abfrage gilt sie wieder als frisch. Solange
/// die übrigen Listen antworten, wird eine nie wieder gelesene Pod-Liste so ohne Ende
/// weitergereicht: Hier ist der Pod 400 s nach der letzten echten Antwort noch da.
#[tokio::test]
async fn befund_a_carried_over_list_does_not_outlive_its_time_limit() {
    let (_server, k) = cluster_whose_pods_fail_after_one_answer().await;
    k.poll().await.unwrap();
    let mut checks = Vec::new();
    for _ in 0..4 {
        // Die Statusabfrage läuft alle 30 s; 100 s liegen weit unter der Grenze von 150 s.
        later(Duration::from_secs(100)).await;
        checks = k.poll().await.unwrap();
    }
    assert_eq!(health_of(&checks, "cluster"), Some(Health::Unknown));
    assert_eq!(
        health_of(&checks, "web-5d4f8c7b9-abcde"),
        None,
        "400 s nach der letzten Antwort der Pod-Liste wird ihr Inhalt noch übernommen"
    );
}

// --- Komodo -------------------------------------------------------------------------------------

const KO_SERVERS: &str =
    r#"[{"id":"srv1","type":"Server","name":"docker-01","info":{"state":"Ok"}}]"#;
const KO_STACKS: &str = r#"[
    {"id":"stk1","type":"Stack","name":"photos","info":{"server_id":"srv1","state":"running"}},
    {"id":"stk4","type":"Stack","name":"broken","info":{"server_id":"srv1","state":"restarting"}}
]"#;

async fn komodo_whose_stacks_fail_after_one_answer()
-> (MockServer, Arc<scry_integrations::komodo::Komodo>) {
    let server = MockServer::start().await;
    let read = |request: &str| {
        Mock::given(method("POST"))
            .and(path("/read"))
            .and(body_partial_json(serde_json::json!({ "type": request })))
    };
    read("ListServers")
        .respond_with(json(KO_SERVERS))
        .mount(&server)
        .await;
    read("ListStacks")
        .respond_with(json(KO_STACKS))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    read("ListStacks")
        .respond_with(
            ResponseTemplate::new(500)
                .set_body_raw(r#"{"error":"database busy"}"#, "application/json"),
        )
        .mount(&server)
        .await;
    read("ListDeployments")
        .respond_with(json("[]"))
        .mount(&server)
        .await;
    read("ListProcedures")
        .respond_with(json("[]"))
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
    let ctx = ctx_with(&[("scry/ko-key", "K-1"), ("scry/ko-secret", "S-1")]);
    (
        server,
        scry_integrations::komodo::Komodo::new(cfg, ctx).unwrap(),
    )
}

/// Komodo (ohne eigenen Unit-Test für `carry_over`): Ein einmal fehlgeschlagenes `ListStacks`
/// behält die Stacks und ihre Störung, die Liste wird als „unbekannt“ gemeldet (bestanden).
#[tokio::test]
async fn komodo_keeps_the_stacks_of_a_list_that_failed_once() {
    let (_server, ko) = komodo_whose_stacks_fail_after_one_answer().await;
    let first = ko.poll().await.unwrap();
    assert_eq!(health_of(&first, "stk4"), Some(Health::Down), "{first:#?}");
    let second = ko.poll().await.unwrap();
    assert_eq!(
        health_of(&second, "stk4"),
        Some(Health::Down),
        "{second:#?}"
    );
    assert_eq!(health_of(&second, "list/stacks"), Some(Health::Unknown));
}

/// Ergebnisse aus einem Inventar, das nach einem Fehlschlag weiterverwendet wird, tragen in der
/// Suche „veraltet“ (P4-N3). Übernommene Teile sind genauso alt, tragen die Marke aber nicht:
/// `Cache::stale` ist nach dem erfolgreichen Speichern des gemischten Inventars falsch. Die Suche
/// `ko` zeigt die Stacks aus der vorigen Antwort wie aktuelle, samt ihrer Aktionen.
#[tokio::test]
async fn befund_carried_over_stacks_are_marked_stale_in_the_search() {
    let (_server, ko) = komodo_whose_stacks_fail_after_one_answer().await;
    ko.poll().await.unwrap();
    ko.poll().await.unwrap();
    let items = scry_integrations::komodo::KomodoProvider(ko)
        .search(&q("ko", ""))
        .await
        .unwrap();
    let photos = items
        .iter()
        .find(|i| i.title == "photos")
        .expect("der übernommene Stack");
    assert!(
        photos.badges.iter().any(|b| b.text == "stale"),
        "ein Stack aus der vorigen Antwort ohne Marke: {:?}",
        photos.badges
    );
}

// --- Proxmox Backup Server ----------------------------------------------------------------------

/// Die Wanduhr der PBS-Tests (Sekunden), verstellbar.
static PBS_CLOCK: AtomicI64 = AtomicI64::new(1_792_065_600);

fn pbs_clock() -> i64 {
    PBS_CLOCK.load(Ordering::SeqCst)
}

fn groups_of(id: &str, last_backup: i64) -> ResponseTemplate {
    json(format!(
        r#"{{"data":[{{"backup-type":"vm","backup-id":"{id}","last-backup":{last_backup},"backup-count":3}}]}}"#
    ))
}

async fn pbs_on(
    server: &MockServer,
    clock: scry_integrations::pbs::Clock,
) -> Arc<scry_integrations::pbs::Pbs> {
    let toml = format!(
        "[[integrations.pbs]]\nname = \"backup\"\nurl = \"{}\"\ntimeout = \"60s\"\ntoken_id = \"scry@pbs!launcher\"\ntoken_secret = \"credman:scry/pbs\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .pbs
        .remove(0);
    scry_integrations::pbs::Pbs::with_clock(cfg, ctx_with(&[("scry/pbs", "pbs-secret-1")]), clock)
        .unwrap()
}

async fn pbs_basics(server: &MockServer, usage: &str) {
    mock_get(
        server,
        "/api2/json/admin/datastore",
        json(r#"{"data":[{"store":"main"},{"store":"usb"}]}"#),
    )
    .await;
    mock_get(
        server,
        "/api2/json/status/datastore-usage",
        json(usage.to_owned()),
    )
    .await;
    mock_get(
        server,
        "/api2/json/nodes/localhost/tasks",
        json(r#"{"data":[]}"#),
    )
    .await;
}

const USAGE_BOTH: &str = r#"{"data":[{"store":"main","total":1000,"used":100,"avail":900},{"store":"usb","total":1000,"used":100,"avail":900}]}"#;
const USAGE_USB_OFF: &str = r#"{"data":[{"store":"main","total":1000,"used":100,"avail":900},{"store":"usb","error":"datastore 'usb' is not mounted"}]}"#;

/// Gegenprobe zur Behebung von P4v2-M1 für PBS (ohne eigenen Unit-Test): Ein Datastore, dessen
/// Gruppen einmal nicht lesbar sind, behält seine überfällige Gruppe (bestanden).
#[tokio::test]
async fn pbs_a_datastore_that_fails_once_keeps_its_overdue_group() {
    fn fixed() -> i64 {
        1_792_065_600
    }
    let server = MockServer::start().await;
    pbs_basics(&server, USAGE_BOTH).await;
    mock_get(
        &server,
        "/api2/json/admin/datastore/usb/groups",
        groups_of("200", fixed() - 3600),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/api2/json/admin/datastore/main/groups"))
        .respond_with(groups_of("100", fixed() - 10 * 86_400))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mock_get(
        &server,
        "/api2/json/admin/datastore/main/groups",
        ResponseTemplate::new(500).set_body_string("busy"),
    )
    .await;
    let pbs = pbs_on(&server, fixed).await;
    let first = pbs.poll().await.unwrap();
    assert_eq!(
        health_of(&first, "group/main/vm/100"),
        Some(Health::Degraded),
        "{first:#?}"
    );
    let second = pbs.poll().await.unwrap();
    assert_eq!(
        health_of(&second, "group/main/vm/100"),
        Some(Health::Degraded),
        "{second:#?}"
    );
    assert_eq!(health_of(&second, "backups"), Some(Health::Degraded));
}

/// Ein Wechseldatenträger wird ausgehängt, während Scry läuft (N3: gewählter Zustand,
/// „unbekannt“). Seine Gruppen kommen bei jeder Abfrage aus der vorigen Inventur, mit neuem
/// Zeitstempel (siehe oben), also ohne Ende. Ihr letztes Backup altert dabei: Nach
/// `max_backup_age` meldet „backups“ die Gruppen des ausgehängten Datenträgers als überfällig,
/// aus einer Liste, die seit Tagen niemand gelesen hat. Vor der Nacharbeit hatte ein nicht
/// lesbarer Datastore keine Gruppen.
#[tokio::test]
async fn befund_an_unmounted_datastore_reports_no_overdue_backups_from_its_old_list() {
    let start = pbs_clock();
    let server = MockServer::start().await;
    pbs_basics(&server, USAGE_BOTH).await;
    mock_get(
        &server,
        "/api2/json/admin/datastore/main/groups",
        groups_of("100", start - 3600),
    )
    .await;
    mock_get(
        &server,
        "/api2/json/admin/datastore/usb/groups",
        groups_of("200", start - 3600),
    )
    .await;
    let pbs = pbs_on(&server, pbs_clock).await;
    let first = pbs.poll().await.unwrap();
    assert_eq!(health_of(&first, "backups"), Some(Health::Ok), "{first:#?}");

    // Ausgehängt; „main“ sichert weiter (sein letztes Backup ist immer eine Stunde alt).
    server.reset().await;
    let three_days_later = start + 3 * 86_400;
    pbs_basics(&server, USAGE_USB_OFF).await;
    mock_get(
        &server,
        "/api2/json/admin/datastore/main/groups",
        groups_of("100", three_days_later - 3600),
    )
    .await;
    mock_get(
        &server,
        "/api2/json/admin/datastore/usb/groups",
        ResponseTemplate::new(400).set_body_raw(
            r#"{"data":null,"message":"datastore 'usb' is not mounted"}"#,
            "application/json",
        ),
    )
    .await;
    // Abfragen im Minutentakt über drei Tage: hier zwei, dann steht die Uhr drei Tage später.
    pbs.poll().await.unwrap();
    PBS_CLOCK.store(three_days_later, Ordering::SeqCst);
    let checks = pbs.poll().await.unwrap();
    PBS_CLOCK.store(start, Ordering::SeqCst);
    assert_eq!(
        health_of(&checks, "datastore/usb"),
        Some(Health::Unknown),
        "{checks:#?}"
    );
    assert_eq!(
        health_of(&checks, "backups"),
        Some(Health::Ok),
        "überfällig aus der alten Liste eines ausgehängten Datastores: {checks:#?}"
    );
}

/// N3 erkennt einen „gewählten“ Zustand an Wörtern im Fehlertext: „not mounted“, „maintenance“,
/// „permission“, „forbidden“, „403“. Der Text enthält aber auch Dienstname, Rechner und Port
/// (`scry-net`: „{service}: no answer from {host} within the time limit“) und den Text des
/// Servers. Eine echte Störung wird damit zu „unbekannt“:
/// * eine Zeitüberschreitung gegen einen Server, dessen Port „403“ enthält,
/// * ein Chunk-Store, den das Betriebssystem nicht öffnen lässt („Permission denied (os error
///   13)“): Sicherungen auf diesen Datastore scheitern.
#[tokio::test]
async fn befund_a_real_failure_of_one_datastore_is_down() {
    fn fixed() -> i64 {
        1_792_065_600
    }
    // Ein Port mit „403“ (wie 8403 hinter einem Proxy).
    let listener = [
        14030u16, 24030, 34030, 40300, 40301, 40302, 40303, 44030, 54030,
    ]
    .into_iter()
    .find_map(|p| std::net::TcpListener::bind(("127.0.0.1", p)).ok())
    .expect("ein freier Port mit 403");
    let server = MockServer::builder().listener(listener).start().await;
    assert!(server.uri().contains("403"), "{}", server.uri());
    pbs_basics(&server, USAGE_BOTH).await;
    mock_get(
        &server,
        "/api2/json/admin/datastore/main/groups",
        groups_of("100", fixed() - 3600).set_delay(Duration::from_secs(8)),
    )
    .await;
    mock_get(
        &server,
        "/api2/json/admin/datastore/usb/groups",
        ResponseTemplate::new(500).set_body_raw(
            r#"{"data":null,"message":"unable to open chunk store 'usb' at \"/mnt/usb/.chunks\" - Permission denied (os error 13)"}"#,
            "application/json",
        ),
    )
    .await;
    let toml = format!(
        "[[integrations.pbs]]\nname = \"backup\"\nurl = \"{}\"\ntimeout = \"3s\"\ntoken_id = \"scry@pbs!launcher\"\ntoken_secret = \"credman:scry/pbs\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .pbs
        .remove(0);
    let pbs = scry_integrations::pbs::Pbs::with_clock(
        cfg,
        ctx_with(&[("scry/pbs", "pbs-secret-1")]),
        fixed,
    )
    .unwrap();
    let checks = pbs.poll().await.unwrap();
    let detail = |id: &str| {
        checks
            .iter()
            .find(|c| c.id == id)
            .and_then(|c| c.detail.clone())
    };
    assert_eq!(
        (
            health_of(&checks, "datastore/main"),
            health_of(&checks, "datastore/usb")
        ),
        (Some(Health::Down), Some(Health::Down)),
        "main: {:?} / usb: {:?}",
        detail("datastore/main"),
        detail("datastore/usb")
    );
}

// --- Hub: „jetzt abfragen“ während einer Abfrage (P4v2-N5) --------------------------------------

/// Eine Quelle, deren Abfrage 3 s dauert.
struct Slow {
    polls: AtomicU32,
}

#[async_trait]
impl StatusSource for Slow {
    fn id(&self) -> String {
        "slow".into()
    }
    fn name(&self) -> String {
        "Slow".into()
    }
    fn interval(&self) -> Duration {
        Duration::from_secs(60)
    }
    async fn poll(&self) -> Result<Vec<Check>, ProviderError> {
        self.polls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_secs(3)).await;
        Ok(vec![Check::new("a", "a", Health::Ok)])
    }
}

/// Ein `refresh` während der laufenden Abfrage löst danach keine zweite aus; eins nach der
/// Sperrzeit von 5 s schon (bestanden; im Hub ohne eigenen Test).
#[tokio::test(start_paused = true)]
async fn refresh_during_a_poll_does_not_start_another_one() {
    let source = Arc::new(Slow {
        polls: AtomicU32::new(0),
    });
    let hub = Hub::new(tokio::runtime::Handle::current());
    hub.set_sources(vec![source.clone()]);
    for _ in 0..30 {
        if source.polls.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::advance(Duration::from_millis(100)).await;
        tokio::task::yield_now().await;
    }
    assert_eq!(
        source.polls.load(Ordering::SeqCst),
        1,
        "die erste Abfrage läuft"
    );
    tokio::time::advance(Duration::from_secs(1)).await;
    tokio::task::yield_now().await;
    hub.refresh();
    hub.refresh();
    // Die Abfrage endet nach 3 s; danach 4 s Ruhe (unter der Sperrzeit von 5 s).
    for _ in 0..60 {
        tokio::time::advance(Duration::from_millis(100)).await;
        tokio::task::yield_now().await;
    }
    assert_eq!(
        source.polls.load(Ordering::SeqCst),
        1,
        "keine zweite Abfrage nach dem Ende"
    );
    // Nach der Sperrzeit fragt `refresh` wieder.
    tokio::time::advance(Duration::from_secs(2)).await;
    tokio::task::yield_now().await;
    hub.refresh();
    for _ in 0..10 {
        tokio::time::advance(Duration::from_millis(100)).await;
        tokio::task::yield_now().await;
    }
    assert_eq!(source.polls.load(Ordering::SeqCst), 2);
    hub.stop();
}
