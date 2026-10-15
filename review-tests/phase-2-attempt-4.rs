//! Reviewer-Tests Phase 2, Nachtrag (Versuch 4), Rust.
//!
//! Gehört nach: `app/tests/review_phase2_v4.rs` (Integrationstest des Pakets `scry-app`; dort
//! stehen `scry-config` und `serde_json` als Abhängigkeiten zur Verfügung).
//! Ausführen: Datei dorthin kopieren, `cargo test -p scry-app --test review_phase2_v4`, danach
//! wieder entfernen. Die App bettet `ui/dist` ein (vorher `cd ui; npm ci; npm run build`).
//!
//! Alle Tests bestehen mit dem Stand ebd9475. Sie prüfen die Behebungen aus a8fa257 im Backend:
//! die Schema-Marke `x-empty-disables` (P2v3-M1), das Speichern eines leeren Keywords samt
//! Kommentaren, und dass Einträge von Listen aus Tabellen Tabellen bleiben, auch über `save` und
//! bei leeren oder verschachtelten Listen (P2v3-N3).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use scry_config::edit::{apply, save};
use scry_config::{EditError, EditOp, json_schema, load_str};
use serde_json::{Value, json};

fn ops(v: Value) -> Vec<EditOp> {
    serde_json::from_value(v).unwrap()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p2v4-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Speichert `op` in eine Datei mit `text`; liefert Ergebnis, neuen Inhalt und ob es eine `.bak`
/// gibt.
fn saved_with(name: &str, text: &str, op: Value) -> (Result<(), EditError>, String, bool) {
    let dir = temp_dir(name);
    let path = dir.join("scry.toml");
    std::fs::write(&path, text).unwrap();
    let result = save(&path, &ops(op)).map(|_| ());
    let out = std::fs::read_to_string(&path).unwrap();
    let bak = dir.join("scry.toml.bak").exists();
    let _ = std::fs::remove_dir_all(&dir);
    (result, out, bak)
}

/// Alle Stellen des Schemas mit dem Schlüssel `key`, als Pfad aus Schlüsseln.
fn marked(v: &Value, key: &str, path: &mut Vec<String>, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                if k == key {
                    out.push(path.join("/"));
                }
                path.push(k.clone());
                marked(child, key, path, out);
                path.pop();
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                path.push(i.to_string());
                marked(child, key, path, out);
                path.pop();
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------------
// Nachprüfung P2v3-M1
// ---------------------------------------------------------------------------------------------

#[test]
fn only_the_fallback_is_marked_as_empty_disables() {
    let schema = json_schema();
    let mut out = Vec::new();
    marked(&schema, "x-empty-disables", &mut Vec::new(), &mut out);
    assert_eq!(out, vec!["$defs/Search/properties/fallback".to_owned()]);
    let fallback = &schema["$defs"]["Search"]["properties"]["fallback"];
    assert_eq!(fallback["x-empty-disables"], json!(true));
    assert_eq!(fallback["default"], json!("g"));
    // Die eingecheckte Schema-Datei ist auf demselben Stand (die Oberfläche liest sie im Test).
    let file = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../schema/scry.schema.json"),
    )
    .unwrap();
    let file: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(
        file["$defs"]["Search"]["properties"]["fallback"]["x-empty-disables"],
        json!(true)
    );
}

#[test]
fn an_empty_fallback_is_written_with_comments_kept_and_read_back() {
    let text = "# my settings\n[search]\n# the web search when nothing matches\nfallback = \"ddg\"\ntimeout = \"2s\" # quick\n";
    let (result, out, bak) = saved_with(
        "fallback-off",
        text,
        json!([{"path": ["search", "fallback"], "value": ""}]),
    );
    result.unwrap();
    assert!(bak, "die vorige Datei bleibt als .bak");
    assert!(out.contains("# my settings\n"), "{out}");
    assert!(
        out.contains("# the web search when nothing matches\nfallback = \"\""),
        "{out}"
    );
    assert!(out.contains("timeout = \"2s\" # quick"), "{out}");
    let loaded = load_str(&out);
    assert_eq!(loaded.config.search.fallback, "");
    assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);

    // Noch einmal leer: nichts zu tun, nichts geschrieben.
    let (again, unchanged, bak) = saved_with(
        "fallback-off-again",
        &out,
        json!([{"path": ["search", "fallback"], "value": ""}]),
    );
    assert!(matches!(again, Err(EditError::Unchanged)), "{again:?}");
    assert_eq!(unchanged, out);
    assert!(!bak);
}

// ---------------------------------------------------------------------------------------------
// Nachprüfung P2v3-N3: Einträge von Listen aus Tabellen bleiben Tabellen
// ---------------------------------------------------------------------------------------------

#[test]
fn an_inline_entry_is_not_replaced_by_a_text_on_save() {
    let text = "[integrations]\nservices = [{ name = \"a\", url = \"https://a.example.internal\" }] # mine\n";
    let (result, out, bak) = saved_with(
        "inline-text",
        text,
        json!([{"path": ["integrations", "services", 0], "value": "x"}]),
    );
    assert!(
        matches!(&result, Err(EditError::Path { message, .. }) if message.contains("must be a table")),
        "{result:?}"
    );
    assert_eq!(out, text, "Datei unverändert");
    assert!(!bak);
}

#[test]
fn an_inline_entry_can_still_be_replaced_by_a_table() {
    let text = "[integrations]\nservices = [{ name = \"a\", url = \"https://a.example.internal\" }] # mine\n";
    let out = apply(
        text,
        &ops(json!([{"path": ["integrations", "services", 0], "value": {"name": "b", "url": "https://b.example.internal"}}])),
    )
    .unwrap();
    assert!(out.contains("# mine"), "{out}");
    let loaded = load_str(&out);
    assert_eq!(loaded.config.integrations.services.len(), 1);
    assert_eq!(loaded.config.integrations.services[0].name, "b");
}

#[test]
fn a_text_appended_to_an_empty_list_of_services_is_not_saved() {
    // Die leere Liste verrät `set` nicht, dass sie Tabellen hält; die Prüfung beim Speichern
    // fängt den falschen Typ dann ab.
    let text = "[integrations]\nservices = []\n";
    let (result, out, bak) = saved_with(
        "empty-inline",
        text,
        json!([{"path": ["integrations", "services", 0], "value": "x"}]),
    );
    assert!(result.is_err(), "{result:?}");
    assert_eq!(out, text, "Datei unverändert");
    assert!(!bak);
}

#[test]
fn a_table_put_into_a_list_of_texts_is_not_saved() {
    // Gegenrichtung: `tags` hält Texte. `apply` allein lässt eine Tabelle zu (gemischte Liste),
    // `save` lehnt das Ergebnis ab, weil der Eintrag dann nicht mehr lädt.
    let text = "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\ntags = [\"media\"]\n";
    let op = json!([{"path": ["integrations", "services", 0, "tags", 0], "value": {"k": "v"}}]);
    assert!(
        apply(text, &ops(op.clone())).is_ok(),
        "apply prüft das nicht"
    );
    let (result, out, bak) = saved_with("tags-table", text, op);
    assert!(matches!(&result, Err(EditError::Invalid(_))), "{result:?}");
    assert_eq!(out, text, "Datei unverändert");
    assert!(!bak);
}
