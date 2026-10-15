// Reviewer-Tests Phase 5 (Network, home and services), Versuch 2.
//
// Übernommen aus review-tests/phase-5-attempt-2.rs (Abnahme Phase 5, Versuch 2; Bericht:
// docs/reviews/phase-5-attempt-2.md). Geprüfter Stand: `898d2d6`.
//
// Die Tests, die P5v2-M1 und M2 belegten (vorher mit dem Präfix `befund_`), bestehen nach der
// Behebung und tragen das Präfix nicht mehr: Die 401 des Bereichs-Templates gilt bei Home
// Assistant nicht als abgelehntes Token; GitHub und Traefik senden einen abgelehnten Schlüssel
// nicht bei jeder Suche erneut. Die übrigen drei sichern die Behebungen aus Versuch 1 ab.
//
// Kein Test spricht mit einem echten System: alle Server sind wiremock-Instanzen auf 127.0.0.1,
// alle Namen nutzen `example.internal`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use scry_core::{Provider, ProviderErrorKind, Query};
use scry_integrations::Ctx;
use scry_integrations::github::{Github, GithubProvider};
use scry_integrations::homeassistant::{HomeAssistant, HomeAssistantProvider};
use scry_integrations::synology::{Synology, SynologyProvider};
use scry_integrations::traefik::{Traefik, TraefikProvider};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use scry_status::{Check, StatusSource};
use serde_json::json;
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

fn json_body(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
}

fn count(reqs: &[Request], p: &str) -> usize {
    reqs.iter().filter(|r| r.url.path() == p).count()
}

/// Lässt die angehaltene Uhr von Tokio um `d` weiterlaufen (die Zeit, die Cache und
/// `AnsweredParts` messen).
async fn later(d: Duration) {
    tokio::time::pause();
    tokio::time::advance(d).await;
    tokio::time::resume();
}

fn has(checks: &[Check], id: &str) -> bool {
    checks.iter().any(|c| c.id == id)
}

// --- Home Assistant -----------------------------------------------------------------------------

const HA_TOKEN: &str = "ha-review-token-0002";

const HA_STATES: &str = r#"[
    {"entity_id":"light.hall","state":"off","attributes":{"friendly_name":"Hall"}},
    {"entity_id":"switch.rack","state":"on","attributes":{"friendly_name":"Rack"}}
]"#;

async fn home_assistant() -> (MockServer, HomeAssistantProvider) {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.homeassistant]]\nname = \"home\"\nurl = \"{}\"\ntoken = \"credman:scry/ha\"\ntimeout = \"60s\"\nstatus_entities = [\"switch.rack\"]\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .homeassistant
        .remove(0);
    let ctx = ctx(&[("scry/ha", HA_TOKEN)]);
    (
        server,
        HomeAssistantProvider(HomeAssistant::new(cfg, ctx).unwrap()),
    )
}

/// Neu (P5v2-M1): `docs/integrations.md` empfiehlt einen eigenen Benutzer für Scry und sagt,
/// mit dem Token eines Nicht-Administrators fehlen nur die Bereiche. Home Assistant beantwortet
/// `POST /api/template` für Nicht-Administratoren mit 401 (`require_admin`). `seen` wertet jede
/// 401 als abgelehntes Token (`homeassistant.rs:670-680`), auch die des Templates. Danach
/// liefert der `SignInGuard` eine Minute lang für Suche, Aktionen und Status den Fehler „token
/// rejected“, ohne Home Assistant zu fragen, obwohl `/api/states` das Token gerade angenommen
/// hat. Das wiederholt sich nach jedem Neuladen der Bereiche (alle fünf Minuten).
#[tokio::test]
async fn home_assistant_a_token_without_admin_rights_is_not_taken_for_rejected() {
    let (server, p) = home_assistant().await;
    Mock::given(method("GET"))
        .and(path("/api/states"))
        .respond_with(json_body(HA_STATES))
        .mount(&server)
        .await;
    // Das Template braucht etwas länger als die Zustände (es wird gerendert).
    Mock::given(method("POST"))
        .and(path("/api/template"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_string("401: Unauthorized")
                .set_delay(Duration::from_millis(300)),
        )
        .mount(&server)
        .await;
    let items = p.search(&query("ha")).await.unwrap();
    assert_eq!(items.len(), 2, "die Entitäten, ohne Bereiche");
    let poll = p.0.poll().await;
    let states = count(&server.received_requests().await.unwrap(), "/api/states");
    assert!(
        poll.is_ok(),
        "Statusabfrage nach einer Suche mit dem Token eines Nicht-Administrators: {:?} \
         (/api/states {states}× gefragt)",
        poll.err().map(|e| e.message)
    );
}

/// Absicherung P5-H1 für Home Assistant: Ein abgelehntes Token (401 auf `/api/states`) geht für
/// Suchen, Statusabfragen und Aktionen nur einmal hinaus; der Fehler nennt das Token nicht,
/// auch wenn der Server es zurückschreibt (bestanden).
#[tokio::test]
async fn home_assistant_a_rejected_token_is_sent_once_for_searches_polls_and_actions() {
    let (server, p) = home_assistant().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401).set_body_string(format!("bad token {HA_TOKEN}")))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_string(format!("bad token {HA_TOKEN}")))
        .mount(&server)
        .await;
    for _ in 0..4 {
        let e = p.search(&query("ha")).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
        assert!(!e.message.contains(HA_TOKEN), "{}", e.message);
        let e = p.0.poll().await.unwrap_err();
        assert!(!e.message.contains(HA_TOKEN), "{}", e.message);
        let e = p
            .execute(
                "switch.rack",
                "toggle",
                &json!({"entity_id": "switch.rack"}),
            )
            .await
            .unwrap_err();
        assert!(!e.message.contains(HA_TOKEN), "{}", e.message);
    }
    let reqs = server.received_requests().await.unwrap();
    let sent = reqs
        .iter()
        .filter(|r| r.headers.get("authorization").is_some())
        .count();
    assert!(
        sent <= 2,
        "{sent} Anfragen mit dem abgelehnten Token (Zustände und höchstens das Template)"
    );
}

// --- Synology -----------------------------------------------------------------------------------

const NAS_PASSWORD: &str = "nas-review-password-2";
const NAS_SID: &str = "sid-review-0000000002";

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

fn logins(reqs: &[Request]) -> usize {
    reqs.iter()
        .filter(|r| String::from_utf8_lossy(&r.body).contains("method=login"))
        .count()
}

/// Absicherung P5-H1 auf dem zweiten Weg: DSM beendet die Sitzung (119), die erneute Anmeldung
/// wird abgelehnt (400, etwa nach einer Passwortänderung am NAS). Danach geht das Passwort bei
/// weiteren Suchen und Abfragen, auch gleichzeitigen, nicht mehr hinaus (bestanden).
#[tokio::test]
async fn synology_a_rejection_while_renewing_the_session_is_remembered() {
    let (server, p) = synology().await;
    Mock::given(method("POST"))
        .and(body_string_contains("method=login"))
        .respond_with(json_body(&format!(
            r#"{{"data":{{"sid":"{NAS_SID}"}},"success":true}}"#
        )))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(body_string_contains("method=login"))
        .respond_with(json_body(r#"{"error":{"code":400},"success":false}"#))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(body_string_contains("api=SYNO.FileStation.List&"))
        .respond_with(json_body(
            r#"{"data":{"shares":[{"name":"photo","path":"/photo"}]},"success":true}"#,
        ))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(body_string_contains("api=SYNO.Storage.CGI.Storage&"))
        .respond_with(json_body(
            r#"{"data":{"volumes":[{"id":"volume_1","vol_path":"/volume1","status":"normal"}],"disks":[]},"success":true}"#,
        ))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    // Danach: Sitzung abgelaufen.
    Mock::given(method("POST"))
        .and(body_string_contains("_sid="))
        .respond_with(json_body(r#"{"error":{"code":119},"success":false}"#))
        .mount(&server)
        .await;
    assert_eq!(p.0.poll().await.unwrap().len(), 1, "ein Volume");
    // Die Statusabfrage merkt das Ende der Sitzung; die neue Anmeldung wird abgelehnt.
    let e = p.0.poll().await.unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
    let nas = query("nas");
    let (a, b, c) = tokio::join!(p.search(&nas), p.0.poll(), p.search(&nas));
    // Die Suche zeigt die letzte Liste (veraltet), Abfragen scheitern ohne Anmeldung.
    assert!(a.is_ok() && c.is_ok(), "{a:?} {c:?}");
    assert!(b.is_err());
    for _ in 0..5 {
        let _ = p.0.poll().await;
    }
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(logins(&reqs), 2, "die erste Anmeldung und eine abgelehnte");
    assert!(
        reqs.iter()
            .all(|r| !r.url.as_str().contains(NAS_PASSWORD) && !r.url.as_str().contains(NAS_SID)),
        "Passwort und Sitzung nie in einer Adresse"
    );
}

// --- Abgelehnte Schlüssel der übrigen Systeme ---------------------------------------------------

/// Neu (P5v2-M2): Nur Synology und Home Assistant merken sich eine Ablehnung. Bei den übrigen
/// Systemen geht ein abgelehntes Token bei jeder Suche erneut hinaus, weil `Cache::get` keinen
/// Fehlschlag merkt (`common.rs:215-247`). Ein abgelaufenes feingranulares GitHub-Token (die
/// laufen nach 30–90 Tagen ab) sendet so bei jeder Eingabe im Launcher eine 401. GitHub
/// dokumentiert ein „failed login limit“, nach dem die API auch gültige Anmeldungen eine Weile
/// mit 403 abweist.
#[tokio::test]
async fn github_a_rejected_token_is_not_sent_on_every_search() {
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
    let p =
        GithubProvider(Github::new(cfg, ctx(&[("scry/gh", "github_pat_review_0002")])).unwrap());
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401).set_body_raw(
            r#"{"message":"Bad credentials","documentation_url":"https://docs.github.com/rest"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    for _ in 0..6 {
        let e = p.search(&query("ghub")).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized, "{e}");
    }
    let n = server.received_requests().await.unwrap().len();
    assert!(
        n <= 2,
        "{n} Anfragen mit einem abgelehnten Token in sechs Suchen"
    );
}

/// Neu (P5v2-M2): dasselbe für Traefik mit Basic-Auth. Vor dem Dashboard steht im Homelab oft
/// CrowdSec oder fail2ban, die 401-Serien einer Adresse als Brute Force sperren.
#[tokio::test]
async fn traefik_a_rejected_password_is_not_sent_on_every_search() {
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
    let p = TraefikProvider(
        Traefik::new(cfg, ctx(&[("scry/traefik", "traefik-review-pw-2")])).unwrap(),
    );
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401).set_body_string("401 Unauthorized"))
        .mount(&server)
        .await;
    for _ in 0..6 {
        assert!(p.search(&query("traefik")).await.is_err());
    }
    let n = server.received_requests().await.unwrap().len();
    assert!(
        n <= 2,
        "{n} Anfragen mit einem abgelehnten Passwort in sechs Suchen (Router und Dienste je Suche)"
    );
}

// --- Übernommene Teile altern -------------------------------------------------------------------

const ROUTERS: &str = r#"[
    {"entryPoints":["websecure"],"service":"grafana","rule":"Host(`grafana.example.internal`)",
     "tls":{},"status":"warning","error":["middleware \"auth@file\" does not exist"],"name":"grafana@docker","provider":"docker"}
]"#;
const SERVICES: &str = r#"[
    {"status":"enabled","usedBy":["grafana@docker"],"serverStatus":{"http://192.0.2.6:3000":"UP"},"name":"grafana@docker","provider":"docker"}
]"#;

fn traefik_json(body: &str) -> ResponseTemplate {
    json_body(body).insert_header("x-next-page", "1")
}

/// Absicherung P5-M2 mit zeitlicher Grenze: Die Router-Liste antwortet einmal, danach nie mehr,
/// die Dienste antworten weiter. Der gestörte Router bleibt zunächst stehen (mit der Lücke
/// „list/routers“), aber nur bis zehnmal die Cache-Zeit (300 s) nach seiner letzten echten
/// Antwort, auch wenn jede Abfrage ihn erneut übernimmt (bestanden).
#[tokio::test]
async fn traefik_a_router_list_that_keeps_failing_is_carried_only_for_its_time_limit() {
    let server = MockServer::start().await;
    let toml = format!(
        "[[integrations.traefik]]\nname = \"edge\"\nurl = \"{}\"\ntimeout = \"60s\"\n",
        server.uri()
    );
    let cfg = scry_config::load_str(&toml)
        .config
        .integrations
        .traefik
        .remove(0);
    let t = Traefik::new(cfg, ctx(&[])).unwrap();
    Mock::given(method("GET"))
        .and(path("/api/http/routers"))
        .respond_with(traefik_json(ROUTERS))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/http/routers"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/http/services"))
        .respond_with(traefik_json(SERVICES))
        .mount(&server)
        .await;
    let first = t.poll().await.unwrap();
    assert!(has(&first, "router/grafana@docker"), "{first:#?}");
    let mut carried_seen = 0;
    let mut last = Vec::new();
    for _ in 0..4 {
        // Abfragen im Minutentakt; 100 s Schritte liegen unter der Grenze von 300 s.
        later(Duration::from_secs(100)).await;
        last = t.poll().await.unwrap();
        assert!(has(&last, "list/routers"), "{last:#?}");
        if has(&last, "router/grafana@docker") {
            carried_seen += 1;
        }
    }
    assert_eq!(
        carried_seen, 2,
        "übernommen bei 100 s und 200 s, nicht mehr ab 300 s"
    );
    assert!(!has(&last, "router/grafana@docker"), "{last:#?}");
}
