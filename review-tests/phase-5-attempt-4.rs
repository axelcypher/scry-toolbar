// Reviewer-Tests Phase 5 (Network, home and services), Versuch 4 (Nachtrag zu `d068804`).
//
// Gehört nach `crates/integrations/tests/review_phase5_v4.rs` (nur Abhängigkeiten von
// `scry-integrations`). Geprüfter Stand: `21186dd`. Bericht: docs/reviews/phase-5-attempt-4.md.
//
// Die Tests sichern die Behebung von P5v3-M1 und P5v3-N1 auf Wegen ab, die
// `tests/sign_in_guard.rs` nicht geht: Kubernetes-403 ist keine Ablehnung, gleichzeitige Listen
// über mehrere Namespaces bilden einen Versuch, eine Aktion von Proxmox geht in der Wartezeit
// nicht hinaus, Komodo nimmt auch ein neues Secret (nicht nur einen neuen Schlüssel) sofort, und
// Home Assistant liest die Bereiche mit einem Administrator-Token sofort, nachdem vorher ein Token
// ohne Administratorrechte eingetragen war.
//
// Kein Test spricht mit einem echten System: alle Server sind wiremock-Instanzen auf 127.0.0.1.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use futures::future::join_all;
use scry_core::{Provider, ProviderErrorKind, Query};
use scry_integrations::Ctx;
use scry_integrations::homeassistant::{HomeAssistant, HomeAssistantProvider};
use scry_integrations::komodo::{Komodo, KomodoProvider};
use scry_integrations::kubernetes::{Kubernetes, KubernetesProvider};
use scry_integrations::proxmox::{Proxmox, ProxmoxProvider};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use scry_status::StatusSource;
use serde_json::json;
use wiremock::matchers::{any, header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

// --- Hilfen -------------------------------------------------------------------------------------

fn ctx(secrets: &[(&str, &str)]) -> (Ctx, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore::default());
    for (k, v) in secrets {
        store.write(k, &SecretString::new(*v), None).unwrap();
    }
    (
        Ctx {
            secrets: Secrets::new(store.clone(), None),
            german: false,
        },
        store,
    )
}

fn query(keyword: &str) -> Query {
    Query {
        raw: format!("{keyword} "),
        text: String::new(),
        keyword: Some(keyword.into()),
        generation: 1,
    }
}

fn json_body(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
}

async fn requests(server: &MockServer) -> Vec<Request> {
    server.received_requests().await.unwrap()
}

/// Lässt die angehaltene Uhr von Tokio um `d` weiterlaufen (die Zeit, die Cache und
/// `SignInGuard` messen).
async fn later(d: Duration) {
    tokio::time::pause();
    tokio::time::advance(d).await;
    tokio::time::resume();
}

fn config(kind: &str, server: &MockServer, fields: &str) -> scry_config::Config {
    let toml = format!(
        "[[integrations.{kind}]]\nname = \"lab\"\nurl = \"{}\"\ntimeout = \"60s\"\n{fields}",
        server.uri()
    );
    let loaded = scry_config::load_str(&toml);
    assert!(
        loaded.errors().next().is_none(),
        "{kind}: {:?}",
        loaded.diagnostics
    );
    loaded.config
}

// --- Kubernetes ---------------------------------------------------------------------------------

/// Eine 403 sagt bei Kubernetes nur, dass der Rolle ein Recht fehlt (RBAC); sie darf keine
/// Wartezeit auslösen: Jede Suche fragt wieder (bestanden).
#[tokio::test]
async fn kubernetes_a_403_is_no_rejection_and_is_asked_again() {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"kind":"Status","status":"Failure","reason":"Forbidden","code":403}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let cfg = config("kubernetes", &server, "token = \"credman:scry/k8s\"\n")
        .integrations
        .kubernetes
        .remove(0);
    let (ctx, _store) = ctx(&[("scry/k8s", "k8s-review-token-4")]);
    let p = KubernetesProvider(Kubernetes::new(cfg, ctx).unwrap());
    let mut counts = Vec::new();
    for _ in 0..3 {
        // Die Art bleibt `Unauthorized` (sie umfasst „fehlende Rechte“); die Meldung nennt das
        // fehlende Recht, nicht die Wartezeit des Guards.
        let e = p.search(&query("k8s")).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
        assert!(
            !e.message.contains("tries again"),
            "eine 403 löst keine Wartezeit aus: {e}"
        );
        counts.push(requests(&server).await.len());
    }
    assert!(
        counts[0] >= 1 && counts[1] > counts[0] && counts[2] > counts[1],
        "jede Suche fragt wieder: {counts:?}"
    );
}

/// Drei Namespaces: Ein Versuch schickt alle Listen gleichzeitig (Knoten und fünf Listen je
/// Namespace). Vier Suchen und zwei Abfragen zugleich bilden einen Versuch; die Wartezeit
/// verdoppelt sich je Versuch einmal: c, 2c, 2c, 3c Anfragen nach 0 s, 61 s, 122 s und 183 s
/// (bestanden).
#[tokio::test]
async fn kubernetes_parallel_lists_and_callers_are_one_attempt() {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(401).set_body_raw(
            r#"{"kind":"Status","status":"Failure","reason":"Unauthorized","code":401}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let cfg = config(
        "kubernetes",
        &server,
        "token = \"credman:scry/k8s\"\nnamespaces = [\"apps\", \"media\", \"infra\"]\n",
    )
    .integrations
    .kubernetes
    .remove(0);
    let (ctx, _store) = ctx(&[("scry/k8s", "k8s-review-token-4")]);
    let p = Arc::new(KubernetesProvider(Kubernetes::new(cfg, ctx).unwrap()));
    let round = || {
        let p = p.clone();
        async move {
            let q = query("k8s");
            let searches = join_all((0..4).map(|_| p.search(&q)));
            let polls = join_all((0..2).map(|_| p.0.poll()));
            let (s, c) = tokio::join!(searches, polls);
            assert!(s.iter().all(Result::is_err) && c.iter().all(Result::is_err));
        }
    };
    let mut counts = Vec::new();
    round().await;
    counts.push(requests(&server).await.len());
    for _ in 0..3 {
        later(Duration::from_secs(61)).await;
        round().await;
        counts.push(requests(&server).await.len());
    }
    let c = counts[0];
    eprintln!("Anfragen je Durchgang: {counts:?}");
    assert!(c >= 16, "ein Versuch fragt alle Listen: {c}");
    assert_eq!(
        counts,
        [c, 2 * c, 2 * c, 3 * c],
        "Anfragen nach jedem Durchgang"
    );
}

// --- Proxmox: keine Aktion in der Wartezeit -------------------------------------------------------

const PVE_RESOURCES: &str = r#"{"data":[
    {"id":"qemu/101","type":"qemu","node":"pve1","vmid":101,"name":"db","status":"stopped","maxmem":4294967296}
]}"#;

/// Das Token wird widerrufen, nachdem die Suche es angenommen hatte. Die Abfrage bekommt die 401;
/// danach geht weder eine Abfrage noch ein Start der VM hinaus (kein POST). Ein neues Secret geht
/// sofort hinaus, auch mit der Aktion (bestanden).
#[tokio::test]
async fn proxmox_a_rejected_token_sends_no_action_and_a_new_secret_goes_out_at_once() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api2/json/cluster/resources"))
        .respond_with(json_body(PVE_RESOURCES))
        .mount(&server)
        .await;
    let cfg = config(
        "proxmox",
        &server,
        "token_id = \"scry@pve!launcher\"\ntoken_secret = \"credman:scry/px\"\n",
    )
    .integrations
    .proxmox
    .remove(0);
    let (ctx, store) = ctx(&[("scry/px", "00000000-0000-4000-8000-000000000004")]);
    let p = ProxmoxProvider(Proxmox::new(cfg, ctx).unwrap());
    let items = p.search(&query("pve")).await.unwrap();
    assert!(items.iter().any(|i| i.id == "qemu/101"), "{items:#?}");
    server.reset().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(401).set_body_string("invalid token value!"))
        .mount(&server)
        .await;
    let e = p.0.poll().await.unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
    let after_poll = requests(&server).await.len();
    assert_eq!(after_poll, 1);
    let args = json!({"vmid": 101, "kind": "qemu"});
    for _ in 0..3 {
        assert!(p.0.poll().await.is_err());
        let e = p.execute("qemu/101", "vm.start", &args).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
    }
    let reqs = requests(&server).await;
    assert_eq!(reqs.len(), after_poll, "nichts mehr während der Wartezeit");
    store
        .write(
            "scry/px",
            &SecretString::new("00000000-0000-4000-8000-000000000005"),
            None,
        )
        .unwrap();
    let _ = p.execute("qemu/101", "vm.start", &args).await;
    let reqs = requests(&server).await;
    assert!(
        reqs.iter().any(|r| r.method.as_str() == "POST"),
        "die Aktion mit dem neuen Secret geht sofort hinaus: {:?}",
        reqs.iter()
            .map(|r| r.url.path().to_owned())
            .collect::<Vec<_>>()
    );
}

// --- Komodo: ein neues Secret, nicht nur ein neuer Schlüssel ------------------------------------

/// Der Guard vergleicht Schlüssel und Secret zusammen. `sign_in_guard.rs` ändert nur den
/// Schlüssel; hier ändert sich nur das Secret, und es geht ebenfalls sofort hinaus (bestanden).
#[tokio::test]
async fn komodo_a_new_api_secret_alone_goes_out_at_once() {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(401).set_body_string("invalid api key"))
        .mount(&server)
        .await;
    let cfg = config(
        "komodo",
        &server,
        "api_key = \"credman:scry/ko-key\"\napi_secret = \"credman:scry/ko-secret\"\n",
    )
    .integrations
    .komodo
    .remove(0);
    let (ctx, store) = ctx(&[
        ("scry/ko-key", "K-review-4"),
        ("scry/ko-secret", "S-review-4"),
    ]);
    let p = KomodoProvider(Komodo::new(cfg, ctx).unwrap());
    let e = p.search(&query("ko")).await.unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
    let first = requests(&server).await.len();
    for _ in 0..3 {
        assert!(p.search(&query("ko")).await.is_err());
        assert!(p.0.poll().await.is_err());
    }
    assert_eq!(requests(&server).await.len(), first, "Wartezeit");
    store
        .write("scry/ko-secret", &SecretString::new("S-review-5"), None)
        .unwrap();
    let _ = p.search(&query("ko")).await;
    assert!(
        requests(&server).await.len() > first,
        "ein neues API-Secret geht sofort hinaus"
    );
}

// --- Home Assistant: Bereiche nach einem Token ohne Administratorrechte ------------------------

const HA_PLAIN: &str = "ha-review-plain-user-token-4";
const HA_ADMIN: &str = "ha-review-admin-token-4";

/// Zuerst steht ein Token ohne Administratorrechte im Credential Manager: Die Zustände kommen,
/// das Template antwortet 403 (kein Bereich). Dann trägt der Nutzer ein Administrator-Token ein.
/// Erwartet: Die Bereiche kommen mit der nächsten Suche, ohne `AREA_TTL` oder `AREA_RETRY`
/// abzuwarten (bestanden).
#[tokio::test]
async fn home_assistant_an_admin_token_after_a_plain_one_brings_the_areas_at_once() {
    let server = MockServer::start().await;
    let states =
        r#"[{"entity_id":"light.hall","state":"off","attributes":{"friendly_name":"Hall"}}]"#;
    Mock::given(method("GET"))
        .and(path("/api/states"))
        .respond_with(json_body(states))
        .mount(&server)
        .await;
    let admin = format!("Bearer {HA_ADMIN}");
    Mock::given(method("POST"))
        .and(path("/api/template"))
        .and(header("authorization", admin.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_string("light.hall\tHallway\n"))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/template"))
        .respond_with(ResponseTemplate::new(403).set_body_string("403: Forbidden"))
        .mount(&server)
        .await;
    let cfg = config("homeassistant", &server, "token = \"credman:scry/ha\"\n")
        .integrations
        .homeassistant
        .remove(0);
    let (ctx, store) = ctx(&[("scry/ha", HA_PLAIN)]);
    let p = HomeAssistantProvider(HomeAssistant::new(cfg, ctx).unwrap());
    let items = p.search(&query("ha")).await.unwrap();
    assert_eq!(items.len(), 1);
    let subtitle = items[0].subtitle.clone().unwrap_or_default();
    assert!(!subtitle.contains("Hallway"), "{subtitle:?}");
    store
        .write("scry/ha", &SecretString::new(HA_ADMIN), None)
        .unwrap();
    let items = p.search(&query("ha")).await.unwrap();
    let subtitle = items[0].subtitle.clone().unwrap_or_default();
    assert!(
        subtitle.contains("Hallway"),
        "der Bereich mit dem Administrator-Token: {subtitle:?}"
    );
}
