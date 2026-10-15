//! Reviewer-Tests Phase 3, Versuch 3 (Nachtrag, Rust).
//!
//! Gehört nach: `app/tests/review_phase3_v3.rs` (Integrationstest des Pakets `scry-app`; dort
//! stehen `scry-config`, `scry-local` und `serde_json` als Abhängigkeiten zur Verfügung).
//! Ausführen: Datei dorthin kopieren, `cargo test -p scry-app --test review_phase3_v3`, danach
//! wieder entfernen. Die App bettet `ui/dist` ein (vorher `cd ui; npm ci; npm run build`).
//!
//! Geprüfter Stand: `a5ffbe6`. Tests mit dem Präfix `befund_` beschreiben das ERWARTETE Verhalten
//! und schlagen mit diesem Stand fehl; sie belegen Befunde in `docs/reviews/phase-3-attempt-3.md`.
//! Die übrigen Tests sichern die Behebungen von P3v2-M1, N1, N2 und N3 an Stellen ab, die die
//! übernommenen Tests nicht berühren (beide Arten übersprungener Suchmaschinen zugleich,
//! Ablehnung ganzer Listen und Abschnitte, Zusammenspiel mit Integrationen, Verschieben,
//! viele Fehler, weitere Zahlenformen).
//!
//! Mit `#[ignore]` markiert (Ausführen mit `-- --ignored --nocapture`, einzeln):
//! * `changes_are_followed_while_a_share_is_still_checked`: braucht Netzwerk und nutzt die
//!   Adresse 192.0.2.1 (TEST-NET-1, RFC 5737, wird nicht geroutet; es wird keine Verbindung
//!   aufgebaut).
//! * `messung_loading_many_broken_engines`: gibt nur die Ladezeit aus.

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

/// Eine eigene Datei pro Test (die App hat `tempfile` nicht als Abhängigkeit).
fn temp_file(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p3v3-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("scry.toml");
    std::fs::write(&file, text).unwrap();
    file
}

fn remove_temp(file: &Path) {
    if let Some(dir) = file.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Speichert und liefert Ergebnis und Dateiinhalt danach; räumt die Datei weg.
fn saved(name: &str, text: &str, operations: serde_json::Value) -> (Result<(), EditError>, String) {
    let file = temp_file(name, text);
    let result = scry_config::edit::save(&file, &ops(operations)).map(|_| ());
    let out = std::fs::read_to_string(&file).unwrap();
    remove_temp(&file);
    (result, out)
}

/// Ohne `name`: das tolerante Laden lässt den Eintrag weg.
const BROKEN: &str =
    "[[web.engines]]\nkeyword = \"x\"\nurl = \"https://example.internal/?q={query}\"\n";
const G: &str = "[[web.engines]]\nkeyword = \"g\"\nname = \"Google\"\nurl = \"https://www.google.com/search?q={query}\"\n";
/// Doppeltes Keyword: `validate.rs` lässt den Eintrag weg.
const G_AGAIN: &str = "[[web.engines]]\nkeyword = \"g\"\nname = \"Again\"\nurl = \"https://example.internal/again?q={query}\"\n";
const DDG: &str = "[[web.engines]]\nkeyword = \"ddg\"\nname = \"DuckDuckGo\"\nurl = \"https://duckduckgo.com/?q={query}\"\n";
const SP: &str = "[[web.engines]]\nkeyword = \"sp\"\nname = \"Startpage\"\nurl = \"https://www.startpage.com/do/search?q={query}\"\n";
const SERVICES_SKIPPED: &str = "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\n\n[[integrations.services]]\nname = \"b\"\nurl = \"ftp://b.example.internal\"\n";

// ---------------------------------------------------------------------------------------------
// P3v2-M1: Positionen der Einträge
// ---------------------------------------------------------------------------------------------

/// Beide Arten zugleich: [x (Laden), g, g (Prüfung), sp]. Gezeigt werden [g, sp]. Die URL von sp
/// (Index 1 im Fenster) landet bei sp, nicht beim doppelten g. Die Meldungen nennen die Plätze in
/// der Datei (0 und 2), die Zeilen passen dazu.
#[test]
fn both_kinds_of_skipped_engines_at_once() {
    let text = format!("{BROKEN}{G}{G_AGAIN}{SP}");
    let l = load_str(&text);
    assert_eq!(keywords(&text), ["g", "sp"]);
    let paths: Vec<_> = l
        .diagnostics
        .iter()
        .map(|d| (d.path.as_str(), d.line))
        .collect();
    assert!(
        paths.iter().any(|(p, _)| p.starts_with("web.engines[0]")),
        "{paths:?}"
    );
    assert!(
        paths
            .iter()
            .any(|(p, line)| *p == "web.engines[2].keyword" && *line == Some(9)),
        "{paths:?}"
    );
    let url = "https://www.startpage.com/sp/search?query={query}";
    let (result, out) = saved(
        "both",
        &text,
        json!([{"path": ["web", "engines", 1, "url"], "value": url}]),
    );
    result.unwrap();
    let after = load_str(&out).config.web.engines;
    let sp = after.iter().find(|e| e.keyword == "sp").unwrap();
    assert_eq!(sp.url, url, "{out}");
    assert!(out.contains("https://example.internal/again"), "{out}");
    assert!(out.contains("keyword = \"x\""), "{out}");
}

/// Die ganze Liste, ihr Abschnitt oder die ganze Datei: Solange ein Eintrag verborgen ist, wird
/// das abgelehnt und die Datei bleibt unverändert.
#[test]
fn whole_list_section_or_file_is_refused_while_an_engine_is_hidden() {
    let text = format!("{BROKEN}{DDG}");
    for (i, op) in [
        json!([{"path": ["web", "engines"], "value": []}]),
        json!([{"path": ["web", "engines"]}]),
        json!([{"path": ["web"]}]),
        json!([{"path": [], "value": {}}]),
    ]
    .into_iter()
    .enumerate()
    {
        let (result, out) = saved(&format!("whole{i}"), &text, op.clone());
        assert!(
            matches!(
                result,
                Err(EditError::SkippedEntries { .. }) | Err(EditError::Path { .. })
            ),
            "{op}: {result:?}"
        );
        assert_eq!(out, text, "{op}: Datei verändert");
    }
    // Ein einzelner Eintrag und ein anderer Schlüssel des Abschnitts gehen weiter.
    let (result, out) = saved("single", &text, json!([{"path": ["web", "engines", 0]}]));
    result.unwrap();
    assert!(
        out.contains("keyword = \"x\"") && !out.contains("ddg"),
        "{out}"
    );
}

/// Ein verborgener Eintrag sperrt nur seine eigene Liste: Eine kaputte Integration hindert nicht
/// daran, die Liste der Suchmaschinen zu leeren, und umgekehrt.
#[test]
fn a_hidden_entry_blocks_only_its_own_list() {
    let text = format!("{SERVICES_SKIPPED}\n{DDG}");
    let (result, out) = saved(
        "only-own-a",
        &text,
        json!([{"path": ["web", "engines"], "value": []}]),
    );
    result.unwrap();
    assert!(keywords(&out).is_empty(), "{out}");
    assert!(out.contains("ftp://b.example.internal"), "{out}");

    let text = format!("{BROKEN}{DDG}\n{SERVICES_SKIPPED}");
    let (result, _) = saved(
        "only-own-b",
        &text,
        json!([{"path": ["integrations", "services"], "value": []}]),
    );
    assert!(
        matches!(result, Err(EditError::SkippedEntries { .. })),
        "{result:?}"
    );
    let text = format!(
        "{BROKEN}{DDG}\n[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\n"
    );
    let (result, out) = saved(
        "only-own-c",
        &text,
        json!([{"path": ["integrations", "services"], "value": []}]),
    );
    result.unwrap();
    assert!(out.contains("keyword = \"x\""), "{out}");
}

/// Verschieben im Fenster (feldweise Operationen an Index 0 und 1, wie `diff.ts` sie schickt)
/// nach einem übersprungenen Eintrag: [x, ddg, sp] wird zu [x, sp, ddg].
#[test]
fn moving_engines_after_a_skipped_one() {
    let text = format!("{BROKEN}{DDG}{SP}");
    let (result, out) = saved(
        "move",
        &text,
        json!([
            {"path": ["web", "engines", 0, "keyword"], "value": "sp"},
            {"path": ["web", "engines", 0, "name"], "value": "Startpage"},
            {"path": ["web", "engines", 0, "url"], "value": "https://www.startpage.com/do/search?q={query}"},
            {"path": ["web", "engines", 1, "keyword"], "value": "ddg"},
            {"path": ["web", "engines", 1, "name"], "value": "DuckDuckGo"},
            {"path": ["web", "engines", 1, "url"], "value": "https://duckduckgo.com/?q={query}"},
        ]),
    );
    result.unwrap();
    assert_eq!(keywords(&out), ["sp", "ddg"], "{out}");
    assert!(out.starts_with(BROKEN), "{out}");
}

/// Eine Inline-Liste darf Einträge verschiedener Typen haben. Ein Text zwischen zwei Maschinen
/// wird beim Laden weggelassen; gezeigt werden [ddg, sp]. Weil der Eintrag keine Tabelle ist,
/// merkt sich `load_tolerant` seine Position nicht (`load.rs:633`), und „sp entfernen“ (Index 1)
/// entfernt den Text. Das Fenster meldet „Gespeichert“, sp bleibt.
#[test]
fn befund_a_non_table_entry_among_engines_keeps_the_positions() {
    let text = "[web]\nengines = [\n  { keyword = \"ddg\", name = \"DuckDuckGo\", url = \"https://duckduckgo.com/?q={query}\" },\n  \"oops\",\n  { keyword = \"sp\", name = \"Startpage\", url = \"https://www.startpage.com/do/search?q={query}\" },\n]\n";
    assert_eq!(keywords(text), ["ddg", "sp"]);
    let (result, out) = saved("mixed", text, json!([{"path": ["web", "engines", 1]}]));
    if result.is_ok() {
        assert_eq!(keywords(&out), ["ddg"], "entfernt wurde nicht sp:\n{out}");
    }
}

/// Die Warnung zu einem relativen Vault-Pfad nennt nach einem übersprungenen Vault den Index im
/// Fenster, nicht den in der Datei (`validate.rs:308`, `Seg::Index(i)`); die Zeilenangabe zeigt
/// deshalb auf den falschen Eintrag. Für Suchmaschinen ist das seit `a5ffbe6` richtig.
#[test]
fn befund_vault_warning_names_the_vault_in_the_file() {
    let text = "[[obsidian.vaults]]\nname = \"Kaputt\"\n\n[[obsidian.vaults]]\nname = \"Relativ\"\npath = 'Notizen'\n";
    let l = load_str(text);
    assert_eq!(l.config.obsidian.vaults.len(), 1);
    let warning = l
        .diagnostics
        .iter()
        .find(|d| d.code == Some("vault-path-relative"))
        .expect("Warnung fehlt");
    assert_eq!(warning.path, "obsidian.vaults[1].path", "{warning:?}");
    assert_eq!(warning.line, Some(6), "{warning:?}");
}

// ---------------------------------------------------------------------------------------------
// P3v2-N3: viele Fehler
// ---------------------------------------------------------------------------------------------

/// 300 kaputte Maschinen und eine gute: Die gute bleibt, jede kaputte bekommt eine Meldung mit
/// ihrem Platz in der Datei, und das Bearbeiten der guten trifft sie.
#[test]
fn many_broken_engines_keep_the_good_one_and_its_position() {
    let mut text = String::new();
    for i in 0..300 {
        text.push_str(&format!(
            "[[web.engines]]\nkeyword = \"x{i}\"\nurl = \"https://example.internal/{i}?q={{query}}\"\n"
        ));
    }
    text.push_str(DDG);
    let l = load_str(&text);
    assert_eq!(keywords(&text), ["ddg"]);
    assert_eq!(l.positions.file_index("web.engines", 0), 300);
    assert!(
        l.diagnostics
            .iter()
            .any(|d| d.path.starts_with("web.engines[299]")),
        "die Meldung des letzten kaputten Eintrags nennt seinen Platz in der Datei"
    );
    let (result, out) = saved(
        "many",
        &text,
        json!([{"path": ["web", "engines", 0, "name"], "value": "Ente"}]),
    );
    result.unwrap();
    let ddg = out.find("keyword = \"ddg\"").unwrap();
    assert!(out[ddg..].contains("name = \"Ente\""), "{}", &out[ddg..]);
}

/// Messung: Jede Reparatur deserialisiert den ganzen Abschnitt neu. Gibt die Ladezeit für 2000
/// kaputte Einträge aus.
#[test]
#[ignore = "Messung"]
fn messung_loading_many_broken_engines() {
    for n in [500usize, 1000, 2000] {
        let mut text = String::new();
        for i in 0..n {
            text.push_str(&format!(
                "[[web.engines]]\nkeyword = \"x{i}\"\nurl = \"https://example.internal/{i}?q={{query}}\"\n"
            ));
        }
        let started = Instant::now();
        let l = load_str(&text);
        println!(
            "{n} kaputte Einträge: {:?}, {} Meldungen",
            started.elapsed(),
            l.diagnostics.len()
        );
    }
}

// ---------------------------------------------------------------------------------------------
// P3v2-N2: Rechner
// ---------------------------------------------------------------------------------------------

#[test]
fn number_forms_around_the_thousands_rule() {
    use scry_local::calc::{Locale, evaluate};
    let de = |s: &str| evaluate(s, Locale::De);
    let en = |s: &str| evaluate(s, Locale::En);
    assert_eq!(de("0.125 * 8"), Ok(1.0));
    assert_eq!(de("-0.125 * 8"), Ok(-1.0));
    assert_eq!(de("0,125 * 8"), Ok(1.0));
    assert_eq!(de("1.000 * 2"), Ok(2000.0));
    assert_eq!(de("100.000 / 1000"), Ok(100.0));
    assert_eq!(de("1.234.567 - 1"), Ok(1_234_566.0));
    assert_eq!(de("12.345,5 * 2"), Ok(24_691.0));
    assert_eq!(de("1.5 * 2"), Ok(3.0));
    assert_eq!(de("1234.5 * 2"), Ok(2469.0));
    assert_eq!(en("1,234,567.5 * 2"), Ok(2_469_135.0));
    assert_eq!(en("0.125 * 8"), Ok(1.0));
}

// ---------------------------------------------------------------------------------------------
// P3v2-N1: Obsidian-Indexer
// ---------------------------------------------------------------------------------------------

fn vault_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p3v3-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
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

/// Ein lokaler und ein fehlender lokaler Vault: Der erste Lauf endet, der fehlende steht unter
/// „nicht erreichbar“, der vorhandene ist durchsuchbar.
#[test]
fn local_and_missing_vault_end_the_first_round() {
    let local = vault_dir("round");
    let missing = local.join("gibt es nicht");
    let settings = scry_config::Obsidian {
        auto_detect: false,
        vaults: vec![
            scry_config::ObsidianVault {
                path: missing.clone(),
                name: Some("Fehlt".into()),
            },
            scry_config::ObsidianVault {
                path: local.clone(),
                name: Some("Lokal".into()),
            },
        ],
        ..scry_config::Obsidian::default()
    };
    let p = scry_local::ObsidianProvider::start(&settings, None, true);
    let took = wait_until(Duration::from_secs(10), || p.is_ready());
    let vaults = p.vaults();
    let unreachable = p.missing();
    let _ = std::fs::remove_dir_all(&local);
    assert!(
        took < Duration::from_secs(5),
        "erster Lauf dauerte {took:?}"
    );
    assert_eq!(vaults.len(), 1, "{vaults:?}");
    assert_eq!(vaults[0].2, 1);
    assert_eq!(unreachable, [missing]);
}

/// Derselbe Ordner zweimal eingetragen (z. B. einmal mit Namen, einmal ohne): Er sollte einmal
/// indexiert werden, sonst erscheint jede Notiz doppelt. Die Prüfung entfernt beim ersten
/// Ergebnis beide Einträge aus `checking`, das zweite indexiert den Ordner trotzdem erneut
/// (`provider.rs:220-232`). Das war vor `a5ffbe6` genauso.
#[test]
fn befund_the_same_vault_folder_twice_is_indexed_once() {
    let local = vault_dir("twice");
    let settings = scry_config::Obsidian {
        auto_detect: false,
        vaults: vec![
            scry_config::ObsidianVault {
                path: local.clone(),
                name: Some("Eins".into()),
            },
            scry_config::ObsidianVault {
                path: local.clone(),
                name: None,
            },
        ],
        ..scry_config::Obsidian::default()
    };
    let p = scry_local::ObsidianProvider::start(&settings, None, true);
    wait_until(Duration::from_secs(10), || {
        p.vaults().len() >= 2 || p.is_ready()
    });
    std::thread::sleep(Duration::from_millis(500));
    let vaults = p.vaults();
    let _ = std::fs::remove_dir_all(&local);
    assert_eq!(vaults.len(), 1, "{vaults:?}");
}

/// Eine Änderung im lokalen Vault wird übernommen, während die Prüfung der Freigabe noch läuft
/// (vor `a5ffbe6` hielt jede Prüfung den Indexer bis zur Zeitüberschreitung auf).
#[test]
#[ignore = "Netzwerk; wartet auf die Zeitüberschreitung einer TEST-NET-1-Adresse"]
fn changes_are_followed_while_a_share_is_still_checked() {
    let local = vault_dir("follow");
    let settings = scry_config::Obsidian {
        auto_detect: false,
        vaults: vec![
            scry_config::ObsidianVault {
                path: PathBuf::from(r"\\192.0.2.1\vault"),
                name: Some("Freigabe".into()),
            },
            scry_config::ObsidianVault {
                path: local.clone(),
                name: Some("Lokal".into()),
            },
        ],
        ..scry_config::Obsidian::default()
    };
    let started = Instant::now();
    let p = scry_local::ObsidianProvider::start(&settings, None, true);
    wait_until(Duration::from_secs(10), || !p.vaults().is_empty());
    let indexed = started.elapsed();
    std::fs::write(local.join("Neu.md"), "# Neu\nmehr").unwrap();
    wait_until(Duration::from_secs(15), || {
        p.vaults().first().is_some_and(|v| v.2 == 2)
    });
    let followed = started.elapsed();
    let still_checking = !p.is_ready();
    let _ = std::fs::remove_dir_all(&local);
    println!(
        "indexiert nach {indexed:?}, Änderung nach {followed:?}, Freigabe noch in Prüfung: {still_checking}"
    );
    assert!(indexed < Duration::from_secs(3), "{indexed:?}");
    assert!(
        p.vaults().first().is_some_and(|v| v.2 == 2),
        "Änderung nicht übernommen"
    );
    assert!(followed < Duration::from_secs(10), "{followed:?}");
}
