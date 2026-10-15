//! Through the hub: a confirmed problem of a phase 5 system does not vanish when one part of the
//! system fails to answer once (a status page, the firmware status, the client list).
//!
//! The polls are real (wiremock on 127.0.0.1); their results are then replayed to the hub with a
//! paused clock, so the confirmation over two polls is tested as the app runs it.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use scry_core::{ProviderError, async_trait};
use scry_integrations::Ctx;
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use scry_status::{Check, Health, Hub, StatusSource};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Replays recorded poll results, then repeats the last one.
struct Script {
    id: &'static str,
    results: Mutex<VecDeque<Vec<Check>>>,
    last: Mutex<Vec<Check>>,
    polls: AtomicU32,
}

impl Script {
    fn new(id: &'static str, results: Vec<Vec<Check>>) -> Arc<Self> {
        Arc::new(Self {
            id,
            results: Mutex::new(results.into()),
            last: Mutex::new(Vec::new()),
            polls: AtomicU32::new(0),
        })
    }
}

#[async_trait]
impl StatusSource for Script {
    fn id(&self) -> String {
        self.id.to_owned()
    }
    fn name(&self) -> String {
        self.id.to_owned()
    }
    fn interval(&self) -> Duration {
        Duration::from_secs(10)
    }
    async fn poll(&self) -> Result<Vec<Check>, ProviderError> {
        self.polls.fetch_add(1, Ordering::SeqCst);
        let next = self.results.lock().pop_front();
        if let Some(r) = next {
            *self.last.lock() = r;
        }
        Ok(self.last.lock().clone())
    }
}

/// The health of check `id` in the hub after replaying `polls` (two answers with the problem,
/// then the one where a part failed).
fn confirmed_after(polls: Vec<Vec<Check>>, id: &str) -> Option<Health> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .unwrap();
    let n = u32::try_from(polls.len()).unwrap();
    rt.block_on(async {
        let s = Script::new("x.y", polls);
        let hub = Hub::new(tokio::runtime::Handle::current());
        hub.set_sources(vec![s.clone()]);
        for _ in 0..400 {
            if s.polls.load(Ordering::SeqCst) >= n {
                break;
            }
            tokio::time::advance(Duration::from_secs(2)).await;
            tokio::task::yield_now().await;
        }
        for _ in 0..5 {
            tokio::task::yield_now().await;
        }
        let snap = hub.snapshot();
        hub.stop();
        snap.sources[0]
            .checks
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.health)
    })
}

fn net() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

fn ctx(secrets: &[(&str, &str)]) -> Ctx {
    let store = Arc::new(MemoryStore::default());
    for (k, v) in secrets {
        store.write(k, &SecretString::new(*v), None).unwrap();
    }
    Ctx {
        secrets: Secrets::new(store, None),
        german: false,
    }
}

fn json(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
}

async fn get(server: &MockServer, p: &str, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(p.to_owned()))
        .respond_with(response)
        .mount(server)
        .await;
}

#[test]
fn uptime_kuma_a_down_monitor_stays_down_when_its_page_fails_once() {
    let polls = net().block_on(async {
        let server = MockServer::start().await;
        let toml = format!(
            "[[integrations.uptime_kuma]]\nname = \"kuma\"\nurl = \"{}\"\nstatus_pages = [\"homelab\", \"public\"]\ntimeout = \"60s\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .uptime_kuma
            .remove(0);
        let k = scry_integrations::uptime_kuma::UptimeKuma::new(cfg, ctx(&[])).unwrap();
        let page = |id: u32, name: &str| {
            format!(
                r#"{{"config":{{"title":"x"}},"publicGroupList":[{{"name":"g","monitorList":[{{"id":{id},"name":"{name}"}}]}}]}}"#
            )
        };
        let beats = |id: u32, status: u32| {
            format!(
                r#"{{"heartbeatList":{{"{id}":[{{"status":{status},"time":"2026-10-15 10:00:00"}}]}},"uptimeList":{{}}}}"#
            )
        };
        get(&server, "/api/status-page/homelab", json(&page(1, "Immich"))).await;
        get(&server, "/api/status-page/heartbeat/homelab", json(&beats(1, 1))).await;
        get(&server, "/api/status-page/public", json(&page(2, "Gateway"))).await;
        get(&server, "/api/status-page/heartbeat/public", json(&beats(2, 0))).await;
        let down = k.poll().await.unwrap();
        server.reset().await;
        get(&server, "/api/status-page/homelab", json(&page(1, "Immich"))).await;
        get(&server, "/api/status-page/heartbeat/homelab", json(&beats(1, 1))).await;
        get(&server, "/api/status-page/public", ResponseTemplate::new(500)).await;
        let failed = k.poll().await.unwrap();
        vec![down.clone(), down, failed]
    });
    assert_eq!(confirmed_after(polls, "monitor/2"), Some(Health::Down));
}

#[test]
fn opnsense_a_down_gateway_stays_down_when_the_firmware_status_fails() {
    let polls = net().block_on(async {
        let server = MockServer::start().await;
        let toml = format!(
            "[[integrations.opnsense]]\nname = \"fw\"\nurl = \"{}\"\napi_key = \"credman:scry/k\"\napi_secret = \"credman:scry/s\"\ntimeout = \"60s\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .opnsense
            .remove(0);
        let o = scry_integrations::opnsense::Opnsense::new(
            cfg,
            ctx(&[("scry/k", "opn-key-1"), ("scry/s", "opn-secret-2")]),
        )
        .unwrap();
        let gateways = json(r#"{"items":[{"name":"WAN","status":"down"}]}"#);
        get(&server, "/api/routes/gateway/status", gateways.clone()).await;
        get(
            &server,
            "/api/core/firmware/status",
            json(r#"{"status":"none"}"#),
        )
        .await;
        let down = o.poll().await.unwrap();
        server.reset().await;
        get(&server, "/api/routes/gateway/status", gateways).await;
        get(
            &server,
            "/api/core/firmware/status",
            ResponseTemplate::new(500),
        )
        .await;
        let failed = o.poll().await.unwrap();
        vec![down.clone(), down, failed]
    });
    assert_eq!(confirmed_after(polls, "gateway/WAN"), Some(Health::Down));
}

#[test]
fn unifi_an_offline_access_point_stays_down_while_the_clients_fail() {
    let polls = net().block_on(async {
        let server = MockServer::start().await;
        let toml = format!(
            "[[integrations.unifi]]\nname = \"net\"\nurl = \"{}\"\napi_key = \"credman:scry/u\"\ntimeout = \"60s\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .unifi
            .remove(0);
        let u = scry_integrations::unifi::Unifi::new(cfg, ctx(&[("scry/u", "unifi-key-1")]))
            .unwrap();
        let base = "/proxy/network/integration/v1";
        get(
            &server,
            &format!("{base}/sites"),
            json(r#"{"data":[{"id":"s1","internalReference":"default"}]}"#),
        )
        .await;
        get(
            &server,
            &format!("{base}/sites/s1/devices"),
            json(r#"{"data":[{"id":"ap1","name":"AP","state":"OFFLINE","features":["accessPoint"]}]}"#),
        )
        .await;
        get(
            &server,
            &format!("{base}/sites/s1/clients"),
            ResponseTemplate::new(500),
        )
        .await;
        let first = u.poll().await.unwrap();
        let second = u.poll().await.unwrap();
        vec![first.clone(), first, second]
    });
    assert_eq!(confirmed_after(polls, "device/ap1"), Some(Health::Down));
}
