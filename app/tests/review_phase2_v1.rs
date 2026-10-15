//! Reviewer-Tests Phase 2, Versuch 1 (Rust).
//!
//! Übernommen nach der Behebung der Befunde: Inhalt unverändert, nur das Präfix `befund_` ist
//! entfernt (die Tests bestehen jetzt).
//!
//! Gehört nach: `app/tests/review_phase2_v1.rs` (Integrationstest des Pakets `scry-app`; dort
//! stehen `scry-config`, `scry-net`, `scry-win`, `serde_json` und `tokio` als Abhängigkeiten zur
//! Verfügung). Ausführen: Datei dorthin kopieren, `cargo test -p scry-app --test
//! review_phase2_v1`, danach wieder entfernen. Die App bettet `ui/dist` ein (vorher
//! `cd ui; npm ci; npm run build`).
//!
//! Die früheren `befund_`-Tests beschreiben das ERWARTETE Verhalten und schlagen mit dem Stand
//! 8a14a19 fehl; sie belegen Befunde in `docs/reviews/phase-2-attempt-1.md`. Die übrigen Tests
//! sichern Verhalten ab, das bereits stimmt.
//!
//! Der Hotkey-Test registriert kurz `Ctrl+Alt+Shift+F22` und `Ctrl+Alt+Shift+F23` und gibt sie
//! am Ende wieder frei.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use scry_config::edit::{apply, save};
use scry_config::{EditError, EditOp, Severity, load_str};
use serde_json::json;

fn ops(v: serde_json::Value) -> Vec<EditOp> {
    serde_json::from_value(v).unwrap()
}

fn temp_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p2-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("scry.toml")
}

// ---------------------------------------------------------------------------------------------
// scry-config: kommentarerhaltendes Editieren
// ---------------------------------------------------------------------------------------------

/// Kommentare, Reihenfolge und unbeteiligte Abschnitte bleiben erhalten; Punkt-Schreibweise auf
/// oberster Ebene wird korrekt erweitert.
#[test]
fn edit_keeps_layout_and_handles_dotted_keys() {
    let text = "# top\nversion = 1\ngeneral.hotkey = \"Alt+Space\" # mine\n\n[appearance]\n# width comment\nwidth = 800\n";
    let out = apply(
        text,
        &ops(json!([
            {"path": ["general", "autostart"], "value": false},
            {"path": ["appearance", "width"], "value": 900}
        ])),
    )
    .unwrap();
    assert!(
        out.contains("# top") && out.contains("# mine") && out.contains("# width comment"),
        "{out}"
    );
    let l = load_str(&out);
    assert!(l.diagnostics.is_empty(), "{out}\n{:?}", l.diagnostics);
    assert!(!l.config.general.autostart);
    assert_eq!(l.config.appearance.width, 900);
    assert_eq!(l.config.general.hotkey.to_string(), "Alt+Space");
}

/// P2-N (edit.rs): Integrationseinträge als Inline-Array (gültiges TOML) lassen sich im
/// Einstellungsfenster nicht bearbeiten – jede Feldänderung scheitert.
#[test]
fn edit_field_of_inline_array_entry() {
    let text =
        "[integrations]\nservices = [{ name = \"a\", url = \"https://a.example.internal\" }]\n";
    assert_eq!(load_str(text).config.integrations.services.len(), 1);
    let out = apply(
        text,
        &ops(
            json!([{"path": ["integrations", "services", 0, "url"], "value": "https://b.example.internal"}]),
        ),
    );
    let out = out.expect("editing one field of an inline entry should work");
    assert_eq!(
        load_str(&out).config.integrations.services[0]
            .url
            .to_string(),
        "https://b.example.internal/"
    );
}

/// P2-N (edit.rs): Eine Datei mit CRLF-Zeilenenden (Notepad-Standard) wird beim Speichern
/// vollständig auf LF umgestellt – das Layout der übrigen Datei bleibt nicht erhalten.
#[test]
fn edit_keeps_crlf_line_endings() {
    let text = "version = 1\r\n\r\n[general]\r\nhotkey = \"Alt+Space\"\r\n";
    let out = apply(
        text,
        &ops(json!([
            {"path": ["general", "autostart"], "value": false},
            {"path": ["appearance", "width"], "value": 900}
        ])),
    )
    .unwrap();
    let lone_lf = out.replace("\r\n", "").contains('\n');
    assert!(
        out.contains("\r\n") && !lone_lf,
        "line endings changed: {out:?}"
    );
}

/// P2-N (edit.rs): Die Prüfung vor dem Schreiben vergleicht nur die Anzahl der Fehler. Wer einen
/// alten Fehler behebt und dabei einen neuen einführt, speichert eine ungültige Einstellung –
/// `docs/settings.md` sagt „a change that would make the configuration invalid is not saved“.
#[test]
fn save_refuses_a_new_error_even_if_another_is_fixed() {
    // Vorbedingung: beide Werte erzeugen je einen Fehler.
    let bad_hotkey = load_str("[general]\nhotkey = \"Banana\"\n");
    assert_eq!(
        bad_hotkey
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count(),
        1,
        "{:?}",
        bad_hotkey.diagnostics
    );
    let bad_url = load_str("[[integrations.services]]\nname = \"x\"\nurl = \"notaurl\"\n");
    assert!(
        bad_url
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error),
        "{:?}",
        bad_url.diagnostics
    );

    let path = temp_file("swap");
    std::fs::write(&path, "[general]\nhotkey = \"Banana\"\n").unwrap();
    let result = save(
        &path,
        &ops(json!([
            {"path": ["general", "hotkey"], "value": "Ctrl+Space"},
            {"path": ["integrations", "services", 0], "value": {"name": "x", "url": "notaurl"}}
        ])),
    );
    let written = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert!(
        matches!(result, Err(EditError::Invalid(_))),
        "saved although the change adds an error:\n{written}"
    );
}

/// Ein Speichern legt `scry.toml.bak` an, lässt keine `.tmp` zurück und weist kaputtes TOML ab.
#[test]
fn save_backup_and_broken_file() {
    let path = temp_file("bak");
    std::fs::write(&path, "# c\nversion = 1\n").unwrap();
    save(
        &path,
        &ops(json!([{"path": ["general", "autostart"], "value": false}])),
    )
    .unwrap();
    let dir = path.parent().unwrap().to_path_buf();
    assert_eq!(
        std::fs::read_to_string(dir.join("scry.toml.bak")).unwrap(),
        "# c\nversion = 1\n"
    );
    assert!(!dir.join("scry.toml.tmp").exists());
    std::fs::write(&path, "[general\n").unwrap();
    assert!(matches!(
        save(
            &path,
            &ops(json!([{"path": ["general", "autostart"], "value": true}]))
        ),
        Err(EditError::Parse(_))
    ));
    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------------------------
// scry-net: Restpfad zu P1v2-M1 / P1-M2
// ---------------------------------------------------------------------------------------------

/// Nachprüfung P1v2-M1/P1-M2 am Restpfad `client.rs:266`: Fehler beim Bauen der Anfrage laufen
/// nicht durch `scrub`; reqwest 0.13 nimmt die URL (samt Query) aber nicht in den Text auf.
#[tokio::test]
async fn net_builder_error_does_not_contain_the_query_secret() {
    let base: scry_config::HttpUrl = "http://127.0.0.1:9/api".parse().unwrap();
    let options = scry_net::HttpOptions {
        retry: scry_net::RetryPolicy::NONE,
        ..scry_net::HttpOptions::default()
    };
    let h = scry_net::Http::new("Test", base, &options).unwrap();
    let rb = h
        .get("items?api_key=SuperSecretQueryValue42")
        .unwrap()
        .header("X-Bad", "line\nbreak");
    let err = h.send(rb).await.unwrap_err().to_string();
    assert!(!err.contains("SuperSecretQueryValue42"), "{err}");
}

// ---------------------------------------------------------------------------------------------
// scry-win: Hotkey
// ---------------------------------------------------------------------------------------------

/// P2-N (hotkey.rs:135-142): Scheitert die Registrierung einer neuen Kombination (von einem
/// anderen Programm belegt), ist die bisherige schon abgemeldet – Scry hat dann gar keinen Hotkey.
#[test]
fn failed_reregistration_keeps_the_previous_hotkey() {
    use scry_win::hotkey::{HotkeyError, HotkeyManager};
    let old: scry_config::Hotkey = "Ctrl+Alt+Shift+F23".parse().unwrap();
    let taken: scry_config::Hotkey = "Ctrl+Alt+Shift+F22".parse().unwrap();
    let scry = HotkeyManager::start(|_| {}).unwrap();
    let other = HotkeyManager::start(|_| {}).unwrap();
    scry.register(1, old).unwrap();
    other.register(1, taken).unwrap();
    // Nutzer wählt eine belegte Kombination:
    assert!(matches!(
        scry.register(1, taken),
        Err(HotkeyError::InUse(_))
    ));
    // Die alte Kombination sollte weiter Scry gehören.
    let still_ours = matches!(other.register(2, old), Err(HotkeyError::InUse(_)));
    drop(other);
    drop(scry);
    assert!(
        still_ours,
        "the previous hotkey was released although the new one failed"
    );
}
