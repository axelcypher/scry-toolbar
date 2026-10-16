//! Reviewer-Tests Phase 2, Nachtrag (Versuch 8), Rust.
//!
//! Gehört nach `app/tests/review_phase2_v8.rs` (Bericht: docs/reviews/phase-2-attempt-8.md).
//! Geprüfter Stand: `c17f14d` (Behebungen aus `c0ac206` und `c17f14d`).
//!
//! Tests mit dem Präfix `befund_` beschreiben das erwartete Verhalten und schlagen am geprüften
//! Stand fehl; sie belegen die Befunde des Berichts. Die übrigen bestehen und sichern ab.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::Arc;

use scry_config::edit::save;
use scry_config::{EditError, EditOp, SecretRef};
use scry_core::platform::RecordingPlatform;
use scry_core::{Engine, EngineConfig};
use scry_secrets::{MemoryStore, Secrets};
use serde_json::{Value, json};

fn ops(v: Value) -> Vec<EditOp> {
    serde_json::from_value(v).unwrap()
}

fn temp_file(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p2v8-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("scry.toml");
    std::fs::write(&path, text).unwrap();
    path
}

const HA: &str = "[[integrations.homeassistant]]
name = \"ha\"
url = \"https://ha.example.internal\"
token = \"credman:scry/ha\"
";

// ---------------------------------------------------------------------------------------------
// c0ac206: die Suche braucht den Kontext der Tokio-Laufzeit
// ---------------------------------------------------------------------------------------------

/// So wie der Befehl `search` nach `c0ac206`: Ein Faden ohne Laufzeit (der Hauptfaden von Tauri)
/// betritt den Kontext, dann startet `Engine::search` seine Aufgabe ohne Panik.
#[test]
fn mit_betretener_laufzeit_startet_die_suche_auf_einem_fremden_faden() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let handle = rt.handle().clone();
    let engine = Engine::new(
        Arc::new(RecordingPlatform::default()),
        None,
        EngineConfig::default(),
    );
    let joined = std::thread::spawn(move || {
        let _ctx = handle.enter();
        let _rx = engine.search("x");
    })
    .join();
    assert!(joined.is_ok());
}

/// P2v8-N1: `Engine::search` verlangt den Kontext der Laufzeit vom Aufrufer („Must be called
/// within a Tokio runtime“). Genau das hat die erste Suche der App zum Absturz gebracht, und kein
/// Test hätte es bemerkt. `AiHub` und der Status-Hub halten dafür ein `Handle`; so wäre der
/// Fehler gar nicht möglich.
#[test]
fn befund_die_suche_braucht_keinen_kontext_vom_aufrufer() {
    let _rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = Engine::new(
        Arc::new(RecordingPlatform::default()),
        None,
        EngineConfig::default(),
    );
    let joined = std::thread::spawn(move || {
        let _rx = engine.search("x");
    })
    .join();
    assert!(
        joined.is_ok(),
        "Engine::search auf einem Faden ohne Laufzeit-Kontext gerät in Panik"
    );
}

// ---------------------------------------------------------------------------------------------
// c17f14d: Verweise auf Geheimnisse
// ---------------------------------------------------------------------------------------------

/// Der Weg, den das Fenster nimmt (`save`): ein ungültiger Variablenname kommt mit Pfad und Code
/// zurück, ein gültiger wird gespeichert.
#[test]
fn ein_ungueltiger_variablenname_wird_mit_pfad_und_code_abgelehnt() {
    let path = temp_file("env", HA);
    let bad = ops(json!([
        { "path": ["integrations", "homeassistant", 0, "token"], "value": "env:scry/ha" }
    ]));
    match save(&path, &bad) {
        Err(EditError::Invalid(d)) => {
            let d = d
                .iter()
                .find(|d| d.code == Some("secret-env-name"))
                .unwrap();
            assert_eq!(d.path, "integrations.homeassistant[0].token");
        }
        other => panic!("abgelehnt erwartet: {other:?}"),
    }
    let good = ops(json!([
        { "path": ["integrations", "homeassistant", 0, "token"], "value": "env:SCRY_HA_TOKEN" }
    ]));
    save(&path, &good).unwrap();
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("env:SCRY_HA_TOKEN")
    );
}

/// Der Vault-Token aus Vault bleibt im Backend verboten; die Oberfläche bietet es nicht mehr an.
#[test]
fn der_vault_token_kann_nicht_aus_vault_kommen() {
    let path = temp_file(
        "vault",
        "[vault]\nurl = \"https://vault.example.internal\"\ntoken = \"credman:scry/vault\"\n",
    );
    let op = ops(json!([{ "path": ["vault", "token"], "value": "vault:kv/scry/vault#token" }]));
    match save(&path, &op) {
        Err(EditError::Invalid(d)) => {
            assert!(
                d.iter()
                    .any(|d| d.code == Some("vault-token-from-vault") && d.path == "vault.token"),
                "{d:?}"
            );
        }
        other => panic!("abgelehnt erwartet: {other:?}"),
    }
}

/// Die Regeln, die `secretRef.ts` nachbildet, an den Rändern. Die Oberfläche zählt die Länge in
/// UTF-16-Einheiten und kennt nur U+0000–U+001F und U+007F als Steuerzeichen; das Backend zählt
/// Bytes und lehnt jedes `char::is_control` ab (auch U+0080–U+009F). Diese Fälle lehnt das
/// Backend ab, die Oberfläche nicht (P2v8-N3, siehe `phase-2-attempt-8.test.ts`).
#[test]
fn backend_grenzen_der_verweise() {
    let umlauts = format!("credman:scry/{}", "ä".repeat(200));
    assert!(umlauts.parse::<SecretRef>().is_err(), "400 Bytes > 256");
    assert!("credman:scry/a\u{85}b".parse::<SecretRef>().is_err());
    // Gleich in beiden: Variablennamen, Vault-Pfade.
    assert!("env:_X1".parse::<SecretRef>().is_ok());
    assert!("env:1X".parse::<SecretRef>().is_err());
    assert!("vault:kv/data/scry/x#token".parse::<SecretRef>().is_ok());
    assert!("vault:kv#token".parse::<SecretRef>().is_err());
    // Groß geschriebene Quelle und Leerzeichen sind erlaubt (die Oberfläche liest sie auch so).
    assert!(" ENV : SCRY_X ".parse::<SecretRef>().is_ok());
}

/// P2v8-N2: Der Hinweis zu einem fehlenden Eintrag enthält mitten im Satz eine Lücke von über
/// 20 Leerzeichen (ein Zeilenumbruch im Text-Literal ohne `\`).
#[tokio::test]
async fn befund_der_hinweis_zum_fehlenden_eintrag_hat_keine_luecke() {
    let secrets = Secrets::new(Arc::new(MemoryStore::new()), None);
    let e = secrets
        .resolve(&"credman:scry/missing".parse().unwrap())
        .await
        .unwrap_err()
        .to_string();
    assert!(e.contains("scry/missing"), "{e}");
    assert!(!e.contains("  "), "doppelte Leerzeichen im Hinweis: {e:?}");
}
