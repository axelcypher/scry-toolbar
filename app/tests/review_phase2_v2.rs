//! Reviewer-Tests Phase 2, Versuch 2 (Rust).
//!
//! Übernommen nach der Behebung der Befunde: Inhalt unverändert, nur das Präfix `befund_` ist
//! entfernt (die Tests bestehen jetzt).
//!
//! Gehört nach: `app/tests/review_phase2_v2.rs` (Integrationstest des Pakets `scry-app`; dort
//! stehen `scry-config`, `scry-core` und `serde_json` als Abhängigkeiten zur Verfügung).
//! Ausführen: Datei dorthin kopieren, `cargo test -p scry-app --test review_phase2_v2`, danach
//! wieder entfernen. Die App bettet `ui/dist` ein (vorher `cd ui; npm ci; npm run build`).
//!
//! Die früheren `befund_`-Tests beschreiben das ERWARTETE Verhalten und schlagen mit dem Stand
//! 0282eeb fehl; sie belegen Befunde in `docs/reviews/phase-2-attempt-2.md`. Die übrigen Tests
//! sichern Verhalten ab, das bereits stimmt (Nachprüfung der Behebungen aus Versuch 1).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use scry_config::edit::{apply, read, revision, save, save_if_unchanged};
use scry_config::{EditError, EditOp, Severity, load_str};
use serde_json::json;

fn ops(v: serde_json::Value) -> Vec<EditOp> {
    serde_json::from_value(v).unwrap()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p2v2-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn errors(text: &str) -> Vec<String> {
    load_str(text)
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(ToString::to_string)
        .collect()
}

// ---------------------------------------------------------------------------------------------
// scry-config: Editieren von Inline-Einträgen (Nachprüfung P2-N4a)
// ---------------------------------------------------------------------------------------------

/// P2v2-M1: Leert man im Einstellungsfenster ein optionales Feld eines Inline-Eintrags
/// (`services = [{ … }]`), schickt `diff.ts` eine Entfernen-Operation ohne Wert. `edit::remove`
/// kennt für Inline-Arrays nur das Entfernen ganzer Elemente; ein Schlüssel darin wird still
/// übergangen. `save` meldet trotzdem Erfolg, die Oberfläche zeigt „Gespeichert“, die Datei bleibt
/// unverändert.
#[test]
fn clearing_a_field_of_an_inline_entry_is_saved() {
    let text = "[integrations]\nservices = [{ name = \"a\", url = \"https://a.example.internal\", description = \"old\" }]\n";
    assert_eq!(
        load_str(text).config.integrations.services[0]
            .description
            .as_deref(),
        Some("old")
    );
    let clear = ops(json!([{"path": ["integrations", "services", 0, "description"]}]));

    let dir = temp_dir("inline-remove");
    let path = dir.join("scry.toml");
    std::fs::write(&path, text).unwrap();
    let result = save(&path, &clear);
    let written = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        load_str(&written).config.integrations.services[0].description,
        None,
        "save reported success but the field is still there:\n{written}"
    );
}

/// Gegenprobe: Dieselbe Entfernung in der Tabellenschreibweise `[[integrations.services]]` wirkt.
#[test]
fn clearing_a_field_of_a_table_entry_works() {
    let text = "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\ndescription = \"old\" # c\n";
    let out = apply(
        text,
        &ops(json!([{"path": ["integrations", "services", 0, "description"]}])),
    )
    .unwrap();
    assert_eq!(
        load_str(&out).config.integrations.services[0].description,
        None,
        "{out}"
    );
}

/// Nachprüfung P2-N4a: verschachtelte Werte in Inline-Einträgen setzen, ein ganzes Element
/// entfernen und die Inline-Schreibweise samt Kommentar behalten.
#[test]
fn inline_entries_nested_values_and_element_removal() {
    let text = "[integrations]\nservices = [{ name = \"a\", url = \"https://a.example.internal\", health = { path = \"/x\" } }, { name = \"b\", url = \"https://b.example.internal\" }] # keep\n";
    let out = apply(
        text,
        &ops(json!([
            {"path": ["integrations", "services", 0, "health", "path"], "value": "/health"},
            {"path": ["integrations", "services", 1]}
        ])),
    )
    .unwrap();
    assert!(errors(&out).is_empty(), "{out}\n{:?}", errors(&out));
    let services = load_str(&out).config.integrations.services;
    assert_eq!(services.len(), 1, "{out}");
    assert_eq!(services[0].health.path.as_deref(), Some("/health"));
    assert!(out.contains("services = [{"), "stays inline: {out}");
    assert!(out.contains("# keep"), "{out}");
}

// ---------------------------------------------------------------------------------------------
// scry-config: Revisionen und Lesefehler (Nachprüfung P2-M8, neuer Befund)
// ---------------------------------------------------------------------------------------------

/// Nachprüfung P2-M8: Jede Änderung der Datei ergibt eine neue Revision; nach einem Speichern
/// ist die alte Revision veraltet, ein zweites Speichern mit ihr wird abgelehnt.
#[test]
fn revisions_detect_every_change_including_the_own_save() {
    assert_ne!(revision("a = 1\n"), revision("a = 1\r\n"));
    assert_ne!(revision("a = 1\n"), revision("a = 2\n"));
    let dir = temp_dir("revision");
    let path = dir.join("scry.toml");
    assert_eq!(
        revision(""),
        revision(&read(&path).unwrap()),
        "missing file"
    );
    std::fs::write(&path, "version = 1\n").unwrap();
    let seen = revision(&read(&path).unwrap());
    let op = ops(json!([{"path": ["appearance", "width"], "value": 900}]));
    save_if_unchanged(&path, &op, Some(&seen)).unwrap();
    let again = save_if_unchanged(&path, &op, Some(&seen));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(matches!(again, Err(EditError::Conflict)), "{again:?}");
}

/// P2v2-N6: `edit::read` meldet einen Lesefehler als `EditError::Io`, dessen Text „cannot write
/// …“ lautet. Er erscheint so im Toast nach `>reload` („Die Konfigurationsdatei kann nicht
/// gelesen werden: cannot write …“) und als Fehler von `settings_load`.
#[test]
fn a_read_failure_is_not_called_a_write_failure() {
    let dir = temp_dir("read-failure");
    // Ein Ordner an der Stelle der Datei: Lesen scheitert, aber nicht mit "nicht gefunden".
    let path = dir.join("scry.toml");
    std::fs::create_dir_all(&path).unwrap();
    let err = read(&path).unwrap_err();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(err.code(), "io");
    let text = err.to_string();
    assert!(!text.contains("cannot write"), "{text}");
}

// ---------------------------------------------------------------------------------------------
// App: Befehle und Fensterrechte (Nachprüfung P2-M2)
// ---------------------------------------------------------------------------------------------

fn quoted_in(text: &str, start: &str, end: &str) -> BTreeSet<String> {
    let from = text.find(start).unwrap() + start.len();
    let to = from + text[from..].find(end).unwrap();
    text[from..to]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

fn granted(capability: &serde_json::Value) -> BTreeSet<String> {
    capability["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p.as_str()?.strip_prefix("allow-"))
        .map(|c| c.replace('-', "_"))
        .collect()
}

/// Nachprüfung P2-M2: Die Befehlsliste in `build.rs` deckt sich mit `generate_handler!`, jeder
/// Befehl ist genau den Fenstern freigegeben, die ihn brauchen, und der Launcher erreicht weder
/// Zugangsdaten noch Konfiguration, Zertifikate, Vault, Audit-Log oder Dateien.
#[test]
fn every_command_is_granted_only_where_it_is_needed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let build = std::fs::read_to_string(dir.join("build.rs")).unwrap();
    let declared = quoted_in(&build, "const COMMANDS", "];");
    let lib = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    let from = lib.find("generate_handler![").unwrap();
    let to = from + lib[from..].find("])").unwrap();
    // Entries are module paths (`commands::search`, `updates::update_status`); the command is
    // the last segment.
    let handled: BTreeSet<String> = lib[from + "generate_handler![".len()..to]
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| entry.rsplit("::").next().unwrap().to_owned())
        .collect();
    assert_eq!(declared, handled, "build.rs and generate_handler! differ");

    let cap = |name: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(dir.join("capabilities").join(name)).unwrap())
            .unwrap()
    };
    let launcher = cap("launcher.json");
    let settings = cap("settings.json");
    assert_eq!(launcher["windows"], json!(["launcher"]));
    assert_eq!(settings["windows"], json!(["settings"]));
    let l = granted(&launcher);
    let s = granted(&settings);
    let all: BTreeSet<String> = l.union(&s).cloned().collect();
    assert_eq!(all, declared, "a command is granted to no window");
    for sensitive in [
        "settings_load",
        "settings_save",
        "secrets_list",
        "secrets_set",
        "secrets_delete",
        "vault_health",
        "integration_check",
        "certificate_inspect",
        "audit_entries",
        "history_clear",
        "config_reload",
        "open_location",
    ] {
        assert!(!l.contains(sensitive), "launcher may call {sensitive}");
    }
    // Only Scry's own commands and events, no window/webview/app plugin permissions.
    for p in launcher["permissions"].as_array().unwrap() {
        let p = p.as_str().unwrap();
        assert!(p.starts_with("allow-") || p == "core:event:default", "{p}");
    }
}

// ---------------------------------------------------------------------------------------------
// scry-core: Plattformfehler als Codes (Nachprüfung P2-M6)
// ---------------------------------------------------------------------------------------------

/// Nachprüfung P2-M6: Plattformfehler kommen als Code (plus Ziel/Windows-Text) in der
/// Oberfläche an; ein leerer Windows-Text wird weggelassen.
#[test]
fn platform_errors_reach_the_interface_as_codes() {
    use scry_core::{ExecError, PlatformError, PlatformErrorKind};
    let v = serde_json::to_value(ExecError::Platform(PlatformError::new(
        PlatformErrorKind::ClipboardBusy,
    )))
    .unwrap();
    assert_eq!(v["error"], "platform");
    assert_eq!(v["code"], "clipboard-busy");
    assert!(
        v.get("target").is_none() && v.get("detail").is_none(),
        "{v}"
    );
    let v = serde_json::to_value(ExecError::Platform(
        PlatformError::failed("  ").with_target("C:/x.exe"),
    ))
    .unwrap();
    assert_eq!(v["code"], "failed");
    assert_eq!(v["target"], "C:/x.exe");
    assert!(v.get("detail").is_none(), "{v}");
}
