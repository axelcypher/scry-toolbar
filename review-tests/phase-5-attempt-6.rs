// Reviewer-Tests Phase 5 (Network, home and services), Versuch 6 (Nachtrag, Twitch).
//
// Ziel: `crates/integrations/tests/review_phase5_v6.rs` (Integrationstest des Crates
// `scry-integrations`). Geprüfter Stand: `ac60070` auf Zweig `twitch`. Bericht:
// docs/reviews/phase-5-attempt-6.md.
//
// Kein Test spricht mit Twitch: alle Server sind wiremock-Instanzen auf 127.0.0.1, die
// Zugangsdaten sind Platzhalter in einem `MemoryStore` (nie der echte Credential Manager).
// Tests mit dem Präfix `befund_` belegen einen Befund und schlagen mit dem geprüften Stand fehl;
// die übrigen sind Gegenproben zu den Behebungen aus `ac60070` und bestehen.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use scry_core::ProviderErrorKind;
use scry_integrations::Ctx;
use scry_integrations::twitch::{self, Endpoints, Twitch};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

// --- Hilfen -------------------------------------------------------------------------------------

fn ctx() -> (Ctx, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore::default());
    (
        Ctx {
            secrets: Secrets::new(store.clone(), None),
            german: false,
        },
        store,
    )
}

fn cfg_with(client_id: &str) -> scry_config::integrations::TwitchConfig {
    let l = scry_config::load_str(&format!(
        "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"{client_id}\"\n"
    ));
    l.config.integrations.twitch.into_iter().next().unwrap()
}

fn cfg() -> scry_config::integrations::TwitchConfig {
    cfg_with("cid123")
}

fn endpoints(server: &MockServer) -> Endpoints {
    Endpoints {
        api: format!("{}/helix/", server.uri()).parse().unwrap(),
        id: format!("{}/oauth2/", server.uri()).parse().unwrap(),
    }
}

/// Legt eine Anmeldung so ab, wie das Modul sie schreibt (JSON unter `scry/twitch/me`).
fn store_session(store: &MemoryStore, access: &str, refresh: &str, expires_in: i64) {
    let now = chrono::Utc::now().timestamp();
    let json = format!(
        r#"{{"user_id":"42","login":"viewer","access_token":"{access}","refresh_token":"{refresh}","expires_at":{}}}"#,
        now + expires_in
    );
    store
        .write("scry/twitch/me", &SecretString::new(json), None)
        .unwrap();
}

fn stored(store: &MemoryStore) -> Option<String> {
    store
        .read("scry/twitch/me")
        .unwrap()
        .map(|s| s.expose().to_owned())
}

fn json(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
}

const STREAMS: &str = r#"{"data":[{"user_id":"7","user_login":"somestreamer","user_name":"SomeStreamer",
  "game_name":"Factorio","title":"Megabase","viewer_count":12,"tags":[]}],"pagination":{}}"#;
const VALID: &str = r#"{"client_id":"cid123","login":"viewer","user_id":"42","scopes":["user:read:follows"],"expires_in":3600}"#;

async fn mount_streams(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(json(STREAMS))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/helix/users"))
        .respond_with(json(r#"{"data":[]}"#))
        .mount(server)
        .await;
}

async fn mount_validate(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/oauth2/validate"))
        .respond_with(json(VALID))
        .mount(server)
        .await;
}

async fn count(server: &MockServer, p: &str) -> usize {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|r| r.url.path() == p)
        .count()
}

async fn bodies(server: &MockServer, p: &str) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|r| r.url.path() == p)
        .map(|r| String::from_utf8_lossy(&r.body).into_owned())
        .collect()
}

// --- Gegenproben (bestehen) ---------------------------------------------------------------------

/// Suche, Verbindungsprüfung (eigene Instanz) und Abmelden zugleich, während die Erneuerung
/// 500 ms dauert: nichts verklemmt, das Refresh-Token geht höchstens einmal hinaus, am Ende ist
/// niemand mehr angemeldet.
#[tokio::test]
async fn suche_pruefung_und_abmelden_zugleich_verklemmen_nicht() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "old", "refresh-1", 0);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(
            json(r#"{"access_token":"new","refresh_token":"refresh-2","expires_in":14000}"#)
                .set_delay(Duration::from_millis(500)),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/oauth2/revoke"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    mount_validate(&server).await;
    mount_streams(&server).await;
    let e = endpoints(&server);
    let search = Twitch::with_endpoints(cfg(), ctx.clone(), &e, None).unwrap();
    let check = Twitch::with_endpoints(cfg(), ctx.clone(), &e, None).unwrap();
    let out = tokio::time::timeout(Duration::from_secs(20), async {
        let out_ctx = ctx.clone();
        let e2 = e.clone();
        tokio::join!(search.inventory(), check.check(), async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            twitch::sign_out(&cfg(), &out_ctx, &e2).await
        })
    })
    .await;
    let (_, _, signed_out) = out.expect("Verklemmung: Suche, Prüfung und Abmelden enden nicht");
    assert!(signed_out.is_ok());
    assert!(count(&server, "/oauth2/token").await <= 1);
    assert_eq!(twitch::signed_in_as(&cfg(), &ctx), None);
}

/// `validate` lehnt das gespeicherte Token ab: genau eine Erneuerung, die Liste wird mit dem
/// neuen Token gelesen, das neue Paar steht im Speicher.
#[tokio::test]
async fn validate_401_erneuert_einmal() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "old", "refresh-1", 3600);
    Mock::given(method("GET"))
        .and(path("/oauth2/validate"))
        .and(header("Authorization", "OAuth old"))
        .respond_with(ResponseTemplate::new(401).set_body_raw(
            r#"{"status":401,"message":"invalid access token"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    mount_validate(&server).await;
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .and(body_string_contains("refresh_token=refresh-1"))
        .respond_with(json(
            r#"{"access_token":"new","refresh_token":"refresh-2","expires_in":14000}"#,
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .and(header("Authorization", "Bearer new"))
        .respond_with(json(STREAMS))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/helix/users"))
        .respond_with(json(r#"{"data":[]}"#))
        .mount(&server)
        .await;
    let t = Twitch::with_endpoints(cfg(), ctx, &endpoints(&server), None).unwrap();
    assert_eq!(t.inventory().await.unwrap().streams.len(), 1);
    assert_eq!(count(&server, "/oauth2/token").await, 1);
    assert!(stored(&store).unwrap().contains("refresh-2"));
}

/// `validate` antwortet nicht (503): die Liste wird trotzdem gelesen, nichts wird erneuert oder
/// gelöscht.
#[tokio::test]
async fn validate_ausfall_beendet_nichts() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "a", "r", 3600);
    Mock::given(method("GET"))
        .and(path("/oauth2/validate"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    mount_streams(&server).await;
    let t = Twitch::with_endpoints(cfg(), ctx.clone(), &endpoints(&server), None).unwrap();
    assert_eq!(t.inventory().await.unwrap().streams.len(), 1);
    assert_eq!(count(&server, "/oauth2/token").await, 0);
    // `scry-net` wiederholt ein GET nach 503 (idempotent); mehr als diese Versuche gehen nicht hinaus.
    assert!((1..=3).contains(&count(&server, "/oauth2/validate").await));
    assert_eq!(
        twitch::signed_in_as(&cfg(), &ctx).as_deref(),
        Some("viewer")
    );
}

/// Eine Erneuerung, die an 429 oder 500 scheitert, lässt die Anmeldung liegen (nur 400/401
/// löschen).
#[tokio::test]
async fn erneuerung_mit_429_oder_500_loescht_nicht() {
    for status in [429u16, 500] {
        let server = MockServer::start().await;
        let (ctx, store) = ctx();
        store_session(&store, "old", "refresh-1", 0);
        Mock::given(method("POST"))
            .and(path("/oauth2/token"))
            .respond_with(ResponseTemplate::new(status))
            .mount(&server)
            .await;
        let t = Twitch::with_endpoints(cfg(), ctx.clone(), &endpoints(&server), None).unwrap();
        assert!(t.inventory().await.is_err());
        assert!(
            stored(&store).is_some(),
            "{status} hat die Anmeldung gelöscht"
        );
    }
}

/// Abmelden widerruft Access- und Refresh-Token.
#[tokio::test]
async fn abmelden_widerruft_beide_tokens() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "acc-1", "ref-1", 3600);
    Mock::given(method("POST"))
        .and(path("/oauth2/revoke"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    assert!(
        twitch::sign_out(&cfg(), &ctx, &endpoints(&server))
            .await
            .unwrap()
    );
    let b = bodies(&server, "/oauth2/revoke").await;
    assert_eq!(b.len(), 2, "{b:?}");
    assert!(b[0].contains("token=acc-1") && b[0].contains("client_id=cid123"));
    assert!(b[1].contains("token=ref-1"));
    assert!(stored(&store).is_none());
}

/// Ein Ausfall beim Abfragen (503) beendet die Anmeldung nicht; der nächste Versuch holt das
/// Token.
#[tokio::test]
async fn anmeldung_uebersteht_einen_ausfall_beim_abfragen() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    Mock::given(method("POST"))
        .and(path("/oauth2/device"))
        .respond_with(json(
            r#"{"device_code":"dev-1","user_code":"ABCD","verification_uri":"https://www.twitch.tv/activate","expires_in":600,"interval":1}"#,
        ))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(json(
            r#"{"access_token":"acc","refresh_token":"ref","expires_in":14000}"#,
        ))
        .mount(&server)
        .await;
    mount_validate(&server).await;
    let e = endpoints(&server);
    let pending = twitch::start_sign_in(&cfg(), &ctx, &e).await.unwrap();
    let login = twitch::finish_sign_in(&cfg(), &ctx, &e, &pending, || false)
        .await
        .unwrap();
    assert_eq!(login, "viewer");
    assert_eq!(count(&server, "/oauth2/token").await, 2);
    assert!(
        stored(&store)
            .unwrap()
            .contains("\"refresh_token\":\"ref\"")
    );
}

/// Abbrechen wirkt in einer Viertelsekunde, auch bei einem langen Intervall von Twitch.
#[tokio::test]
async fn abbrechen_wirkt_sofort() {
    let server = MockServer::start().await;
    let (ctx, _) = ctx();
    Mock::given(method("POST"))
        .and(path("/oauth2/device"))
        .respond_with(json(
            r#"{"device_code":"dev-1","user_code":"ABCD","verification_uri":"https://www.twitch.tv/activate","expires_in":600,"interval":30}"#,
        ))
        .mount(&server)
        .await;
    let e = endpoints(&server);
    let pending = twitch::start_sign_in(&cfg(), &ctx, &e).await.unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    tokio::spawn({
        let stop = stop.clone();
        async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            stop.store(true, Ordering::SeqCst);
        }
    });
    let started = std::time::Instant::now();
    let err = twitch::finish_sign_in(&cfg(), &ctx, &e, &pending, || stop.load(Ordering::SeqCst))
        .await
        .unwrap_err();
    assert_eq!(err.code.as_deref(), Some("cancelled"));
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(count(&server, "/oauth2/token").await, 0);
}

// --- Befunde (schlagen mit `ac60070` fehl) ------------------------------------------------------

/// P5v6-N1: Jede 400/401 der Erneuerung löscht die Anmeldung, auch wenn nicht das Refresh-Token
/// schuld ist. Ein Tippfehler in `client_id` (gespeichert) genügt: `streams/followed` antwortet
/// 401 (Client-ID und Token passen nicht), die Erneuerung mit der falschen Client-ID 400, und
/// das Paar ist weg. Nach dem Korrigieren der Client-ID ist niemand mehr angemeldet, obwohl das
/// Refresh-Token zur richtigen Client-ID weiter gültig wäre. `validate` nennt die `client_id`
/// des Tokens; ein Vergleich vor dem Erneuern würde den Fall als Konfigurationsfehler erkennen.
#[tokio::test]
async fn befund_eine_falsche_client_id_loescht_die_anmeldung() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "acc", "ref-valid-for-cid123", 3600);
    mount_validate(&server).await;
    Mock::given(method("GET"))
        .and(path("/helix/streams/followed"))
        .respond_with(ResponseTemplate::new(401).set_body_raw(
            r#"{"error":"Unauthorized","status":401,"message":"Client ID and OAuth token do not match"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(ResponseTemplate::new(400).set_body_raw(
            r#"{"status":400,"message":"Invalid client"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let typo = cfg_with("cid12x");
    let t = Twitch::with_endpoints(typo, ctx.clone(), &endpoints(&server), None).unwrap();
    let e = t.inventory().await.unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Unauthorized);
    // Die Client-ID wird korrigiert: die Anmeldung zur richtigen Client-ID sollte noch da sein.
    assert_eq!(
        twitch::signed_in_as(&cfg(), &ctx).as_deref(),
        Some("viewer"),
        "eine falsche Client-ID hat die gültige Anmeldung gelöscht"
    );
}
