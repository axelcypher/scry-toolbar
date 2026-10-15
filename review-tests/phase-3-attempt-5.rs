//! Reviewer-Tests Phase 3, Versuch 5 (Nachtrag, Rust).
//!
//! Gehört nach `app/tests/review_phase3_v5.rs`. Bericht: `docs/reviews/phase-3-attempt-5.md`.
//!
//! Geprüfter Stand: `7711a03`. Die Tests prüfen die Behebung von P3v4-N1 (gelöschte Dateien
//! zählen für den Watcher der Anwendungen nicht mehr als Ordner) an weiteren Dateiarten und die
//! neue Warnung `vault-duplicate` (P3v4-N2). Tests mit dem Präfix `befund_` beschreiben das
//! ERWARTETE Verhalten und schlagen mit diesem Stand fehl; sie belegen Befunde im Bericht.
//!
//! Die Watcher-Tests warten je etwa 5 s (Beruhigungszeit des Watchers) und arbeiten nur in
//! eigenen Ordnern unter `%TEMP%`, die sie selbst wegräumen.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use scry_config::load_str;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p3v5-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() && started.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(50));
    }
}

// ---------------------------------------------------------------------------------------------
// P3v4-N1: Watcher der Anwendungen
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
    std::thread::sleep(Duration::from_millis(700));
    let before = catalog.loads.load(Ordering::SeqCst);
    change();
    // SETTLE (2 s) plus Lesen.
    std::thread::sleep(Duration::from_millis(4500));
    let after = catalog.loads.load(Ordering::SeqCst);
    drop(provider);
    after - before
}

/// Gegenprobe: Ein Ordner mit Versionsnummer („Python 3.12“) wird gelöscht; die Liste wird neu
/// gelesen (bestanden).
#[test]
fn removing_a_folder_with_a_version_reads_the_list_again() {
    let dir = temp_dir("apps-version");
    std::fs::create_dir_all(dir.join("Python 3.12")).unwrap();
    let n = reloads_after(&dir, || {
        std::fs::remove_dir_all(dir.join("Python 3.12")).unwrap();
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert!(n >= 1, "nicht neu gelesen");
}

/// Gegenprobe: Ein Installationspaket wird gelöscht; nichts wird neu gelesen (bestanden).
#[test]
fn a_removed_installer_package_changes_nothing() {
    let dir = temp_dir("apps-msi");
    std::fs::create_dir_all(dir.join("Tool")).unwrap();
    std::fs::write(dir.join("Tool").join("setup.msi"), "x").unwrap();
    let n = reloads_after(&dir, || {
        std::fs::remove_file(dir.join("Tool").join("setup.msi")).unwrap();
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(n, 0);
}

/// Ein portables Programm mit SQLite im Rollback-Modus legt bei jedem Schreiben `<db>-journal`
/// an und löscht es wieder. Die Endung „db-journal“ ist länger als fünf Zeichen und gilt beim
/// Löschen deshalb als möglicher Ordner (`apps.rs:60-62`); die Liste wird neu gelesen. Dasselbe
/// gilt für `-wal`/`-shm` (`sqlite-wal`) und `.crdownload`.
#[test]
fn befund_a_sqlite_journal_coming_and_going_does_not_read_the_list_again() {
    let dir = temp_dir("apps-journal");
    std::fs::create_dir_all(dir.join("Tool")).unwrap();
    std::fs::write(dir.join("Tool").join("data.db"), "x").unwrap();
    let n = reloads_after(&dir, || {
        let journal = dir.join("Tool").join("data.db-journal");
        std::fs::write(&journal, "x").unwrap();
        std::fs::remove_file(&journal).unwrap();
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(n, 0, "ein SQLite-Journal hat die Liste neu lesen lassen");
}

/// Protokolle werden rotiert: `app.log.1` … `app.log.5`, das älteste wird gelöscht. Die Endung
/// „5“ enthält eine Ziffer und gilt beim Löschen deshalb als möglicher Ordner („App 2.1“).
#[test]
fn befund_removing_a_rotated_log_does_not_read_the_list_again() {
    let dir = temp_dir("apps-rotated");
    std::fs::create_dir_all(dir.join("Tool")).unwrap();
    std::fs::write(dir.join("Tool").join("app.log.5"), "x").unwrap();
    let n = reloads_after(&dir, || {
        std::fs::remove_file(dir.join("Tool").join("app.log.5")).unwrap();
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        n, 0,
        "ein rotiertes Protokoll hat die Liste neu lesen lassen"
    );
}

// ---------------------------------------------------------------------------------------------
// P3v4-N2: Warnung für einen doppelt eingetragenen Vault
// ---------------------------------------------------------------------------------------------

/// Derselbe Ordner in anderer Schreibweise: eine Warnung am zweiten Eintrag, mit Pfad und Zeile;
/// der erste bleibt ohne Warnung (bestanden, ohne eigenen Test im Produktcode).
#[test]
fn a_vault_folder_listed_twice_is_reported_at_the_second_entry() {
    let text = "[[obsidian.vaults]]\npath = 'C:\\Notes\\Vault'\n\n[[obsidian.vaults]]\npath = 'c:/notes/vault/'\n";
    let l = load_str(text);
    let warnings: Vec<_> = l
        .diagnostics
        .iter()
        .filter(|d| d.code == Some("vault-duplicate"))
        .collect();
    assert_eq!(warnings.len(), 1, "{:?}", l.diagnostics);
    assert_eq!(warnings[0].path, "obsidian.vaults[1].path");
    assert_eq!(warnings[0].line, Some(5));
    assert_eq!(
        warnings[0].args.get("path").map(String::as_str),
        Some("c:/notes/vault/")
    );
    // Ein anderer Ordner mit gleichem Anfang ist kein Duplikat.
    let other = load_str(
        "[[obsidian.vaults]]\npath = 'C:\\Notes\\Vault'\n\n[[obsidian.vaults]]\npath = 'C:\\Notes\\Vault 2'\n",
    );
    assert!(
        other
            .diagnostics
            .iter()
            .all(|d| d.code != Some("vault-duplicate")),
        "{:?}",
        other.diagnostics
    );
}

/// Nach einem übersprungenen Eintrag nennt die Warnung den Platz in der Datei (bestanden).
#[test]
fn a_duplicate_after_a_skipped_vault_names_its_place_in_the_file() {
    let text = "[[obsidian.vaults]]\npath = 5\n\n[[obsidian.vaults]]\npath = 'D:\\Vault'\n\n[[obsidian.vaults]]\npath = 'D:\\VAULT'\n";
    let l = load_str(text);
    let warning = l
        .diagnostics
        .iter()
        .find(|d| d.code == Some("vault-duplicate"))
        .unwrap_or_else(|| panic!("Warnung fehlt: {:?}", l.diagnostics));
    assert_eq!(warning.path, "obsidian.vaults[2].path", "{warning:?}");
    assert_eq!(warning.line, Some(8), "{warning:?}");
}
