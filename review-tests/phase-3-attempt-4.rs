//! Reviewer-Tests Phase 3, Versuch 4 (Nachtrag, Rust).
//!
//! Gehört nach: `app/tests/review_phase3_v4.rs` (Integrationstest des Pakets `scry-app`; dort
//! stehen `scry-config`, `scry-local`, `scry-win` und `serde_json` als Abhängigkeiten zur
//! Verfügung). Ausführen: Datei dorthin kopieren, `cargo test -p scry-app --test
//! review_phase3_v4`, danach wieder entfernen. Die App bettet `ui/dist` ein (vorher `cd ui;
//! npm ci; npm run build`).
//!
//! Geprüfter Stand: `6bf841b`. Die Tests sichern die Behebung von P3v3-N1, N2, N3 und N5 an
//! Stellen ab, die die übernommenen Tests aus Versuch 3 nicht berühren: eine Zahl statt eines
//! Texts zwischen den Maschinen, eine Liste nur aus Texten, Keyword-Kollisionen von
//! Integrationen nach einer übersprungenen Integration, Schreibweisen desselben Vault-Ordners
//! und ein erkannter Vault, der auch eingetragen ist.
//!
//! Mit `#[ignore]` markiert (Ausführen mit `-- --ignored --nocapture`, einzeln):
//! * `live_everything_answers`: braucht ein laufendes Everything (voidtools) mit IPC-Fenster
//!   und prüft, dass es wirklich antwortet (die Live-Tests in `everything.rs` und
//!   `files_win.rs` bestehen auch mit einer leeren Antwort).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use scry_config::{EditError, EditOp, load_str};
use serde_json::json;

fn ops(v: serde_json::Value) -> Vec<EditOp> {
    serde_json::from_value(v).unwrap()
}

fn keywords(text: &str) -> Vec<String> {
    load_str(text)
        .config
        .web
        .engines
        .iter()
        .map(|e| e.keyword.clone())
        .collect()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p3v4-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Speichert und liefert Ergebnis und Dateiinhalt danach; räumt die Datei weg.
fn saved(name: &str, text: &str, operations: serde_json::Value) -> (Result<(), EditError>, String) {
    let dir = temp_dir(name);
    let file = dir.join("scry.toml");
    std::fs::write(&file, text).unwrap();
    let result = scry_config::edit::save(&file, &ops(operations)).map(|_| ());
    let out = std::fs::read_to_string(&file).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (result, out)
}

const DDG_INLINE: &str =
    "{ keyword = \"ddg\", name = \"DuckDuckGo\", url = \"https://duckduckgo.com/?q={query}\" }";
const SP_INLINE: &str = "{ keyword = \"sp\", name = \"Startpage\", url = \"https://www.startpage.com/do/search?q={query}\" }";

// ---------------------------------------------------------------------------------------------
// P3v3-N1: Einträge, die keine Tabellen sind
// ---------------------------------------------------------------------------------------------

/// Eine Zahl statt eines Texts zwischen zwei Maschinen: „sp entfernen“ (Index 1 im Fenster)
/// entfernt sp, die Zahl bleibt stehen; die Meldung nennt den Platz der Zahl in der Datei.
#[test]
fn a_number_among_engines_keeps_the_positions() {
    let text = format!("[web]\nengines = [\n  {DDG_INLINE},\n  5,\n  {SP_INLINE},\n]\n");
    let l = load_str(&text);
    assert_eq!(keywords(&text), ["ddg", "sp"]);
    assert!(
        l.diagnostics.iter().any(|d| d.path == "web.engines[1]"),
        "{:?}",
        l.diagnostics
    );
    let (result, out) = saved("number", &text, json!([{"path": ["web", "engines", 1]}]));
    result.unwrap();
    assert_eq!(keywords(&out), ["ddg"], "{out}");
    assert!(out.contains("  5,"), "{out}");
}

/// Zwei kaputte Einträge vor der ersten Maschine (ein Text und eine Tabelle ohne `name`): die
/// Meldungen nennen 0 und 1, das Bearbeiten der gezeigten Maschine trifft Index 2.
#[test]
fn a_text_and_a_broken_table_before_the_first_engine() {
    let text = format!(
        "[web]\nengines = [\n  \"oops\",\n  {{ keyword = \"x\", url = \"https://example.internal/?q={{query}}\" }},\n  {DDG_INLINE},\n]\n"
    );
    let l = load_str(&text);
    assert_eq!(keywords(&text), ["ddg"]);
    assert_eq!(l.positions.file_index("web.engines", 0), 2);
    let paths: Vec<&str> = l.diagnostics.iter().map(|d| d.path.as_str()).collect();
    assert!(paths.contains(&"web.engines[0]"), "{paths:?}");
    assert!(
        paths.iter().any(|p| p.starts_with("web.engines[1]")),
        "{paths:?}"
    );
    let (result, out) = saved(
        "text-and-table",
        &text,
        json!([{"path": ["web", "engines", 0, "name"], "value": "Ente"}]),
    );
    result.unwrap();
    let after = load_str(&out).config.web.engines;
    assert_eq!(after.len(), 1, "{out}");
    assert_eq!(
        (after[0].keyword.as_str(), after[0].name.as_str()),
        ("ddg", "Ente"),
        "{out}"
    );
    assert!(out.contains("\"oops\""), "{out}");
    assert!(out.contains("keyword = \"x\""), "{out}");
}

/// Eine Liste nur aus Texten: Gezeigt wird keine Maschine. Wer eine hinzufügt, darf den Text
/// nicht stillschweigend überschreiben; abgelehnt werden oder anhängen ist beides in Ordnung.
#[test]
fn adding_an_engine_to_a_list_of_texts_only() {
    let text = "[web]\nengines = [\"oops\"]\n";
    assert!(keywords(text).is_empty());
    let (result, out) = saved(
        "texts-only",
        text,
        json!([{"path": ["web", "engines", 0], "value": {
            "keyword": "ddg", "name": "DuckDuckGo", "url": "https://duckduckgo.com/?q={query}"
        }}]),
    );
    println!("Ergebnis: {result:?}\nDatei danach:\n{out}");
    match result {
        Ok(()) => assert!(out.contains("oops"), "der Text wurde überschrieben:\n{out}"),
        Err(_) => assert_eq!(out, text, "abgelehnt, aber die Datei ist verändert"),
    }
}

// ---------------------------------------------------------------------------------------------
// P3v3-N2: Plätze in der Datei für Integrationen
// ---------------------------------------------------------------------------------------------

/// Eine übersprungene Integration (falsche URL), danach zwei mit demselben Keyword: Die Warnung
/// nennt den Platz der zweiten in der Datei (2), und die Zeile zeigt auf ihr Keyword.
#[test]
fn keyword_collision_after_a_skipped_integration() {
    let text = "[[integrations.services]]\nname = \"b\"\nurl = \"ftp://b.example.internal\"\n\n[[integrations.services]]\nname = \"c\"\nurl = \"https://c.example.internal\"\nkeyword = \"kk\"\n\n[[integrations.services]]\nname = \"d\"\nurl = \"https://d.example.internal\"\nkeyword = \"kk\"\n";
    let l = load_str(text);
    let warning = l
        .diagnostics
        .iter()
        .find(|d| d.code == Some("keyword-shared-entry"))
        .unwrap_or_else(|| panic!("Warnung fehlt: {:?}", l.diagnostics));
    assert_eq!(
        warning.path, "integrations.services[2].keyword",
        "{warning:?}"
    );
    assert_eq!(warning.line, Some(13), "{warning:?}");
}

// ---------------------------------------------------------------------------------------------
// P3v3-N3: derselbe Vault-Ordner
// ---------------------------------------------------------------------------------------------

fn vault_dir(name: &str) -> PathBuf {
    let dir = temp_dir(name);
    std::fs::write(dir.join("Notiz.md"), "# Notiz\nInhalt").unwrap();
    dir
}

fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> Duration {
    let started = Instant::now();
    while !done() && started.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(50));
    }
    started.elapsed()
}

fn vaults_of(paths: &[PathBuf], appdata: Option<PathBuf>) -> Vec<(String, PathBuf, usize)> {
    let settings = scry_config::Obsidian {
        auto_detect: appdata.is_some(),
        vaults: paths
            .iter()
            .map(|p| scry_config::ObsidianVault {
                path: p.clone(),
                name: None,
            })
            .collect(),
        ..scry_config::Obsidian::default()
    };
    let p = scry_local::ObsidianProvider::start(&settings, appdata, true);
    wait_until(Duration::from_secs(10), || p.is_ready());
    std::thread::sleep(Duration::from_millis(300));
    p.vaults()
}

/// Groß-/Kleinschreibung, Schrägstriche und ein Trenner am Ende: derselbe Ordner, einmal
/// indexiert.
#[test]
fn spellings_of_the_same_vault_folder() {
    let local = vault_dir("spellings");
    let s = local.to_string_lossy().into_owned();
    let paths = vec![
        local.clone(),
        PathBuf::from(s.to_uppercase()),
        PathBuf::from(format!("{}\\", s.replace('\\', "/"))),
    ];
    let vaults = vaults_of(&paths, None);
    let _ = std::fs::remove_dir_all(&local);
    assert_eq!(vaults.len(), 1, "{vaults:?}");
    assert_eq!(vaults[0].2, 1);
}

/// Ein eingetragener Vault, den Obsidian auch kennt (in anderer Schreibweise): einmal, unter
/// dem eingetragenen Pfad.
#[test]
fn a_configured_vault_that_is_also_detected() {
    let local = vault_dir("detected");
    let appdata = temp_dir("detected-appdata");
    std::fs::create_dir_all(appdata.join("obsidian")).unwrap();
    let upper = local.to_string_lossy().to_uppercase();
    std::fs::write(
        appdata.join("obsidian").join("obsidian.json"),
        serde_json::to_string(&json!({"vaults": {"abc": {"path": upper}}})).unwrap(),
    )
    .unwrap();
    let vaults = vaults_of(std::slice::from_ref(&local), Some(appdata.clone()));
    let _ = std::fs::remove_dir_all(&local);
    let _ = std::fs::remove_dir_all(&appdata);
    assert_eq!(vaults.len(), 1, "{vaults:?}");
    assert_eq!(vaults[0].1, local);
}

// ---------------------------------------------------------------------------------------------
// P3v2-N5 / P3v3-N5: Everything live
// ---------------------------------------------------------------------------------------------

fn is_explorer(p: &Path) -> bool {
    p.file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("explorer.exe"))
}

/// Gegen ein laufendes Everything: Es antwortet wirklich (nicht nur leer), mit absoluten Pfaden,
/// Größe und Datum, hält die Höchstzahl ein, eine Suche ohne Treffer ist leer und kein Fehler,
/// und viele Abfragen nacheinander behalten ihre eigenen Antworten.
#[test]
#[ignore = "braucht ein laufendes Everything"]
fn live_everything_answers() {
    use scry_local::FileIndex;
    assert!(
        scry_win::everything::is_running(),
        "kein IPC-Fenster von Everything gefunden"
    );
    let e = scry_win::everything::Everything::start().unwrap();
    let started = Instant::now();
    let found = e.query("explorer.exe", 20, Duration::from_secs(3)).unwrap();
    let took = started.elapsed();
    println!("{} Treffer für explorer.exe in {took:?}", found.len());
    assert!(!found.is_empty(), "Everything antwortet leer");
    assert!(found.iter().all(|f| f.path.is_absolute()), "{found:?}");
    let explorer = found
        .iter()
        .find(|f| is_explorer(&f.path) && !f.folder)
        .unwrap_or_else(|| panic!("explorer.exe fehlt: {found:?}"));
    assert!(explorer.size.is_some_and(|s| s > 0), "{explorer:?}");
    assert!(explorer.modified.is_some(), "{explorer:?}");

    let many = e.query("ext:dll", 5, Duration::from_secs(3)).unwrap();
    assert_eq!(many.len(), 5, "Höchstzahl: {}", many.len());

    let none = e
        .query(
            "scry-review-gibt-es-nicht-7f3a9c",
            5,
            Duration::from_secs(3),
        )
        .unwrap();
    assert!(none.is_empty(), "{none:?}");

    // Abwechselnde Abfragen: jede bekommt ihre eigene Antwort (Kennungen je Abfrage).
    for i in 0..30 {
        let hits = if i % 2 == 0 {
            e.query("explorer.exe", 5, Duration::from_secs(3)).unwrap()
        } else {
            e.query(
                "scry-review-gibt-es-nicht-7f3a9c",
                5,
                Duration::from_secs(3),
            )
            .unwrap()
        };
        if i % 2 == 0 {
            assert!(
                hits.iter().any(|h| is_explorer(&h.path)),
                "Runde {i}: {hits:?}"
            );
        } else {
            assert!(hits.is_empty(), "Runde {i}: {hits:?}");
        }
    }

    // Über die Dateisuche von scry-local.
    let index = scry_local::EverythingIndex::new();
    let hits = index.search("explorer.exe", 5).unwrap();
    assert!(hits.iter().any(|h| is_explorer(&h.path)), "{hits:?}");
}

// ---------------------------------------------------------------------------------------------
// P3v3-N5: Watcher der Anwendungen
// ---------------------------------------------------------------------------------------------

/// Zählt, wie oft die Anwendungen gelesen werden; beobachtet wird nur der Testordner.
struct Counting {
    loads: std::sync::atomic::AtomicUsize,
}

impl scry_local::AppCatalog for Counting {
    fn load(&self, _extra: &[PathBuf]) -> Vec<scry_local::apps::App> {
        self.loads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Vec::new()
    }
}

/// Startet den Provider auf `dir`, wartet das erste Lesen ab, führt `change` aus und liefert,
/// wie oft danach neu gelesen wurde.
fn reloads_after(dir: &Path, change: impl FnOnce()) -> usize {
    use std::sync::atomic::Ordering;
    let catalog = std::sync::Arc::new(Counting {
        loads: std::sync::atomic::AtomicUsize::new(0),
    });
    let settings = scry_config::Apps {
        extra_folders: vec![dir.to_path_buf()],
        ..scry_config::Apps::default()
    };
    let provider = scry_local::AppsProvider::start(catalog.clone(), &settings, true);
    wait_until(Duration::from_secs(5), || {
        catalog.loads.load(Ordering::SeqCst) >= 1
    });
    // Der Watcher braucht einen Moment, bis er steht.
    std::thread::sleep(Duration::from_millis(700));
    let before = catalog.loads.load(Ordering::SeqCst);
    change();
    // SETTLE (2 s) plus Lesen.
    std::thread::sleep(Duration::from_millis(4500));
    let after = catalog.loads.load(Ordering::SeqCst);
    drop(provider);
    after - before
}

/// Ein Ordner mit Punkt im Namen wird umbenannt: Die Liste wird neu gelesen (Behebung von N5).
#[test]
fn renaming_a_folder_with_a_dot_reads_the_list_again() {
    let dir = temp_dir("apps-dot");
    std::fs::create_dir_all(dir.join("App 2.1")).unwrap();
    let n = reloads_after(&dir, || {
        std::fs::rename(dir.join("App 2.1"), dir.join("App 2.2")).unwrap();
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert!(n >= 1, "nicht neu gelesen");
}

/// Gegenprobe: Eine Protokolldatei entsteht und verschwindet; nichts wird neu gelesen.
#[test]
fn a_log_file_coming_and_going_changes_nothing() {
    let dir = temp_dir("apps-log");
    let n = reloads_after(&dir, || {
        std::fs::write(dir.join("tool.log"), "x").unwrap();
        std::fs::remove_file(dir.join("tool.log")).unwrap();
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(n, 0);
}

/// Ein Programm in einem zusätzlichen Ordner aktualisiert sich und löscht eine alte DLL. Eine
/// DLL ist keine Anwendung; seit `6bf841b` zählt aber jede gelöschte Datei, deren Endung nicht
/// in `noise` steht, als möglicher Ordner (`apps.rs:55`, `!p.exists()`), und die Liste wird neu
/// gelesen.
#[test]
fn befund_a_removed_dll_does_not_read_the_list_again() {
    let dir = temp_dir("apps-dll");
    std::fs::create_dir_all(dir.join("Tool")).unwrap();
    std::fs::write(dir.join("Tool").join("old.dll"), "x").unwrap();
    let n = reloads_after(&dir, || {
        std::fs::remove_file(dir.join("Tool").join("old.dll")).unwrap();
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(n, 0, "eine gelöschte DLL hat die Liste neu lesen lassen");
}

/// Sicheres Speichern einer Einstellungsdatei (schreiben unter neuem Namen, dann umbenennen),
/// wie es viele Programme tun: Der alte Name `settings.json.new` existiert danach nicht mehr und
/// zählt deshalb als umbenannter Ordner.
#[test]
fn befund_saving_settings_by_renaming_does_not_read_the_list_again() {
    let dir = temp_dir("apps-rename");
    std::fs::create_dir_all(dir.join("Tool")).unwrap();
    let n = reloads_after(&dir, || {
        let new = dir.join("Tool").join("settings.json.new");
        std::fs::write(&new, "{}").unwrap();
        std::fs::rename(&new, dir.join("Tool").join("settings.json")).unwrap();
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(n, 0, "sicheres Speichern hat die Liste neu lesen lassen");
}
