// Reviewer-Tests Phase 5 (Network, home and services), Versuch 5 (Nachtrag, Twitch).
//
// Ziel: `crates/integrations/tests/review_phase5_v5.rs` (Integrationstest des Crates
// `scry-integrations`). Geprüfter Stand: `b28ec42` auf Zweig `twitch`. Bericht:
// docs/reviews/phase-5-attempt-5.md.
//
// Kein Test spricht mit Twitch: alle Server sind wiremock-Instanzen auf 127.0.0.1, die
// Zugangsdaten sind Platzhalter in einem `MemoryStore` (nie der echte Credential Manager).
// Tests mit dem Präfix `befund_` belegen einen Befund und schlagen mit dem geprüften Stand fehl.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use scry_core::{Provider, ProviderErrorKind, Query};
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

fn cfg(extra: &str) -> scry_config::integrations::TwitchConfig {
    let l = scry_config::load_str(&format!(
        "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"cid123\"\n{extra}"
    ));
    l.config.integrations.twitch.into_iter().next().unwrap()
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

fn json(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
}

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

fn q(raw: &str, keyword: Option<&str>, text: &str) -> Query {
    Query {
        raw: raw.into(),
        text: text.into(),
        keyword: keyword.map(Into::into),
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

/// Gleichzeitige Suchen einer Instanz mit einem ablaufenden Token erneuern genau einmal: der
/// Cache bündelt, der Mutex schützt das einmal verwendbare Refresh-Token.
#[tokio::test]
async fn gleichzeitige_suchen_erneuern_einmal() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "old", "refresh-1", 10);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .and(body_string_contains("refresh_token=refresh-1"))
        .respond_with(json(
            r#"{"access_token":"new","refresh_token":"refresh-2","expires_in":14000}"#,
        ))
        .mount(&server)
        .await;
    mount_streams(&server).await;
    let t = Twitch::with_endpoints(cfg(""), ctx, &endpoints(&server), None).unwrap();
    let p = TwitchProvider(t);
    let query = q("tw ", Some("tw"), "");
    let all = futures::future::join_all((0..8).map(|_| p.search(&query))).await;
    assert!(all.iter().all(Result::is_ok));
    assert_eq!(count(&server, "/oauth2/token").await, 1);
}

/// Eine Antwort, die das Refresh-Token oder den Gerätecode wiederholt, erscheint nicht im Fehler.
#[tokio::test]
async fn kein_geheimnis_in_fehlermeldungen() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "old", "refresh-SECRET-1", 0);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(ResponseTemplate::new(503).set_body_raw(
            r#"{"status":503,"message":"backend down for refresh-SECRET-1 / device-SECRET-2"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let t = Twitch::with_endpoints(cfg(""), ctx.clone(), &endpoints(&server), None).unwrap();
    let e = t.inventory().await.unwrap_err();
    assert!(!e.message.contains("refresh-SECRET-1"), "{}", e.message);
    // Die Anmeldung bleibt bei einem Ausfall von Twitch erhalten.
    assert_eq!(
        twitch::signed_in_as(&cfg(""), &ctx).as_deref(),
        Some("viewer")
    );
}

// --- Befunde (schlagen mit `b28ec42` fehl) ------------------------------------------------------

/// P5v5-N5: Streamlink bekommt zwei Argumente (Adresse, `best`), und ein Ende in der Frist wird
/// gemeldet; das Ende seiner Ausgabe fehlt aber, sobald eine Zeile kein UTF-8 ist: `keep_tail`
/// liest mit `lines()`, bricht beim ersten ungültigen Byte ab und schließt die Pipe. Als Stand-in
/// dient `findstr.exe`, das „best“ als Datei öffnen will; auf einem deutschen Windows lautet die
/// Meldung „FINDSTR: best kann nicht geöffnet werden.“ in Codepage 850/1252 (ö = 0xF6). Auf
/// einem englischen Windows ist sie ASCII und der Test besteht.
#[cfg(windows)]
#[tokio::test]
async fn befund_streamlink_ausgabe_ausserhalb_von_utf8_geht_verloren() {
    let findstr = std::path::PathBuf::from(r"C:\Windows\System32\findstr.exe");
    if !findstr.is_file() {
        return;
    }
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "a", "r", 3600);
    mount_streams(&server).await;
    let t = Twitch::with_endpoints(cfg(""), ctx, &endpoints(&server), Some(findstr)).unwrap();
    let p = TwitchProvider(t);
    p.search(&q("tw ", Some("tw"), "")).await.unwrap();
    let started = std::time::Instant::now();
    let e = p
        .execute("somestreamer", "streamlink", &serde_json::Value::Null)
        .await
        .unwrap_err();
    // Gegenprobe (besteht): kein Hängen, das Ende in der Frist ist ein Fehler.
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    assert!(e.message.starts_with("Streamlink ended"), "{}", e.message);
    // Befund: findstr nennt die Datei, die es nicht öffnen kann (das zweite Argument).
    assert!(
        e.message.contains("best"),
        "ohne die Ausgabe: {}",
        e.message
    );
}

/// P5v5-M1: Ein abgelehntes Refresh-Token geht bei jeder Suche erneut an Twitch (kein
/// `SignInGuard`, die Anmeldung bleibt unverändert im Speicher). Erwartet: höchstens ein
/// Versuch in der Wartezeit, wie bei den übrigen Modulen (P5v2-M2, P5v3-M1).
#[tokio::test]
async fn befund_abgelehntes_refresh_token_geht_bei_jeder_suche_hinaus() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "old", "used-refresh", 0);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(ResponseTemplate::new(400).set_body_raw(
            r#"{"status":400,"message":"Invalid refresh token"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let t = Twitch::with_endpoints(cfg(""), ctx, &endpoints(&server), None).unwrap();
    let p = TwitchProvider(t);
    // Auch Suchen ohne Schlüsselwort fragen Twitch (die Kanäle werden global gefunden).
    for text in ["f", "fa", "fac", "fact", "facto", "factor"] {
        let e = p.search(&q(text, None, text)).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unauthorized);
    }
    let sent = count(&server, "/oauth2/token").await;
    assert!(
        sent <= 1,
        "{sent} Erneuerungen mit demselben abgelehnten Refresh-Token"
    );
}

/// P5v5-M2: Nach einer abgelehnten Erneuerung sagt die Suche „abgelaufen, neu anmelden“; die
/// Einstellungen zeigen aber weiter „Angemeldet als …“ (`signed_in_as`) und bieten keine
/// Anmeldung an, nur „Abmelden“.
#[tokio::test]
async fn befund_abgelaufene_anmeldung_gilt_in_den_einstellungen_als_angemeldet() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "old", "used-refresh", 0);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(ResponseTemplate::new(400).set_body_raw(
            r#"{"status":400,"message":"Invalid refresh token"}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let t = Twitch::with_endpoints(cfg(""), ctx.clone(), &endpoints(&server), None).unwrap();
    let e = t.inventory().await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some("twitch-signed-out"));
    assert!(e.message.contains("sign in again"), "{}", e.message);
    assert_eq!(
        twitch::signed_in_as(&cfg(""), &ctx),
        None,
        "die Einstellungen zeigen ein abgelaufenes Konto als angemeldet"
    );
}

/// P5v5-N1: Nach dem Abmelden zeigt die Suche die Liste des abgemeldeten Kontos weiter, als
/// „veraltet“, bis zu `stale_limit(30 s)` = 5 min; „nicht angemeldet“ erscheint so lange nicht.
#[tokio::test]
async fn befund_nach_dem_abmelden_bleibt_die_liste() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "a", "r", 3600);
    mount_streams(&server).await;
    Mock::given(method("POST"))
        .and(path("/oauth2/revoke"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let t = Twitch::with_endpoints(cfg(""), ctx.clone(), &endpoints(&server), None).unwrap();
    let p = TwitchProvider(t);
    assert_eq!(p.search(&q("tw ", Some("tw"), "")).await.unwrap().len(), 1);
    assert!(
        twitch::sign_out(&cfg(""), &ctx, &endpoints(&server))
            .await
            .unwrap()
    );
    // Die Cache-Zeit (30 s) ist vorbei (danach keine Anfrage mehr: die Zeit kann stehen).
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(31)).await;
    let after = p.search(&q("tw ", Some("tw"), "")).await;
    assert!(
        after.as_ref().is_err() || after.as_ref().unwrap().is_empty(),
        "nach dem Abmelden noch {} Kanäle des alten Kontos",
        after.unwrap().len()
    );
}

/// P5v5-N2: Ein Abmelden während einer laufenden Erneuerung wird überschrieben: die Erneuerung
/// schreibt das neue Paar zurück, Scry ist danach wieder angemeldet (kein gemeinsamer Schutz
/// von `sign_out` und `Twitch::session`).
#[tokio::test]
async fn befund_abmelden_waehrend_der_erneuerung_meldet_wieder_an() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "old", "refresh-1", 0);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .respond_with(
            json(r#"{"access_token":"new","refresh_token":"refresh-2","expires_in":14000}"#)
                .set_delay(Duration::from_millis(600)),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/oauth2/revoke"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    mount_streams(&server).await;
    let t = Twitch::with_endpoints(cfg(""), ctx.clone(), &endpoints(&server), None).unwrap();
    let search = tokio::spawn({
        let t = t.clone();
        async move { t.inventory().await.map(|i| i.streams.len()) }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    twitch::sign_out(&cfg(""), &ctx, &endpoints(&server))
        .await
        .unwrap();
    let _ = search.await.unwrap();
    assert_eq!(
        twitch::signed_in_as(&cfg(""), &ctx),
        None,
        "die Erneuerung hat die gelöschte Anmeldung wieder angelegt"
    );
}

/// P5v5-N3: Die Verbindungsprüfung baut eine eigene Instanz mit eigenem Mutex. Laufen sie und
/// die Suche zugleich in die Erneuerung, geht dasselbe einmal verwendbare Refresh-Token zweimal
/// hinaus; eine Seite meldet dann „abgelaufen“, obwohl die Anmeldung gilt.
#[tokio::test]
async fn befund_zwei_instanzen_erneuern_mit_demselben_refresh_token() {
    let server = MockServer::start().await;
    let (ctx, store) = ctx();
    store_session(&store, "old", "refresh-1", 0);
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .and(body_string_contains("refresh_token=refresh-1"))
        .respond_with(
            json(r#"{"access_token":"new","refresh_token":"refresh-2","expires_in":14000}"#)
                .set_delay(Duration::from_millis(300)),
        )
        .up_to_n_times(1)
        .with_priority(1)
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
    let a = Twitch::with_endpoints(cfg(""), ctx.clone(), &endpoints(&server), None).unwrap();
    let b = Twitch::with_endpoints(cfg(""), ctx.clone(), &endpoints(&server), None).unwrap();
    let (ra, rb) = tokio::join!(a.inventory(), b.inventory());
    assert!(
        ra.is_ok() && rb.is_ok(),
        "eine Instanz meldet „abgelaufen“: {:?} / {:?}",
        ra.err().map(|e| e.message),
        rb.err().map(|e| e.message)
    );
}

/// P5v5-M3: `tls` gilt in Doku und Oberfläche als „ohne Wirkung“ und wird ausgeblendet, wirkt
/// aber: `common::http` übergibt die TLS-Optionen an beide Clients. Belegt mit einem
/// ungültigen Fingerabdruck, den die Instanz liest (mit `insecure_skip_verify = true` würde
/// sie entsprechend die Prüfung der Zertifikate von twitch.tv abschalten).
#[tokio::test]
async fn befund_tls_wirkt_obwohl_als_wirkungslos_beschrieben() {
    let server = MockServer::start().await;
    let (ctx, _) = ctx();
    let mut c = cfg("");
    c.tls.fingerprint_sha256 = Some("zz".into());
    let built = Twitch::with_endpoints(c, ctx, &endpoints(&server), None);
    assert!(
        built.is_ok(),
        "die TLS-Optionen eines Twitch-Eintrags werden gelesen: {:?}",
        built.err().map(|e| e.message)
    );
}
