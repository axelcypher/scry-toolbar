//! Read-only entries through the engine: the network, home and services integrations offer no
//! action that changes something, and the engine refuses them without asking the system.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use indexmap::IndexMap;
use scry_core::{Engine, EngineConfig, ExecError, RecordingPlatform, Risk, SearchUpdate};
use scry_integrations::{Ctx, build};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use tokio::sync::mpsc::UnboundedReceiver;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn last(mut rx: UnboundedReceiver<SearchUpdate>) -> SearchUpdate {
    let mut last = None;
    while let Some(u) = rx.recv().await {
        let done = u.done;
        last = Some(u);
        if done {
            break;
        }
    }
    last.expect("at least one update")
}

/// One server answers for all five systems: their paths do not overlap.
async fn homelab() -> MockServer {
    let server = MockServer::start().await;
    let json =
        |body: &str| ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json");
    let get = |p: &str| Mock::given(method("GET")).and(path(p.to_owned()));
    get("/api/states")
        .respond_with(json(
            r#"[{"entity_id":"light.hall","state":"off","attributes":{"friendly_name":"Hall"}},
                {"entity_id":"lock.front_door","state":"locked","attributes":{"friendly_name":"Front door"}}]"#,
        ))
        .mount(&server)
        .await;
    get("/api/routes/gateway/status")
        .respond_with(json(r#"{"items":[]}"#))
        .mount(&server)
        .await;
    get("/api/core/service/search")
        .respond_with(json(
            r#"{"rows":[{"id":"unbound","running":1,"description":"Unbound DNS"}]}"#,
        ))
        .mount(&server)
        .await;
    get("/proxy/network/integration/v1/sites")
        .respond_with(json(
            r#"{"data":[{"id":"s1","internalReference":"default"}]}"#,
        ))
        .mount(&server)
        .await;
    get("/proxy/network/integration/v1/sites/s1/devices")
        .respond_with(json(
            r#"{"data":[{"id":"ap1","name":"AP","state":"ONLINE","features":["accessPoint"]}]}"#,
        ))
        .mount(&server)
        .await;
    get("/proxy/network/integration/v1/sites/s1/clients")
        .respond_with(json(r#"{"data":[]}"#))
        .mount(&server)
        .await;
    get("/v1/sys/health")
        .respond_with(json(
            r#"{"initialized":true,"sealed":false,"standby":false}"#,
        ))
        .mount(&server)
        .await;
    let post = |text: &str| {
        Mock::given(method("POST"))
            .and(path("/webapi/entry.cgi"))
            .and(body_string_contains(text.to_owned()))
    };
    post("method=login")
        .respond_with(json(r#"{"data":{"sid":"sid-0001-abcdef"},"success":true}"#))
        .mount(&server)
        .await;
    post("api=SYNO.FileStation.List&")
        .respond_with(json(
            r#"{"data":{"shares":[{"name":"photo","path":"/photo"}]},"success":true}"#,
        ))
        .mount(&server)
        .await;
    post("api=SYNO.Storage.CGI.Storage&")
        .respond_with(json(r#"{"data":{"volumes":[],"disks":[]},"success":true}"#))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn read_only_entries_offer_and_run_no_changes() {
    let server = homelab().await;
    let url = server.uri();
    let toml = format!(
        r#"
[[integrations.homeassistant]]
name = "home"
url = "{url}"
token = "credman:t"
mode = "read-only"
[[integrations.opnsense]]
name = "fw"
url = "{url}"
api_key = "credman:t"
api_secret = "credman:t"
mode = "read-only"
[[integrations.unifi]]
name = "net"
url = "{url}"
api_key = "credman:t"
mode = "read-only"
[[integrations.synology]]
name = "nas"
url = "{url}"
username = "scry"
password = "credman:t"
mode = "read-only"
[[integrations.vault]]
name = "vault"
url = "{url}"
mode = "read-only"
"#
    );
    let l = scry_config::load_str(&toml);
    let store = Arc::new(MemoryStore::default());
    store
        .write("t", &SecretString::new("test-secret-0001"), None)
        .unwrap();
    let ctx = Ctx {
        secrets: Secrets::new(store, None),
        german: false,
    };
    let built = build(&l.config.integrations, &ctx, None);
    assert!(built.failed.is_empty(), "{:?}", built.failed);
    let engine = Engine::new(
        Arc::new(RecordingPlatform::default()),
        None,
        EngineConfig {
            remote_debounce: Duration::ZERO,
            ..EngineConfig::default()
        },
    );
    engine.set_providers(built.providers, &IndexMap::new());

    // The change each system would otherwise offer for its first result.
    for (keyword, change) in [
        ("ha", "turn_on"),
        ("fw", "service.restart"),
        ("unifi", "device.restart"),
        ("nas", "open"),
        ("vault", "open"),
    ] {
        let u = last(engine.search(&format!("{keyword} "))).await;
        assert!(!u.items.is_empty(), "{keyword}: {:?}", u.providers);
        for r in &u.items {
            for a in &r.item.actions {
                assert_eq!(a.risk, Risk::Safe, "{keyword}: {} {}", r.item.id, a.id);
            }
        }
        if change != "open" {
            let id = &u.items[0].item.id;
            let e = engine.execute(id, change, None, keyword).await.unwrap_err();
            assert!(
                matches!(e, ExecError::UnknownAction(_) | ExecError::ReadOnly { .. }),
                "{keyword}: {e:?}"
            );
        }
    }
    // Nothing that changes a system reached the server.
    for r in server.received_requests().await.unwrap() {
        let p = r.url.path();
        assert!(
            !p.starts_with("/api/services/")
                && !p.contains("/service/restart")
                && !p.ends_with("/actions"),
            "{} {p}",
            r.method
        );
    }
}
