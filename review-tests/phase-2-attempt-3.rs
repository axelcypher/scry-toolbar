//! Reviewer-Tests Phase 2, Nachtrag (Versuch 3), Rust.
//!
//! Gehört nach: `app/tests/review_phase2_v3.rs` (Integrationstest des Pakets `scry-app`; dort
//! stehen `scry-config` und `serde_json` als Abhängigkeiten zur Verfügung).
//! Ausführen: Datei dorthin kopieren, `cargo test -p scry-app --test review_phase2_v3`, danach
//! wieder entfernen. Die App bettet `ui/dist` ein (vorher `cd ui; npm ci; npm run build`).
//!
//! Alle Tests bestehen mit dem Stand b7503d6. Sie sichern die Behebungen aus Versuch 2 an Stellen
//! ab, die die Tests des Pakets nicht abdecken: Inline-Listen mit übersprungenen Einträgen,
//! Duplikate, die häufige Schreibweise `[integrations.services]` ohne doppelte Klammern, Codes
//! aller Diagnosen einer fehlerhaften Beispieldatei. Den Befund zur Ersatzsuche (P2v3-M1) belegt
//! der Oberflächen-Test, weil der Fehler in `diff.ts` liegt; hier steht die Gegenprobe, dass das
//! Backend ein leeres Keyword richtig speichert.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use scry_config::edit::{read, save};
use scry_config::{EditError, EditOp, Severity, load_str};
use serde_json::json;

fn ops(v: serde_json::Value) -> Vec<EditOp> {
    serde_json::from_value(v).unwrap()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p2v3-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Speichert `op` in eine Datei mit `text` und liefert Ergebnis und neuen Dateiinhalt.
fn saved_with(name: &str, text: &str, op: serde_json::Value) -> (Result<(), EditError>, String) {
    let dir = temp_dir(name);
    let path = dir.join("scry.toml");
    std::fs::write(&path, text).unwrap();
    let result = save(&path, &ops(op)).map(|_| ());
    let out = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (result, out)
}

fn names(text: &str) -> Vec<String> {
    load_str(text)
        .config
        .integrations
        .services
        .iter()
        .map(|s| s.name.clone())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Nachprüfung P2v2-M1 und der Positionsübersetzung
// ---------------------------------------------------------------------------------------------

/// Inline-Liste mit einem kaputten Element in der Mitte: Das Fenster zeigt `a` und `c` als 0 und 1.
const INLINE_SKIPPED: &str = "[integrations]\nservices = [{ name = \"a\", url = \"https://a.example.internal\" }, { name = \"b\", url = \"ftp://b.example.internal\" }, { name = \"c\", url = \"https://c.example.internal\", description = \"old\" }] # mine\n";

#[test]
fn inline_entries_after_a_skipped_one_are_edited_in_place() {
    assert_eq!(names(INLINE_SKIPPED), ["a", "c"]);
    // Feld von „c“ leeren (Fensterindex 1 = Dateiindex 2).
    let (result, out) = saved_with(
        "inline-clear",
        INLINE_SKIPPED,
        json!([{"path": ["integrations", "services", 1, "description"]}]),
    );
    result.unwrap();
    assert!(!out.contains("description"), "{out}");
    assert!(
        out.contains("ftp://b.example.internal"),
        "das kaputte bleibt: {out}"
    );
    assert!(
        out.contains("# mine") && out.contains("services = [{"),
        "{out}"
    );

    // „c“ entfernen, nicht das unsichtbare „b“.
    let (result, out) = saved_with(
        "inline-remove",
        INLINE_SKIPPED,
        json!([{"path": ["integrations", "services", 1]}]),
    );
    result.unwrap();
    assert!(
        out.contains("name = \"b\"") && !out.contains("name = \"c\""),
        "{out}"
    );

    // Ein neuer Eintrag kommt ans Ende, hinter das kaputte.
    let (result, out) = saved_with(
        "inline-append",
        INLINE_SKIPPED,
        json!([{"path": ["integrations", "services", 2], "value": {"name": "d", "url": "https://d.example.internal"}}]),
    );
    result.unwrap();
    assert_eq!(names(&out), ["a", "c", "d"], "{out}");
    assert!(out.find("name = \"d\"").unwrap() > out.find("name = \"c\"").unwrap());
}

#[test]
fn a_duplicate_counts_as_skipped() {
    let text = "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\n\n[[integrations.services]]\nname = \"a\"\nurl = \"https://dup.example.internal\"\n\n[[integrations.services]]\nname = \"c\"\nurl = \"https://c.example.internal\"\n";
    assert_eq!(names(text), ["a", "c"]);
    let (result, out) = saved_with(
        "dup",
        text,
        json!([{"path": ["integrations", "services", 1, "icon"], "value": "cloud"}]),
    );
    result.unwrap();
    let c = out.find("name = \"c\"").unwrap();
    assert!(out[c..].contains("icon = \"cloud\""), "{out}");
    assert!(!out[..c].contains("icon"), "{out}");
    // Die Liste als Ganzes zu entfernen, verlöre das Duplikat: abgelehnt.
    let (result, out) = saved_with(
        "dup-all",
        text,
        json!([{"path": ["integrations", "services"]}]),
    );
    assert!(
        matches!(result, Err(EditError::SkippedEntries { .. })),
        "{result:?}"
    );
    assert_eq!(out, text);
}

/// Häufiger Schreibfehler: `[integrations.services]` statt `[[…]]`. Das Fenster zeigt keine
/// Einträge; ein neuer Eintrag darf die Tabelle nicht still überschreiben.
#[test]
fn a_single_table_instead_of_a_list_is_not_overwritten() {
    let text = "[integrations.services]\nname = \"a\"\nurl = \"https://a.example.internal\"\n";
    assert!(names(text).is_empty());
    let (result, out) = saved_with(
        "single-table",
        text,
        json!([{"path": ["integrations", "services", 0], "value": {"name": "b", "url": "https://b.example.internal"}}]),
    );
    let err = result.unwrap_err();
    assert_eq!(err.code(), "path", "{err:?}");
    assert_eq!(out, text, "nichts geschrieben");
}

#[test]
fn a_save_without_effect_writes_nothing() {
    let text = "[search]\nfallback = \"g\"\n";
    let dir = temp_dir("unchanged");
    let path = dir.join("scry.toml");
    std::fs::write(&path, text).unwrap();
    let err = save(
        &path,
        &ops(json!([{"path": ["search", "fallback"], "value": "g"}])),
    )
    .unwrap_err();
    assert!(matches!(err, EditError::Unchanged), "{err:?}");
    assert!(!dir.join("scry.toml.bak").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Gegenprobe zu P2v3-M1: Das Backend kann die Ersatzsuche abschalten, wenn das Fenster ein
/// leeres Keyword schickt; ein Entfernen dagegen bringt die Voreinstellung "g" zurück.
#[test]
fn an_empty_fallback_is_stored_but_a_removal_restores_the_default() {
    let text = "[search]\nfallback = \"ddg\"\n";
    let (result, out) = saved_with(
        "fallback-empty",
        text,
        json!([{"path": ["search", "fallback"], "value": ""}]),
    );
    result.unwrap();
    assert_eq!(load_str(&out).config.search.fallback, "");
    let (result, out) = saved_with(
        "fallback-removed",
        text,
        json!([{"path": ["search", "fallback"]}]),
    );
    result.unwrap();
    assert_eq!(load_str(&out).config.search.fallback, "g", "{out}");
}

// ---------------------------------------------------------------------------------------------
// Nachprüfung P2v2-N5 und N6
// ---------------------------------------------------------------------------------------------

#[test]
fn every_diagnostic_of_a_broken_file_has_a_code() {
    let text = "version = 9\n\n[general]\nhotkey = \"Alt+Banana\"\n\n[apperance]\n\n[search]\nfallback = \"a b\"\nmax_results = 0\n\n[actions]\nconfirm = \"never\"\n\n[vault]\nurl = \"http://vault.example.internal\"\nauth = \"approle\"\n\n[[integrations.services]]\nurl = \"https://x.example.internal\"\n\n[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\nkeyword = \"x y\"\ntls = { fingerprint_sha256 = \"zz\" }\n\n[[integrations.services]]\nname = \"b\"\nurl = \"https://b.example.internal\"\nhealth = { path = \"x\" }\n";
    let loaded = load_str(text);
    assert!(loaded.diagnostics.len() >= 9, "{:#?}", loaded.diagnostics);
    let uncoded: Vec<String> = loaded
        .diagnostics
        .iter()
        .filter(|d| d.code.is_none())
        .map(ToString::to_string)
        .collect();
    assert!(uncoded.is_empty(), "{uncoded:#?}");
    // Effekte stehen am Fehler, der sie auslöst, und die Werte reichen für die Übersetzung.
    let skipped: Vec<_> = loaded
        .diagnostics
        .iter()
        .filter(|d| d.effects.contains(&"entry-skipped"))
        .collect();
    assert_eq!(skipped.len(), 2, "{skipped:#?}");
    assert!(skipped.iter().all(|d| d.args.contains_key("entry")));
    let vault = loaded
        .diagnostics
        .iter()
        .filter(|d| d.effects.contains(&"vault-disabled"))
        .count();
    assert_eq!(vault, 1);
    assert!(
        loaded
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Warning)
    );
}

#[test]
fn reading_and_writing_failures_have_their_own_words() {
    let dir = temp_dir("read");
    let path = dir.join("scry.toml");
    std::fs::create_dir_all(&path).unwrap();
    let err = read(&path).unwrap_err();
    assert!(matches!(err, EditError::Read { .. }));
    assert!(err.to_string().starts_with("cannot read "), "{err}");
    let err = save(
        &path,
        &ops(json!([{"path": ["general", "autostart"], "value": true}])),
    )
    .unwrap_err();
    assert_eq!(err.code(), "io");
    assert!(err.to_string().starts_with("cannot read "), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
