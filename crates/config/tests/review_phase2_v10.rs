//! Reviewer-Tests Phase 2, Nachtrag (Versuch 10): Gegenproben im Backend zu den Regeln des
//! Einstellungsfensters. Geprüfter Stand: 36714ea (Zweig ui-polish).
//!
//! Übernommen aus review-tests/phase-2-attempt-10.rs (Bericht: docs/reviews/phase-2-attempt-10.md).
//! Angepasst nach der Behebung von P2v10-M4: Ein Keyword oder ein Symbol ohne `https://` einer
//! Webanwendung wird weiter geladen, aber nicht mehr still, sondern mit einer Warnung.

use scry_config::{Severity, load_str};

const SERVICE: &str =
    "[[integrations.services]]\nname = \"photos\"\nurl = \"https://photos.example.internal\"\n";

/// Was die Oberfläche früher schrieb (Liste aus Texten), lehnt das Backend ab: der Eintrag fehlt
/// mit einem Fehler. Mit Zahlen wird er geladen.
#[test]
fn statuscodes_als_texte_lehnt_das_backend_ab() {
    let as_text = load_str(&format!(
        "{SERVICE}health = {{ expect_status = [\"200\"] }}\n"
    ));
    assert!(
        as_text.config.integrations.services.is_empty(),
        "{:#?}",
        as_text.diagnostics
    );
    assert!(
        as_text
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error),
        "{:#?}",
        as_text.diagnostics
    );

    let as_number = load_str(&format!("{SERVICE}health = {{ expect_status = [200] }}\n"));
    assert_eq!(as_number.config.integrations.services.len(), 1);
    assert_eq!(
        as_number.config.integrations.services[0]
            .health
            .expect_status,
        [200]
    );
}

/// Ein Keyword eines Eintrags der Webanwendungen wird geladen; die Quelle `services` benutzt es
/// nicht (siehe `crates/integrations/src/services.rs`), das sagt eine Warnung.
#[test]
fn das_keyword_einer_webanwendung_wird_mit_warnung_angenommen() {
    let l = load_str(&format!("{SERVICE}keyword = \"foto\"\n"));
    assert_eq!(
        l.config.integrations.services[0].keyword.as_deref(),
        Some("foto")
    );
    let d: Vec<_> = l.diagnostics.iter().map(|d| (d.severity, d.code)).collect();
    assert_eq!(d, [(Severity::Warning, Some("service-keyword"))]);
}

/// Ein Symbolname (Slug) wird angenommen; die Quelle zeigt nur `https://`-Adressen als Bild,
/// das sagt eine Warnung.
#[test]
fn ein_symbolname_wird_mit_warnung_angenommen() {
    let l = load_str(&format!("{SERVICE}icon = \"immich\"\n"));
    assert_eq!(
        l.config.integrations.services[0].icon.as_deref(),
        Some("immich")
    );
    let d: Vec<_> = l.diagnostics.iter().map(|d| (d.severity, d.code)).collect();
    assert_eq!(d, [(Severity::Warning, Some("service-icon-url"))]);
}
