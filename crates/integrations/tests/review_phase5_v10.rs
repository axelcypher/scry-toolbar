// Reviewer-Tests Phase 5 (Network, home and services), Versuch 10 (Nachtrag, Twitch: Erneuerung
// übersteht das Ende der Suche).
//
// Geprüfter Stand: fb237a4 (Zweig fix/twitch-renewal). Gehört nach
// crates/integrations/tests/review_phase5_v10.rs. Alle Tests bestehen mit diesem Stand:
//
// - drei Gegenproben zum Renewer (Abmelden während einer verwaisten Erneuerung, viele
//   abgebrochene Suchen hintereinander, ein Neustart der Instanz mitten in der Erneuerung);
// - eine Messung, die einen verbleibenden Weg zur Abmeldung festhält: geht die Antwort von
//   Twitch auf die Erneuerung verloren (Zeitlimit des HTTP-Clients), ist das neue Paar weg und
//   die nächste Erneuerung löscht die Anmeldung. Das lässt sich nicht beheben, nur dokumentieren
//   (siehe docs/reviews/phase-5-attempt-10.md, Abschnitt „Weitere Ursachen“).
//
// Kein Test spricht mit Twitch: alle Server sind wiremock-Instanzen auf 127.0.0.1, die
// Zugangsdaten sind Platzhalter in einem `MemoryStore`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use scry_core::{Provider, Query};
use scry_integrations::Ctx;
use scry_integrations::twitch::{self, Endpoints, Twitch, TwitchProvider};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};
use wiremock::matchers::{body_string_contains, method, path};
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

/// Jeder Test nutzt einen eigenen Namen: Die Sperre je Anmeldung (`sign_in_lock`) gilt für den
/// ganzen Prozess, gleichnamige Tests würden aufeinander warten.
fn cfg(name: &str, extra: &str) -> scry_config::integrations::TwitchConfig {
    let l = scry_config::load_str(&format!(
        "[[integrations.twitch]]\nname = \"{name}\"\nclient_id = \"cid123\"\n{extra}"
    ));
    l.config.integrations.twitch.into_iter().next().unwrap()
}

fn endpoints(server: &MockServer) -> Endpoints {
    Endpoints {
        api: format!("{}/helix/", server.uri()).parse().unwrap(),
        id: format!("{}/oauth2/", server.uri()).parse().unwrap(),
    }
}

fn target(name: &str) -> String {
    twitch::credential_target(name)
}

fn store_session(store: &MemoryStore, name: &str, access: &str, refresh: &str, expires_in: i64) {
    let now = chrono::Utc::now().timestamp();
    let json = format!(
        r#"{{"user_id":"42","login":"viewer","access_token":"{access}","refresh_token":"{refresh}","expires_at":{}}}"#,
        now + expires_in
    );
    store
        .write(&target(name), &SecretString::new(json), None)
        .unwrap();
}

/// Das gespeicherte Refresh-Token (oder `None`, wenn die Anmeldung fehlt).
fn stored_refresh(store: &MemoryStore, name: &str) -> Option<String> {
    let raw = store.read(&target(name)).unwrap()?;
    let v: serde_json::Value = serde_json::from_str(raw.expose()).unwrap();
    Some(v["refresh_token"].as_str().unwrap().to_owned())
}

fn json(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
}

const NEW_PAIR: &str =
    r#"{"access_token":"new-access","refresh_token":"new-refresh","expires_in":14000}"#;

const STREAMS: &str = r#"{"data":[{"user_id":"7","user_login":"somestreamer","user_name":"SomeStreamer",
  "game_name":"Factorio","title":"Megabase","viewer_count":12,"tags":[]}],"pagination":{}}"#;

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

fn q() -> Query {
    Query {
        raw: "tw ".into(),
        text: String::new(),
        keyword: Some("tw".into()),
        generation: 1,
    }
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

// --- Gegenproben (bestehen) ---------------------------------------------------------------------

/// Die Suche wird mitten in der Erneuerung beendet, gleich danach meldet sich der Nutzer ab. Die
/// Abmeldung wartet, bis der verwaiste Task das neue Paar gespeichert hat, widerruft dann das
/// *neue* Paar und löscht den Eintrag: Die Erneuerung schreibt die Anmeldung nicht zurück.
#[tokio::test]
async fn abmelden_waehrend_einer_verwaisten_erneuerung() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "v10a", "old-access", "old-refresh", 30);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(json(NEW_PAIR).set_delay(Duration::from_millis(400)))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/oauth2/revoke"))
        .and(body_string_contains("token=new-access"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/oauth2/revoke"))
        .and(body_string_contains("token=new-refresh"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    mount_streams(&server).await;
    let t =
        Twitch::with_endpoints(cfg("v10a", ""), ctx.clone(), &endpoints(&server), None).unwrap();
    let search = {
        let p = TwitchProvider(Arc::clone(&t));
        tokio::spawn(async move { p.search(&q()).await.map(|_| ()) })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    search.abort();
    assert!(search.await.unwrap_err().is_cancelled());
    let had = twitch::sign_out(&cfg("v10a", ""), &ctx, &endpoints(&server))
        .await
        .unwrap();
    assert!(had);
    // Auch nachdem alles zur Ruhe gekommen ist: keine Anmeldung mehr.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(stored_refresh(&store, "v10a"), None);
    assert_eq!(twitch::signed_in_as(&cfg("v10a", ""), &ctx), None);
}

/// Tippen: Jede Taste beendet die vorige Suche, während die Erneuerung noch bei Twitch ist.
/// Twitch wird genau einmal gefragt, das neue Paar landet im Speicher, und die nächste Suche
/// kommt ohne weitere Erneuerung aus.
#[tokio::test]
async fn viele_abgebrochene_suchen_erneuern_einmal() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "v10b", "old-access", "old-refresh", 30);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .and(body_string_contains("refresh_token=old-refresh"))
        .respond_with(json(NEW_PAIR).set_delay(Duration::from_millis(400)))
        .expect(1)
        .mount(&server)
        .await;
    mount_streams(&server).await;
    let t =
        Twitch::with_endpoints(cfg("v10b", ""), ctx.clone(), &endpoints(&server), None).unwrap();
    let p = Arc::new(TwitchProvider(Arc::clone(&t)));
    for _ in 0..6 {
        let p = Arc::clone(&p);
        let search = tokio::spawn(async move { p.search(&q()).await.map(|_| ()) });
        tokio::time::sleep(Duration::from_millis(60)).await;
        search.abort();
        let _ = search.await;
    }
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(
        stored_refresh(&store, "v10b").as_deref(),
        Some("new-refresh")
    );
    assert_eq!(p.search(&q()).await.unwrap().len(), 1);
    assert_eq!(count(&server, "/oauth2/token").await, 1);
}

/// Die Einstellungen werden gespeichert, die Instanz neu gebaut und die alte fallen gelassen,
/// während ihre Erneuerung läuft. Die neue Instanz wartet auf die Sperre und nimmt das Paar, das
/// der Task der alten gespeichert hat; Twitch wird nicht ein zweites Mal gefragt.
#[tokio::test]
async fn neu_gebaute_instanz_nimmt_das_paar_der_alten() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "v10c", "old-access", "old-refresh", 30);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(json(NEW_PAIR).set_delay(Duration::from_millis(400)))
        .expect(1)
        .mount(&server)
        .await;
    mount_streams(&server).await;
    let old =
        Twitch::with_endpoints(cfg("v10c", ""), ctx.clone(), &endpoints(&server), None).unwrap();
    let search = {
        let old = Arc::clone(&old);
        tokio::spawn(async move { old.inventory().await.map(|_| ()) })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    search.abort();
    let _ = search.await;
    drop(old);
    let fresh =
        Twitch::with_endpoints(cfg("v10c", ""), ctx.clone(), &endpoints(&server), None).unwrap();
    assert_eq!(fresh.inventory().await.unwrap().streams.len(), 1);
    assert_eq!(
        stored_refresh(&store, "v10c").as_deref(),
        Some("new-refresh")
    );
}

// --- Messung (hält den heutigen Stand fest) -----------------------------------------------------

/// Verbleibender Weg zur Abmeldung: Twitch verarbeitet die Erneuerung, die Antwort kommt aber
/// nicht vor dem Zeitlimit des Clients an. Das alte Refresh-Token ist verbraucht, das neue
/// unbekannt; die nächste Erneuerung bekommt 400 und löscht die Anmeldung. Das ist nicht
/// vermeidbar (Twitch gibt das Paar kein zweites Mal heraus), aber mit dem Standard-Zeitlimit von
/// 10 s selten.
#[tokio::test]
async fn messung_verlorene_antwort_meldet_beim_naechsten_mal_ab() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "v10d", "old-access", "old-refresh", 30);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(json(NEW_PAIR).set_delay(Duration::from_millis(1500)))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(ResponseTemplate::new(400).set_body_raw(
            r#"{"status":400,"message":"Invalid refresh token"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    mount_streams(&server).await;
    let t = Twitch::with_endpoints(
        cfg("v10d", "timeout = \"1s\"\n"),
        ctx.clone(),
        &endpoints(&server),
        None,
    )
    .unwrap();
    let first = t.inventory().await.unwrap_err();
    assert_ne!(first.code.as_deref(), Some("twitch-signed-out"));
    assert_eq!(
        stored_refresh(&store, "v10d").as_deref(),
        Some("old-refresh")
    );
    let second = t.inventory().await.unwrap_err();
    assert_eq!(second.code.as_deref(), Some("twitch-signed-out"));
    assert_eq!(stored_refresh(&store, "v10d"), None);
}
