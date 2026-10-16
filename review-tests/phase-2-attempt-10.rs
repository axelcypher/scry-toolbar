//! Reviewer-Tests Phase 2, Nachtrag (Versuch 10): Gegenproben im Backend zu den Regeln des
//! Einstellungsfensters. Geprüfter Stand: 36714ea (Zweig ui-polish).
//! Gehört nach `crates/config/tests/review_phase2_v10.rs`.
//!
//! Die Tests bestehen; sie belegen, was die Oberfläche falsch einschätzt
//! (docs/reviews/phase-2-attempt-10.md, P2v10-M2 und P2v10-N1).

use scry_config::{Severity, load_str};

const SERVICE: &str =
    "[[integrations.services]]\nname = \"photos\"\nurl = \"https://photos.example.internal\"\n";

/// Was die Oberfläche heute schreibt (Liste aus Texten), lehnt das Backend ab: der Eintrag fehlt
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

/// Ein Keyword eines Eintrags der Webanwendungen wird geladen (kein Fehler, keine Warnung); die
/// Quelle `services` benutzt es nicht (siehe `crates/integrations/src/services.rs`).
#[test]
fn das_keyword_einer_webanwendung_wird_still_angenommen() {
    let l = load_str(&format!("{SERVICE}keyword = \"foto\"\n"));
    assert_eq!(
        l.config.integrations.services[0].keyword.as_deref(),
        Some("foto")
    );
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
}

/// Ein Symbolname (Slug) wird angenommen; die Quelle zeigt nur `https://`-Adressen als Bild.
#[test]
fn ein_symbolname_wird_still_angenommen() {
    let l = load_str(&format!("{SERVICE}icon = \"immich\"\n"));
    assert_eq!(
        l.config.integrations.services[0].icon.as_deref(),
        Some("immich")
    );
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
}
