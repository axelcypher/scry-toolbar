// Reviewer-Tests Phase 4 (Infrastructure), Versuch 4 (Nachtrag).
//
// Gehört nach `crates/integrations/tests/review_phase4_v4.rs` (nur Abhängigkeiten von
// `scry-integrations`). Geprüfter Stand: `898d2d6` (Branch `phase-5`), Nacharbeit `495c6b1`.
//
// Alle Tests sichern die Behebungen von P4v3-M1, N1 und N3 ab und bestehen. Die Konfigurationen
// setzen ein großzügiges Zeitlimit (60 s).
//
// Kein Test spricht mit einem echten System: alle Server sind wiremock-Instanzen auf 127.0.0.1.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use scry_core::{Item, Provider, Query};
use scry_integrations::Ctx;
use scry_integrations::kubernetes::{Kubernetes, KubernetesProvider};
use scry_integrations::pbs::{Pbs, PbsProvider};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use scry_status::{Check, Health, StatusSource};
use wiremock::matchers::{method, path};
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

fn q(keyword: &str) -> Query {
    Query {
        raw: format!("{keyword} "),
        text: String::new(),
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

/// Lässt die angehaltene Uhr von Tokio um `d` weiterlaufen (die Zeit, die Cache und
/// `AnsweredParts` messen).
async fn later(d: Duration) {
    tokio::time::pause();
    tokio::time::advance(d).await;
    tokio::time::resume();
}

fn health_of(checks: &[Check], id: &str) -> Option<Health> {
    checks.iter().find(|c| c.id == id).map(|c| c.health)
}

fn stale(item: &Item) -> bool {
    item.badges.iter().any(|b| b.text == "stale")
}

// --- PBS ----------------------------------------------------------------------------------------

/// 2026-10-15 12:00 UTC.
fn fixed() -> i64 {
    1_792_065_600
}

fn groups_of(id: &str, last_backup: i64) -> ResponseTemplate {
    json(format!(
        r#"{{"data":[{{"backup-type":"vm","backup-id":"{id}","last-backup":{last_backup},"backup-count":3}}]}}"#
    ))
}

async fn pbs(server: &MockServer) -> Arc<Pbs> {
    let toml = format!(
        "[[integrations.pbs]]\nname = \"backup\"\nurl = \"{}\"\ntimeout = \"60s\"\ntoken_id = \"scry@pbs!launcher\"\ntoken_secret = \"credman:scry/pbs\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .pbs
        .remove(0);
    Pbs::with_clock(cfg, ctx_with(&[("scry/pbs", "pbs-review-secret-4")]), fixed).unwrap()
}

async fn pbs_basics(server: &MockServer) {
    mock_get(
        server,
        "/api2/json/admin/datastore",
        json(r#"{"data":[{"store":"main"},{"store":"usb"}]}"#),
    )
    .await;
    mock_get(
        server,
        "/api2/json/status/datastore-usage",
        json(
            r#"{"data":[{"store":"main","total":1000,"used":100,"avail":900},{"store":"usb","total":1000,"used":100,"avail":900}]}"#,
        ),
    )
    .await;
    mock_get(
        server,
        "/api2/json/nodes/localhost/tasks",
        json(r#"{"data":[]}"#),
    )
    .await;
    mock_get(
        server,
        "/api2/json/admin/datastore/main/groups",
        groups_of("100", fixed() - 3600),
    )
    .await;
}

/// The groups of `usb` answer once (one overdue group), then always with `then`.
async fn usb_groups_then(server: &MockServer, then: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path("/api2/json/admin/datastore/usb/groups"))
        .respond_with(groups_of("200", fixed() - 10 * 86_400))
        .up_to_n_times(1)
        .mount(server)
        .await;
    mock_get(server, "/api2/json/admin/datastore/usb/groups", then).await;
}

/// P4v3-M1: Die Gruppen eines Datastores, der nach einer Antwort dauerhaft mit 500 scheitert,
/// bleiben zunächst stehen (überfällig, in der Suche „stale“), aber nur bis zehnmal die
/// Cache-Zeit (300 s) nach ihrer letzten echten Antwort, auch wenn jede Abfrage sie erneut
/// übernimmt. Danach bleibt nur der gestörte Datastore (bestanden).
#[tokio::test]
async fn pbs_carried_groups_end_after_their_time_limit_and_are_stale_until_then() {
    let server = MockServer::start().await;
    pbs_basics(&server).await;
    usb_groups_then(&server, ResponseTemplate::new(500).set_body_string("busy")).await;
    let p = pbs(&server).await;
    let first = p.poll().await.unwrap();
    assert_eq!(
        health_of(&first, "group/usb/vm/200"),
        Some(Health::Degraded)
    );
    later(Duration::from_secs(100)).await;
    let second = p.poll().await.unwrap();
    assert_eq!(
        health_of(&second, "group/usb/vm/200"),
        Some(Health::Degraded),
        "eine bestätigte Störung bleibt: {second:#?}"
    );
    assert_eq!(health_of(&second, "datastore/usb"), Some(Health::Down));
    let items = PbsProvider(p.clone()).search(&q("pbs")).await.unwrap();
    let group = items.iter().find(|i| i.id.contains("vm/200")).unwrap();
    assert!(stale(group), "{:?}", group.badges);
    let fresh = items.iter().find(|i| i.id.contains("vm/100")).unwrap();
    assert!(!stale(fresh), "{:?}", fresh.badges);
    let mut last = Vec::new();
    for _ in 0..3 {
        later(Duration::from_secs(100)).await;
        last = p.poll().await.unwrap();
    }
    assert_eq!(health_of(&last, "group/usb/vm/200"), None, "{last:#?}");
    assert_eq!(health_of(&last, "datastore/usb"), Some(Health::Down));
}

/// P4v3-N1: Kein Recht auf einen Datastore (HTTP 403) ist ein gewählter Zustand: „unbekannt“,
/// und seine übernommenen Gruppen zählen nicht als überfällig (bestanden).
#[tokio::test]
async fn pbs_a_datastore_without_rights_is_unknown_and_its_old_groups_are_not_judged() {
    let server = MockServer::start().await;
    pbs_basics(&server).await;
    usb_groups_then(
        &server,
        ResponseTemplate::new(403).set_body_raw(
            r#"{"data":null,"message":"permission check failed"}"#,
            "application/json",
        ),
    )
    .await;
    let p = pbs(&server).await;
    let first = p.poll().await.unwrap();
    assert_eq!(health_of(&first, "backups"), Some(Health::Degraded));
    let second = p.poll().await.unwrap();
    assert_eq!(health_of(&second, "datastore/usb"), Some(Health::Unknown));
    assert_eq!(health_of(&second, "group/usb/vm/200"), None, "{second:#?}");
    assert_eq!(
        health_of(&second, "backups"),
        Some(Health::Ok),
        "{second:#?}"
    );
}

/// P4v3-N1: Ein Client-Fehler ohne eine der Meldungen von PBS (hier 400 „parameter
/// verification failed“) und ein Serverfehler mit „Permission denied“ des Betriebssystems sind
/// Störungen, keine gewählten Zustände (bestanden).
#[tokio::test]
async fn pbs_other_errors_of_a_datastore_are_down() {
    for (status, message) in [
        (
            400,
            "parameter verification failed - 'store': value does not match the regex pattern",
        ),
        (
            500,
            "unable to open chunk store - Permission denied (os error 13)",
        ),
    ] {
        let server = MockServer::start().await;
        pbs_basics(&server).await;
        mock_get(
            &server,
            "/api2/json/admin/datastore/usb/groups",
            ResponseTemplate::new(status).set_body_raw(
                format!(r#"{{"data":null,"message":"{message}"}}"#),
                "application/json",
            ),
        )
        .await;
        let checks = pbs(&server).await.poll().await.unwrap();
        assert_eq!(
            health_of(&checks, "datastore/usb"),
            Some(Health::Down),
            "{status}: {checks:#?}"
        );
    }
}

// --- Kubernetes ---------------------------------------------------------------------------------

const EMPTY: &str = r#"{"items":[]}"#;

const DEPLOYMENT: &str = r#"{"items":[
    {"metadata":{"name":"web","namespace":"apps"},"spec":{"replicas":1},
     "status":{"replicas":1,"readyReplicas":1,"availableReplicas":1,"updatedReplicas":1}}
]}"#;

fn crashing_pod(name: &str) -> String {
    format!(
        r#"{{"items":[
    {{"metadata":{{"name":"{name}","namespace":"apps","creationTimestamp":"2026-10-15T08:00:00Z",
                 "ownerReferences":[{{"kind":"ReplicaSet","name":"web-5d4f8c7b9","controller":true}}]}},
     "status":{{"phase":"Running","containerStatuses":[{{"name":"web","restartCount":12,"ready":false,
               "state":{{"waiting":{{"reason":"CrashLoopBackOff","message":"back-off 5m0s"}}}}}}]}}}}
]}}"#
    )
}

/// P4v3-N3: Die Eigentümer der Pods werden nach der Übernahme aufgelöst. Scheitert nur die
/// Deployment-Liste, zeigt ein neuer Pod (neuer Name, derselbe ReplicaSet) weiter sein
/// Deployment, aus der übernommenen Liste (bestanden).
#[tokio::test]
async fn kubernetes_a_new_pod_shows_the_deployment_of_a_carried_list() {
    let server = MockServer::start().await;
    for p in [
        "/api/v1/nodes",
        "/apis/apps/v1/statefulsets",
        "/apis/apps/v1/daemonsets",
        "/apis/networking.k8s.io/v1/ingresses",
    ] {
        mock_get(&server, p, json(EMPTY)).await;
    }
    Mock::given(method("GET"))
        .and(path("/apis/apps/v1/deployments"))
        .respond_with(json(DEPLOYMENT))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mock_get(
        &server,
        "/apis/apps/v1/deployments",
        ResponseTemplate::new(500).set_body_string("etcd leader changed"),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/pods"))
        .respond_with(json(crashing_pod("web-5d4f8c7b9-abcde")))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mock_get(
        &server,
        "/api/v1/pods",
        json(crashing_pod("web-5d4f8c7b9-fghij")),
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
    let k = Kubernetes::new(cfg, ctx_with(&[("scry/k8s", "k8s-review-token-4")])).unwrap();
    k.poll().await.unwrap();
    let checks = k.poll().await.unwrap();
    assert_eq!(health_of(&checks, "cluster"), Some(Health::Unknown));
    let items = KubernetesProvider(k).search(&q("k8s")).await.unwrap();
    let pod = items
        .iter()
        .find(|i| i.title == "web-5d4f8c7b9-fghij")
        .unwrap_or_else(|| panic!("{items:#?}"));
    let subtitle = pod.subtitle.as_deref().unwrap_or_default();
    assert!(subtitle.contains("Deployment web"), "{subtitle}");
    assert!(!stale(pod), "die Pod-Liste ist aktuell: {:?}", pod.badges);
    let web = items.iter().find(|i| i.title == "web").unwrap();
    assert!(
        stale(web),
        "das Deployment kommt aus der übernommenen Liste"
    );
}
