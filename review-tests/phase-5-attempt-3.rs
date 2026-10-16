// Reviewer-Tests Phase 5 (Network, home and services), Versuch 3 (Nachtrag).
//
// Gehört nach `crates/integrations/tests/review_phase5_v3.rs` (nur Abhängigkeiten von
// `scry-integrations`). Geprüfter Stand: `c17f14d` (Nacharbeiten `bb87c80`, `e859e29`,
// `20d2223`). Bericht: docs/reviews/phase-5-attempt-3.md.
//
// Tests mit dem Präfix `befund_` belegen einen offenen Befund und schlagen auf dem geprüften
// Stand erwartungsgemäß fehl. Die übrigen sichern die Behebung von P5v2-M2 auf Wegen ab, die
// die Unit-Tests nicht gehen: Aktionen während der Wartezeit, ein neues Secret bei OPNsense und
// UniFi, gleichzeitige Suchen und Abfragen über mehrere Versuche, GitHubs 403 „login attempts“.
//
// Kein Test spricht mit einem echten System: alle Server sind wiremock-Instanzen auf 127.0.0.1,
// alle Namen nutzen `example.internal`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use futures::future::join_all;
use scry_core::{Provider, ProviderErrorKind, Query};
use scry_integrations::Ctx;
use scry_integrations::gitea::{Gitea, GiteaProvider};
use scry_integrations::github::{Github, GithubProvider};
use scry_integrations::homeassistant::{HomeAssistant, HomeAssistantProvider};
use scry_integrations::opnsense::{Opnsense, OpnsenseProvider};
use scry_integrations::proxmox::{Proxmox, ProxmoxProvider};
use scry_integrations::traefik::{Traefik, TraefikProvider};
use scry_integrations::unifi::{Unifi, UnifiProvider};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use scry_status::StatusSource;
use serde_json::json;
use wiremock::matchers::{any, header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

// --- Hilfen -------------------------------------------------------------------------------------

/// Ein Kontext mit den angegebenen Secrets im Speicher (nie der echte Credential Manager); der
/// Speicher bleibt erreichbar, damit ein Test ein Secret ändern kann.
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

// --- OPNsense: keine Aktion mit einem abgelehnten Schlüssel ---------------------------------------

const OPN_SERVICES: &str = r#"{"total":1,"rowCount":1,"current":1,"rows":[
    {"id":"unbound","locked":0,"running":1,"description":"Unbound DNS","name":"unbound"}
]}"#;

/// P5v2-M2 auf dem Weg der Aktionen: OPNsense lehnt den Schlüssel ab (401), nachdem die Suche
/// ihn angenommen hatte. Während der Wartezeit zeigt die Suche die letzte Liste, Abfragen und
/// ein Neustart des Dienstes senden nichts. Ein neues Secret im Credential Manager geht sofort
/// hinaus (bestanden).
#[tokio::test]
async fn opnsense_a_rejected_key_sends_no_restart_and_a_new_secret_goes_out_at_once() {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.opnsense]]\nname = \"fw\"\nurl = \"{}\"\napi_key = \"credman:scry/opn-key\"\napi_secret = \"credman:scry/opn-secret\"\ntimeout = \"60s\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .opnsense
        .remove(0);
    let (ctx, store) = ctx(&[
        ("scry/opn-key", "opn-review-key-3"),
        ("scry/opn-secret", "opn-review-secret-3"),
    ]);
    let p = OpnsenseProvider(Opnsense::new(cfg, ctx).unwrap());
    Mock::given(method("GET"))
        .and(path("/api/core/service/search"))
        .respond_with(json_body(OPN_SERVICES))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/routes/gateway/status"))
        .respond_with(json_body(r#"{"items":[],"status":"ok"}"#))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/interfaces/overview/interfacesInfo"))
        .respond_with(json_body(r#"{"rows":[]}"#))
        .mount(&server)
        .await;
    let items = p.search(&query("fw")).await.unwrap();
    assert!(
        items.iter().any(|i| i.id == "service/unbound"),
        "{items:#?}"
    );
    // Der Schlüssel wird widerrufen.
    server.reset().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(401).set_body_string("Authentication Failed"))
        .mount(&server)
        .await;
    later(Duration::from_secs(31)).await;
    let e = p.0.poll().await.unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
    let after_poll = requests(&server).await.len();
    assert!(after_poll >= 1);
    for _ in 0..3 {
        // Die Suche zeigt die letzte Liste oder den gemerkten Fehler, ohne zu fragen.
        let _ = p.search(&query("fw")).await;
        assert!(p.0.poll().await.is_err());
        let e = p
            .execute(
                "service/unbound",
                "service.restart",
                &json!({"id": "unbound"}),
            )
            .await
            .unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
    }
    let reqs = requests(&server).await;
    assert_eq!(reqs.len(), after_poll, "nichts mehr während der Wartezeit");
    assert!(
        reqs.iter().all(|r| r.method.as_str() == "GET"),
        "kein Neustart mit dem abgelehnten Schlüssel"
    );
    // Ein neues Secret geht sofort hinaus.
    store
        .write(
            "scry/opn-secret",
            &SecretString::new("opn-review-secret-4"),
            None,
        )
        .unwrap();
    assert!(p.0.poll().await.is_err());
    assert!(
        requests(&server).await.len() > after_poll,
        "das neue Secret"
    );
}

// --- UniFi: dasselbe für den API-Schlüssel ------------------------------------------------------

const UNIFI_SITE: &str = "site-review-0003";

/// P5v2-M2 für UniFi: ein widerrufener API-Schlüssel geht während der Wartezeit weder mit der
/// Suche noch mit der Abfrage noch mit einem Neustart eines Geräts hinaus; ein neuer Schlüssel
/// sofort (bestanden).
#[tokio::test]
async fn unifi_a_rejected_key_sends_no_restart_and_a_new_key_goes_out_at_once() {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.unifi]]\nname = \"net\"\nurl = \"{}\"\napi_key = \"credman:scry/unifi\"\ntimeout = \"60s\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .unifi
        .remove(0);
    let (ctx, store) = ctx(&[("scry/unifi", "unifi-review-key-3")]);
    let p = UnifiProvider(Unifi::new(cfg, ctx).unwrap());
    let base = "/proxy/network/integration/v1/sites";
    Mock::given(method("GET"))
        .and(path(base))
        .respond_with(json_body(&format!(
            r#"{{"offset":0,"limit":200,"count":1,"totalCount":1,"data":[{{"id":"{UNIFI_SITE}","internalReference":"default","name":"Default"}}]}}"#
        )))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{base}/{UNIFI_SITE}/devices")))
        .respond_with(json_body(
            r#"{"offset":0,"limit":200,"count":1,"totalCount":1,"data":[
                {"id":"dev-ap","name":"AP Hall","model":"U6 Pro","macAddress":"00:00:5e:00:53:21","ipAddress":"192.0.2.21","state":"ONLINE","features":["accessPoint"]}
            ]}"#,
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{base}/{UNIFI_SITE}/clients")))
        .respond_with(json_body(
            r#"{"offset":0,"limit":200,"count":0,"totalCount":0,"data":[]}"#,
        ))
        .mount(&server)
        .await;
    let items = p.search(&query("net")).await.unwrap();
    assert!(items.iter().any(|i| i.id == "device/dev-ap"), "{items:#?}");
    server.reset().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(401).set_body_string("Unauthorized"))
        .mount(&server)
        .await;
    later(Duration::from_secs(31)).await;
    assert!(p.0.poll().await.is_err());
    let after_poll = requests(&server).await.len();
    assert!(after_poll >= 1);
    for _ in 0..3 {
        let _ = p.search(&query("net")).await;
        assert!(p.0.poll().await.is_err());
        let e = p
            .execute("device/dev-ap", "device.restart", &json!({"id": "dev-ap"}))
            .await
            .unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
    }
    let reqs = requests(&server).await;
    assert_eq!(reqs.len(), after_poll, "nichts mehr während der Wartezeit");
    assert!(
        reqs.iter().all(|r| r.method.as_str() == "GET"),
        "kein Neustart"
    );
    store
        .write("scry/unifi", &SecretString::new("unifi-review-key-4"), None)
        .unwrap();
    assert!(p.0.poll().await.is_err());
    assert!(
        requests(&server).await.len() > after_poll,
        "der neue Schlüssel"
    );
}

// --- Traefik: gleichzeitige Suchen und Abfragen über mehrere Versuche -----------------------------

/// P5v2-N1 (gleichzeitige Versuche): sechs Suchen und zwei Abfragen gleichzeitig, das Passwort
/// abgelehnt. Jeder Versuch sendet die zwei Listen einmal; die Wartezeit verdoppelt sich je
/// Versuch einmal (1 min, dann 2 min), nicht je abgelehnter Anfrage (bestanden).
#[tokio::test]
async fn traefik_concurrent_searches_and_polls_double_the_wait_once_per_attempt() {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.traefik]]\nname = \"edge\"\nurl = \"{}\"\ntimeout = \"60s\"\nusername = \"admin\"\npassword = \"credman:scry/traefik\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .traefik
        .remove(0);
    let (ctx, _store) = ctx(&[("scry/traefik", "traefik-review-pw-3")]);
    let p = Arc::new(TraefikProvider(Traefik::new(cfg, ctx).unwrap()));
    Mock::given(any())
        .respond_with(ResponseTemplate::new(401).set_body_string("401 Unauthorized"))
        .mount(&server)
        .await;
    let round = || {
        let p = p.clone();
        async move {
            let q = query("traefik");
            let searches = join_all((0..6).map(|_| p.search(&q)));
            let polls = join_all((0..2).map(|_| p.0.poll()));
            let (s, c) = tokio::join!(searches, polls);
            assert!(s.iter().all(Result::is_err) && c.iter().all(Result::is_err));
        }
    };
    let mut counts = Vec::new();
    round().await;
    counts.push(requests(&server).await.len());
    // Nach 61 s: zweiter Versuch, Wartezeit jetzt 2 min.
    later(Duration::from_secs(61)).await;
    round().await;
    counts.push(requests(&server).await.len());
    // 61 s später: noch in der Wartezeit von 2 min.
    later(Duration::from_secs(61)).await;
    round().await;
    counts.push(requests(&server).await.len());
    // Weitere 61 s (122 s nach dem zweiten Versuch): dritter Versuch.
    later(Duration::from_secs(61)).await;
    round().await;
    counts.push(requests(&server).await.len());
    assert_eq!(
        counts,
        [2, 4, 4, 6],
        "Anfragen nach jedem Durchgang (Router und Dienste je Versuch)"
    );
}

// --- GitHub: 403 „login attempts“ ---------------------------------------------------------------

/// Der zweite Fall, den `github.rs` als Ablehnung zählt: das „failed login limit“ mit 403
/// „Maximum number of login attempts exceeded“. In den Unit-Tests fehlt er (bestanden).
#[tokio::test]
async fn github_the_failed_login_limit_waits_like_a_rejected_token() {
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
    let (ctx, _store) = ctx(&[("scry/gh", "github_pat_review_0003")]);
    let p = GithubProvider(Github::new(cfg, ctx).unwrap());
    Mock::given(any())
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"message":"Maximum number of login attempts exceeded. Please try again later.","documentation_url":"https://docs.github.com/rest"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    for _ in 0..6 {
        let e = p.search(&query("ghub")).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
        assert!(p.0.poll().await.is_err());
    }
    let e = p.search(&query("ghub")).await.unwrap_err();
    assert!(e.message.contains("as soon as the token changes"), "{e}");
    let n = requests(&server).await.len();
    assert_eq!(n, 1, "{n} Anfragen trotz Sperre durch GitHub");
}

// --- Gitea: mehrere Besitzer in einem Versuch ---------------------------------------------------

/// Bei Gitea mit mehreren Besitzern fragt ein Versuch alle Besitzer gleichzeitig; das ist eine
/// Anfrage je Besitzer, danach nichts mehr während der Wartezeit (bestanden; die Zahl je
/// Versuch ist im Bericht vermerkt).
#[tokio::test]
async fn gitea_one_attempt_asks_each_owner_once_then_nothing() {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.gitea]]\nname = \"home\"\nurl = \"{}\"\ntoken = \"credman:scry/gitea\"\ntimeout = \"60s\"\nowners = [\"alpha\", \"beta\", \"gamma\", \"delta\"]\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .gitea
        .remove(0);
    let (ctx, _store) = ctx(&[("scry/gitea", "gitea-review-token-3")]);
    let p = GiteaProvider(Gitea::new(cfg, ctx).unwrap());
    Mock::given(any())
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_raw(r#"{"message":"user does not exist"}"#, "application/json"),
        )
        .mount(&server)
        .await;
    assert!(p.search(&query("gitea")).await.is_err());
    let first = requests(&server).await.len();
    for _ in 0..5 {
        assert!(p.search(&query("gitea")).await.is_err());
        assert!(p.0.poll().await.is_err());
    }
    assert_eq!(requests(&server).await.len(), first);
    assert_eq!(
        first, 4,
        "{first} Anfragen in einem Versuch (vier Besitzer)"
    );
}

// --- Home Assistant: neues Token nach einer Ablehnung ---------------------------------------------

const HA_OLD: &str = "ha-review-token-old-3";
const HA_NEW: &str = "ha-review-token-new-3";

/// Neu (P5v3-N1): Das Token wird abgelehnt, der Nutzer trägt im Credential Manager ein neues
/// (eines Administrators) ein. Die Entitäten kommen sofort wieder, die Bereiche nicht: Während
/// der Wartezeit hat `areas()` den gemerkten Fehler von `token()` als Lesefehler genommen und
/// `areas_failed` gesetzt (`homeassistant.rs:725-741`), also fragt das Template mit dem neuen
/// Token erst nach `AREA_RETRY` (5 min).
#[tokio::test]
async fn befund_home_assistant_areas_come_back_at_once_with_a_new_token() {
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
    let (ctx, store) = ctx(&[("scry/ha", HA_OLD)]);
    let p = HomeAssistantProvider(HomeAssistant::new(cfg, ctx).unwrap());
    let new_bearer = format!("Bearer {HA_NEW}");
    Mock::given(method("GET"))
        .and(path("/api/states"))
        .and(header("authorization", new_bearer.as_str()))
        .respond_with(json_body(
            r#"[{"entity_id":"light.hall","state":"off","attributes":{"friendly_name":"Hall"}}]"#,
        ))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/template"))
        .and(header("authorization", new_bearer.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_string("light.hall\tHallway\n"))
        .mount(&server)
        .await;
    // Alles andere (das alte Token): 401.
    Mock::given(any())
        .respond_with(ResponseTemplate::new(401).set_body_string("401: Unauthorized"))
        .mount(&server)
        .await;
    let e = p.search(&query("ha")).await.unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
    // Während der Wartezeit: der gemerkte Fehler.
    assert!(p.search(&query("ha")).await.is_err());
    store
        .write("scry/ha", &SecretString::new(HA_NEW), None)
        .unwrap();
    let items = p.search(&query("ha")).await.unwrap();
    assert_eq!(items.len(), 1, "die Entitäten sofort mit dem neuen Token");
    let subtitle = items[0].subtitle.clone().unwrap_or_default();
    assert!(
        subtitle.contains("Hallway"),
        "der Bereich mit dem neuen Token: {subtitle:?}"
    );
}

// --- Phase 4: Module ohne `SignInGuard` ---------------------------------------------------------

/// Neu (P5v3-M1, betrifft die Module aus Phase 4): Proxmox VE sendet ein abgelehntes API-Token
/// bei jeder Suche erneut, wie vor der Behebung von P5v2-M2 GitHub und Traefik. Vor der
/// Weboberfläche von Proxmox steht oft fail2ban (das Proxmox-Wiki beschreibt es selbst).
/// Ebenso PBS, Komodo, Kubernetes und Argo CD.
#[tokio::test]
async fn befund_proxmox_a_rejected_token_is_not_sent_on_every_search() {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.proxmox]]\nname = \"lab\"\nurl = \"{}\"\ntoken_id = \"scry@pve!launcher\"\ntoken_secret = \"credman:scry/px\"\ntimeout = \"60s\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .proxmox
        .remove(0);
    let (ctx, _store) = ctx(&[("scry/px", "00000000-0000-4000-8000-000000000003")]);
    let p = ProxmoxProvider(Proxmox::new(cfg, ctx).unwrap());
    Mock::given(any())
        .respond_with(ResponseTemplate::new(401).set_body_string("invalid token value!"))
        .mount(&server)
        .await;
    for _ in 0..6 {
        assert!(p.search(&query("pve")).await.is_err());
    }
    let n = requests(&server).await.len();
    assert!(
        n <= 2,
        "{n} Anfragen mit einem abgelehnten Token in sechs Suchen"
    );
}
