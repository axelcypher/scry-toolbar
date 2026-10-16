//! Reviewer-Tests Phase 2, Nachtrag (Versuch 11): Gegenproben im Backend zur Behebung der Befunde
//! aus Versuch 10. Geprüfter Stand: a4c98f7 (Zweig ui-polish).
//!
//! Gehört nach `crates/core/tests/review_phase2_v11.rs` (braucht `scry_core`, `scry_config` und
//! `serde_json`, alle Abhängigkeiten von `scry-core`). Tests mit dem Präfix `befund_` beschreiben
//! das ERWARTETE Verhalten und schlagen mit diesem Stand fehl; sie belegen Befunde in
//! `docs/reviews/phase-2-attempt-11.md`.

use scry_config::{Severity, load_str};
use scry_core::provider::ProviderInfo;

const SERVICE: &str =
    "[[integrations.services]]\nname = \"photos\"\nurl = \"https://photos.example.internal\"\n";

/// Das Kennzeichen erreicht die Oberfläche: `changes` steht in der Beschreibung der Quelle, die
/// die App als JSON schickt (`ProviderSummary.info`), voreingestellt `false`.
#[test]
fn das_kennzeichen_changes_wird_mitgeschickt() {
    let plain = serde_json::to_value(ProviderInfo::local("files", "Files")).unwrap();
    assert_eq!(plain["changes"], serde_json::Value::Bool(false));
    let changing =
        serde_json::to_value(ProviderInfo::local("windows", "Windows").changes(true)).unwrap();
    assert_eq!(changing["changes"], serde_json::Value::Bool(true));
}

/// Statuscodes außerhalb von 100–599 lehnt das Backend ab (Fehler, der Eintrag fehlt); die
/// Grenzen im Schema (`minimum`, `maximum` der Einträge), die die Oberfläche prüft, sind dieselben.
#[test]
fn statuscodes_am_rand_des_bereichs() {
    for (code, refused) in [(100, false), (599, false), (99, true), (600, true)] {
        let l = load_str(&format!(
            "{SERVICE}health = {{ expect_status = [{code}] }}\n"
        ));
        assert_eq!(
            l.config.integrations.services.len(),
            usize::from(!refused),
            "{code}"
        );
        assert_eq!(
            l.diagnostics
                .iter()
                .any(|d| d.code == Some("health-status-range")),
            refused,
            "{code}: {:#?}",
            l.diagnostics
        );
    }
}

/// Ein `http://`-Symbol ist keine `https://`-Adresse: Warnung, Weltkugel.
#[test]
fn ein_http_symbol_wird_gemeldet() {
    let l = load_str(&format!(
        "{SERVICE}icon = \"http://photos.example.internal/icon.png\"\n"
    ));
    let d: Vec<_> = l.diagnostics.iter().map(|d| (d.severity, d.code)).collect();
    assert_eq!(d, [(Severity::Warning, Some("service-icon-url"))]);
}

/// Der englische Text der neuen Warnung wird in der englischen Oberfläche und im Protokoll
/// unverändert gezeigt. Er darf keine Lücke aus Leerzeichen enthalten.
#[test]
fn befund_die_warnung_zum_keyword_hat_keine_luecke() {
    let l = load_str(&format!("{SERVICE}keyword = \"foto\"\n"));
    let d = l
        .diagnostics
        .iter()
        .find(|d| d.code == Some("service-keyword"))
        .expect("warning");
    assert!(!d.message.contains("  "), "{:?}", d.message);
}
