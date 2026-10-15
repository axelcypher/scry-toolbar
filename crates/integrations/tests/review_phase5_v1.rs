// Reviewer-Tests Phase 5 (Network, home and services), Versuch 1.
//
// Übernommen aus `review-tests/phase-5-attempt-1.rs` (Bericht: docs/reviews/phase-5-attempt-1.md).
//
// Geprüfter Stand: `601bd89`. Die Tests, die P5-H1, M1, M2, N1, N2 und N3 belegten (vorher mit
// dem Präfix `befund_`), bestehen nach der Behebung und tragen das Präfix nicht mehr. Angepasst:
// Die Konfigurationen setzen ein großzügiges Zeitlimit (60 s), damit ein ausgelasteter Rechner
// aus einer lokalen Antwort keine Zeitüberschreitung macht. Angepasst nach P5v2-N1 (Abnahme
// Phase 5, Versuch 2): `opnsense_search_keeps_the_last_list_after_a_failed_poll` erwartet
// „stale“ nur noch an den Gateways, die die Statusabfrage nicht lesen konnte.
//
// Kein Test spricht mit einem echten System: alle Server sind wiremock-Instanzen auf 127.0.0.1,
// alle Namen nutzen `example.internal`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use scry_core::{Item, Provider, Query};
use scry_integrations::Ctx;
use scry_integrations::authentik::{Authentik, AuthentikProvider};
use scry_integrations::github::{Github, GithubProvider};
use scry_integrations::homeassistant::{self, HomeAssistant, HomeAssistantProvider};
use scry_integrations::opnsense::{Opnsense, OpnsenseProvider};
use scry_integrations::synology::{Synology, SynologyProvider};
use scry_integrations::unifi::{Unifi, UnifiProvider};
use scry_integrations::uptime_kuma::{UptimeKuma, UptimeKumaProvider};
use scry_integrations::vault::{VaultProvider, VaultServer};
use scry_integrations::{forge, traefik};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use scry_status::{Health, StatusSource};
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

// --- Hilfen -------------------------------------------------------------------------------------

/// Ein Kontext mit den angegebenen Secrets im Speicher (nie der echte Credential Manager).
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

fn query(keyword: &str) -> Query {
    Query {
        raw: format!("{keyword} "),
        text: String::new(),
        keyword: Some(keyword.into()),
        generation: 1,
    }
}

fn json(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
}

fn stale(items: &[Item]) -> bool {
    items
        .iter()
        .all(|i| i.badges.iter().any(|b| b.text == "stale"))
}

fn count(reqs: &[Request], p: &str) -> usize {
    reqs.iter().filter(|r| r.url.path() == p).count()
}

const HA_STATES: &str = r#"[
    {"entity_id":"light.hall","state":"off","attributes":{"friendly_name":"Hall"}},
    {"entity_id":"switch.rack","state":"on","attributes":{"friendly_name":"Rack"}}
]"#;

async fn home_assistant() -> (MockServer, HomeAssistantProvider) {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.homeassistant]]\nname = \"home\"\nurl = \"{}\"\ntoken = \"credman:scry/ha\"\ntimeout = \"60s\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .homeassistant
        .remove(0);
    let ctx = ctx(&[("scry/ha", "ha-review-token-0001")]);
    (
        server,
        HomeAssistantProvider(HomeAssistant::new(cfg, ctx).unwrap()),
    )
}

const OPN_GATEWAYS: &str = r#"{"items":[{"name":"WAN_DHCP","address":"203.0.113.1","status":"down","status_translated":"Offline"}]}"#;
const OPN_SERVICES: &str = r#"{"rows":[{"id":"unbound","running":1,"description":"Unbound DNS"}]}"#;

async fn opnsense() -> (MockServer, OpnsenseProvider) {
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
    let ctx = ctx(&[
        ("scry/k", "opn-review-key-1"),
        ("scry/s", "opn-review-secret-2"),
    ]);
    (server, OpnsenseProvider(Opnsense::new(cfg, ctx).unwrap()))
}

async fn mock_opnsense_lists(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/api/interfaces/overview/interfacesInfo"))
        .respond_with(json(r#"{"rows":[]}"#))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/routes/gateway/status"))
        .respond_with(json(OPN_GATEWAYS))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/core/service/search"))
        .respond_with(json(OPN_SERVICES))
        .mount(server)
        .await;
}

async fn unifi() -> (MockServer, UnifiProvider) {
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
    let ctx = ctx(&[("scry/u", "unifi-review-key-1")]);
    (server, UnifiProvider(Unifi::new(cfg, ctx).unwrap()))
}

async fn mock_unifi(server: &MockServer) {
    let base = "/proxy/network/integration/v1";
    Mock::given(method("GET"))
        .and(path(format!("{base}/sites")))
        .respond_with(json(
            r#"{"data":[{"id":"s1","internalReference":"default"}]}"#,
        ))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{base}/sites/s1/devices")))
        .respond_with(json(
            r#"{"data":[{"id":"ap1","name":"AP","state":"OFFLINE","features":["accessPoint"]}]}"#,
        ))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{base}/sites/s1/clients")))
        .respond_with(json(r#"{"data":[]}"#))
        .mount(server)
        .await;
}

const NAS_PASSWORD: &str = "nas-review-password-1";
const NAS_SID: &str = "sid-review-0123456789";

async fn synology() -> (MockServer, SynologyProvider) {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.synology]]\nname = \"nas\"\nurl = \"{}\"\nusername = \"scry\"\npassword = \"credman:scry/nas\"\ntimeout = \"60s\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .synology
        .remove(0);
    let ctx = ctx(&[("scry/nas", NAS_PASSWORD)]);
    (server, SynologyProvider(Synology::new(cfg, ctx).unwrap()))
}

async fn mock_synology(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/webapi/entry.cgi"))
        .and(body_string_contains("method=login"))
        .respond_with(json(&format!(
            r#"{{"data":{{"sid":"{NAS_SID}"}},"success":true}}"#
        )))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/webapi/entry.cgi"))
        .and(body_string_contains("api=SYNO.FileStation.List&"))
        .respond_with(json(
            r#"{"data":{"shares":[{"name":"photo","path":"/photo"}]},"success":true}"#,
        ))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/webapi/entry.cgi"))
        .and(body_string_contains("api=SYNO.Storage.CGI.Storage&"))
        .respond_with(json(
            r#"{"data":{"volumes":[{"id":"volume_1","vol_path":"/volume1","status":"crashed"}],"disks":[]},"success":true}"#,
        ))
        .mount(server)
        .await;
}

fn logins(reqs: &[Request]) -> usize {
    reqs.iter()
        .filter(|r| String::from_utf8_lossy(&r.body).contains("method=login"))
        .count()
}

// --- Befunde --------------------------------------------------------------------------------------

/// P5-M1: Nach einer fehlgeschlagenen Statusabfrage soll die Suche die letzte Liste mit „stale“
/// zeigen (Zusage in docs/integrations.md, „Status overview“, und Nacharbeit P4-N3). Home
/// Assistant leert den Cache in `poll` (`homeassistant.rs:961`), die Suche scheitert danach.
#[tokio::test]
async fn home_assistant_search_keeps_the_last_list_after_a_failed_poll() {
    let (server, p) = home_assistant().await;
    Mock::given(method("GET"))
        .and(path("/api/states"))
        .respond_with(json(HA_STATES))
        .mount(&server)
        .await;
    assert_eq!(p.search(&query("ha")).await.unwrap().len(), 2);
    server.reset().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    assert!(p.0.poll().await.is_err());
    let items = p
        .search(&query("ha"))
        .await
        .expect("die letzte Liste nach einer fehlgeschlagenen Statusabfrage");
    assert_eq!(items.len(), 2);
    assert!(stale(&items), "mit „stale“ markiert");
}

/// P5-M1: dasselbe für OPNsense (`opnsense.rs:634`).
///
/// Angepasst nach P5v2-N1 (Abnahme Phase 5, Versuch 2): Die Statusabfrage liest nur die
/// Gateways neu; nur sie tragen danach „stale“, die Dienste aus der aktuellen Liste nicht.
#[tokio::test]
async fn opnsense_search_keeps_the_last_list_after_a_failed_poll() {
    let (server, p) = opnsense().await;
    mock_opnsense_lists(&server).await;
    assert_eq!(p.search(&query("fw")).await.unwrap().len(), 2);
    server.reset().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    assert!(p.0.poll().await.is_err());
    let items = p
        .search(&query("fw"))
        .await
        .expect("die letzte Liste nach einer fehlgeschlagenen Statusabfrage");
    assert_eq!(items.len(), 2);
    let (gateways, rest): (Vec<Item>, Vec<Item>) = items
        .into_iter()
        .partition(|i| i.id.starts_with("gateway/"));
    assert!(!gateways.is_empty() && stale(&gateways), "{gateways:#?}");
    assert!(
        rest.iter()
            .all(|i| i.badges.iter().all(|b| b.text != "stale")),
        "{rest:#?}"
    );
}

/// P5-M1: dasselbe für UniFi (`unifi.rs:534`).
#[tokio::test]
async fn unifi_search_keeps_the_last_list_after_a_failed_poll() {
    let (server, p) = unifi().await;
    mock_unifi(&server).await;
    assert_eq!(p.search(&query("unifi")).await.unwrap().len(), 1);
    server.reset().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    assert!(p.0.poll().await.is_err());
    let items = p
        .search(&query("unifi"))
        .await
        .expect("die letzte Liste nach einer fehlgeschlagenen Statusabfrage");
    assert!(stale(&items));
}

/// P5-M1: dasselbe für Synology (`synology.rs:758`).
#[tokio::test]
async fn synology_search_keeps_the_last_list_after_a_failed_poll() {
    let (server, p) = synology().await;
    mock_synology(&server).await;
    assert_eq!(p.search(&query("nas")).await.unwrap().len(), 2);
    server.reset().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(502))
        .mount(&server)
        .await;
    assert!(p.0.poll().await.is_err());
    let items = p
        .search(&query("nas"))
        .await
        .expect("die letzte Liste nach einer fehlgeschlagenen Statusabfrage");
    assert!(stale(&items));
}

/// P5-M1: Statusabfragen fragen einmal, ohne Wiederholung (docs/integrations.md: „A poll asks
/// the system once, without retries“). Home Assistant und OPNsense nutzen für `poll` den
/// wiederholenden Client (`common::http`).
#[tokio::test]
async fn home_assistant_and_opnsense_polls_ask_once() {
    let (ha_server, ha) = home_assistant().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&ha_server)
        .await;
    assert!(ha.0.poll().await.is_err());
    let ha_requests = count(&ha_server.received_requests().await.unwrap(), "/api/states");

    let (opn_server, opn) = opnsense().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&opn_server)
        .await;
    assert!(opn.0.poll().await.is_err());
    let opn_requests = count(
        &opn_server.received_requests().await.unwrap(),
        "/api/routes/gateway/status",
    );
    assert_eq!(
        (ha_requests, opn_requests),
        (1, 1),
        "eine Anfrage je Statusabfrage"
    );
}

/// P5-H1: Ein abgelehntes DSM-Passwort (Fehler 400) wird bei jeder Suche erneut versucht. DSM
/// sperrt die Adresse nach wenigen Fehlversuchen („Auto Block“), dann auch für den Browser des
/// Nutzers. Erwartet: nach einer Ablehnung höchstens ein weiterer Versuch in kurzer Zeit.
#[tokio::test]
async fn synology_a_rejected_password_is_not_tried_on_every_search() {
    let (server, p) = synology().await;
    Mock::given(method("POST"))
        .and(path("/webapi/entry.cgi"))
        .respond_with(json(r#"{"error":{"code":400},"success":false}"#))
        .mount(&server)
        .await;
    for _ in 0..6 {
        let e = p.search(&query("nas")).await.unwrap_err();
        assert!(!e.message.contains(NAS_PASSWORD));
    }
    let n = logins(&server.received_requests().await.unwrap());
    assert!(
        n <= 2,
        "{n} Anmeldeversuche mit einem abgelehnten Passwort in sechs Suchen"
    );
}

/// P5-M2: Ein Teil, der einmal nicht antwortet, behält seine letzte Antwort, damit bestätigte
/// Störungen nicht verschwinden (docs/integrations.md, „Status overview“; Nacharbeit P4v2-M1).
/// authentik verliert die Prüfungen der Outposts, sobald die Outpost-Liste einmal fehlschlägt.
#[tokio::test]
async fn authentik_outpost_problems_stay_when_the_list_fails_once() {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.authentik]]\nname = \"sso\"\nurl = \"{}\"\ntoken = \"credman:scry/ak\"\ntimeout = \"60s\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .authentik
        .remove(0);
    let p = AuthentikProvider(
        Authentik::new(cfg, ctx(&[("scry/ak", "ak-review-token-0001")])).unwrap(),
    );
    let apps = r#"{"pagination":{"next":0},"results":[{"name":"Immich","slug":"immich","launch_url":"https://photos.example.internal"}]}"#;
    let outposts = r#"{"pagination":{"next":0},"results":[{"pk":"aaaaaaaa-0000-4000-8000-000000000009","name":"ldap-outpost","type":"ldap","providers":[2],"providers_obj":[{"pk":2,"name":"ldap"}]}]}"#;
    let mount = |outposts: ResponseTemplate| {
        let server = &server;
        async move {
            Mock::given(method("GET"))
                .and(path("/api/v3/core/applications/"))
                .respond_with(json(apps))
                .mount(server)
                .await;
            Mock::given(method("GET"))
                .and(path("/api/v3/outposts/instances/"))
                .respond_with(outposts)
                .mount(server)
                .await;
            Mock::given(method("GET"))
                .and(path(
                    "/api/v3/outposts/instances/aaaaaaaa-0000-4000-8000-000000000009/health/",
                ))
                .respond_with(json("[]"))
                .mount(server)
                .await;
        }
    };
    mount(json(outposts)).await;
    let first = p.0.poll().await.unwrap();
    let id = "outpost/aaaaaaaa-0000-4000-8000-000000000009";
    assert_eq!(
        first.iter().find(|c| c.id == id).map(|c| c.health),
        Some(Health::Down),
        "{first:#?}"
    );
    server.reset().await;
    mount(ResponseTemplate::new(500)).await;
    let second = p.0.poll().await.unwrap();
    assert!(
        second.iter().any(|c| c.id == "list/outposts"),
        "die Liste ist als nicht lesbar gemeldet"
    );
    assert!(
        second.iter().any(|c| c.id == id),
        "die bestätigte Störung des Outposts bleibt: {second:#?}"
    );
}

/// P5-M2: dasselbe für Uptime Kuma: die Monitore einer Statusseite, die einmal nicht antwortet,
/// verschwinden mit ihren Störungen.
#[tokio::test]
async fn uptime_kuma_monitors_stay_when_their_page_fails_once() {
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
    let p = UptimeKumaProvider(UptimeKuma::new(cfg, ctx(&[])).unwrap());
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
    let mount = |public_ok: bool| {
        let server = &server;
        let (page1, beats1, page2, beats2) = (
            page(1, "Immich"),
            beats(1, 1),
            page(2, "Gateway"),
            beats(2, 0),
        );
        async move {
            Mock::given(method("GET"))
                .and(path("/api/status-page/homelab"))
                .respond_with(json(&page1))
                .mount(server)
                .await;
            Mock::given(method("GET"))
                .and(path("/api/status-page/heartbeat/homelab"))
                .respond_with(json(&beats1))
                .mount(server)
                .await;
            let (p2, b2) = if public_ok {
                (json(&page2), json(&beats2))
            } else {
                (ResponseTemplate::new(500), ResponseTemplate::new(500))
            };
            Mock::given(method("GET"))
                .and(path("/api/status-page/public"))
                .respond_with(p2)
                .mount(server)
                .await;
            Mock::given(method("GET"))
                .and(path("/api/status-page/heartbeat/public"))
                .respond_with(b2)
                .mount(server)
                .await;
        }
    };
    mount(true).await;
    let first = p.0.poll().await.unwrap();
    assert_eq!(
        first.iter().find(|c| c.id == "monitor/2").map(|c| c.health),
        Some(Health::Down)
    );
    server.reset().await;
    mount(false).await;
    let second = p.0.poll().await.unwrap();
    assert!(second.iter().any(|c| c.id == "page/public"));
    assert!(
        second.iter().any(|c| c.id == "monitor/2"),
        "die bestätigte Störung bleibt: {second:#?}"
    );
}

/// P5-M2: OPNsense: ein Fehler des Firmware-Status (außer fehlender Berechtigung) lässt die ganze
/// Abfrage scheitern, auch die Gateway-Prüfungen (`opnsense.rs:664`).
#[tokio::test]
async fn opnsense_gateways_stay_when_the_firmware_status_fails() {
    let (server, p) = opnsense().await;
    mock_opnsense_lists(&server).await;
    Mock::given(method("GET"))
        .and(path("/api/core/firmware/status"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let checks =
        p.0.poll()
            .await
            .expect("die Gateways auch ohne Firmware-Status");
    assert_eq!(
        checks
            .iter()
            .find(|c| c.id == "gateway/WAN_DHCP")
            .map(|c| c.health),
        Some(Health::Down)
    );
}

/// P5-N1: Ein `binary_sensor` der Klasse `door`/`garage_door`/`window`/`opening` ist bei `off`
/// geschlossen, also in Ordnung. `entity_health` meldet ihn als „down“.
#[test]
fn home_assistant_a_closed_door_is_not_down() {
    let ctx = ctx(&[]);
    for class in ["door", "garage_door", "window", "opening", "motion"] {
        let mut attributes = serde_json::Map::new();
        attributes.insert("device_class".into(), class.into());
        let e = homeassistant::Entity {
            entity_id: "binary_sensor.garage".into(),
            state: "off".into(),
            attributes,
        };
        assert_eq!(
            homeassistant::entity_health(&e, &ctx).0,
            Health::Ok,
            "{class}"
        );
    }
}

/// P5-N2: Ein in Klammern verneinter Host (`!(Host(…))`) liefert trotzdem eine Adresse.
#[test]
fn traefik_a_negated_group_gives_no_address() {
    assert!(
        traefik::rule_hosts("!(Host(`old.example.internal`))").is_empty(),
        "{:?}",
        traefik::rule_hosts("!(Host(`old.example.internal`))")
    );
}

/// P5-N3: GitHubs sekundäre Ratenbegrenzung kommt laut Doku auch als 403 ohne `Retry-After` und
/// ohne `x-ratelimit-remaining: 0` („otherwise, wait for at least one minute“). Scry hält das
/// für fehlende Rechte und fragt bei der nächsten Suche sofort wieder.
#[tokio::test]
async fn github_secondary_limit_without_headers_pauses() {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.github]]\nname = \"gh\"\nurl = \"{}/api/v3\"\ntoken = \"credman:scry/gh\"\ntimeout = \"60s\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .github
        .remove(0);
    let p = GithubProvider(Github::new(cfg, ctx(&[("scry/gh", "ghp_review0123456789")])).unwrap());
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"message":"You have exceeded a secondary rate limit. Please wait a few minutes before you try again."}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    assert!(p.search(&query("ghub")).await.is_err());
    assert!(p.search(&query("ghub")).await.is_err());
    let n = server.received_requests().await.unwrap().len();
    assert_eq!(n, 1, "nach der Begrenzung keine weitere Anfrage");
}

// --- Absicherungen (bestehen) ---------------------------------------------------------------------

/// Adressen aus Antworten: nur http(s), ohne Benutzer und Passwort.
#[test]
fn addresses_from_answers_are_web_addresses_without_credentials() {
    assert_eq!(
        forge::web_address("https://user:pw@git.example.internal/a/b", true).as_deref(),
        Some("https://git.example.internal/a/b")
    );
    for bad in [
        "javascript:alert(1)",
        "file:///C:/Windows/win.ini",
        "blank://blank",
        "ftp://git.example.internal/x",
        "https://",
    ] {
        assert_eq!(forge::web_address(bad, false), None, "{bad}");
    }
    assert_eq!(
        forge::ssh_address("git@git.example.internal:-oProxyCommand=x"),
        None
    );
    assert_eq!(forge::ssh_address("-oProxyCommand=x@h:p"), None);
}

/// Synology: Passwort und Sitzungs-ID stehen nie in einer Adresse, die Sitzung wird
/// wiederverwendet.
#[tokio::test]
async fn synology_credentials_never_appear_in_addresses() {
    let (server, p) = synology().await;
    mock_synology(&server).await;
    p.search(&query("nas")).await.unwrap();
    p.0.poll().await.unwrap();
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(logins(&reqs), 1, "eine Anmeldung für Suche und Status");
    for r in &reqs {
        let url = r.url.to_string();
        assert!(
            !url.contains(NAS_PASSWORD) && !url.contains(NAS_SID) && r.url.query().is_none(),
            "{url}"
        );
        assert_eq!(r.method.as_str(), "POST");
    }
}

/// Vault hinter einem Proxy, der die Abfrageparameter verwirft: 503 heißt versiegelt.
#[tokio::test]
async fn vault_sealed_by_status_code_alone() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/sys/health"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let toml = format!(
        "[[integrations.vault]]\nname = \"main\"\nurl = \"{}\"\ntimeout = \"60s\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .vault
        .remove(0);
    let p = VaultProvider(VaultServer::new(cfg, ctx(&[])).unwrap());
    let checks = p.0.poll().await.unwrap();
    assert_eq!(checks[0].health, Health::Down);
    // Ohne Wiederholung: der Status fragt genau einmal.
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

/// Traefik: Hosts nur aus einfachen `Host`-Regeln, auch neben anderen Bedingungen.
#[test]
fn traefik_hosts_from_plain_rules() {
    assert_eq!(
        traefik::rule_hosts("Host(`app.example.internal`) && PathPrefix(`/api`)"),
        ["app.example.internal"]
    );
    assert!(traefik::rule_hosts("HostRegexp(`{sub:[a-z]+}.example.internal`)").is_empty());
    assert!(traefik::rule_hosts("Host(`*.example.internal`)").is_empty());
    assert!(traefik::rule_hosts("!Host(`old.example.internal`)").is_empty());
}
