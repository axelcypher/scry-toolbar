//! Reviewer-Tests Phase 3, Versuch 2 (Rust).
//!
//! Gehört nach: `app/tests/review_phase3_v2.rs` (Integrationstest des Pakets `scry-app`; dort
//! stehen `scry-config`, `scry-core`, `scry-local`, `scry-win`, `serde_json`, `tokio` und `url`
//! als Abhängigkeiten zur Verfügung). Ausführen: Datei dorthin kopieren,
//! `cargo test -p scry-app --test review_phase3_v2`, danach wieder entfernen.
//!
//! Wie in Versuch 1 bindet der Test die private Quelldatei `app/src/icons.rs` mit `#[path]` ein
//! (mit einem Ersatz für `crate::state`); die Datei selbst wird nicht verändert.
//!
//! Tests mit dem Präfix `befund_` beschreiben das ERWARTETE Verhalten und schlagen mit dem Stand
//! `ebd9475` fehl; sie belegen Befunde in `docs/reviews/phase-3-attempt-2.md`. Die übrigen Tests
//! sichern Verhalten ab, das bereits stimmt.
//!
//! Mit `#[ignore]` markiert (Ausführen mit `-- --ignored --nocapture`, einzeln):
//! * `befund_reachable_vault_is_not_held_up_by_an_unreachable_one`: braucht Netzwerk und wartet
//!   auf die Zeitüberschreitung der Adresse 192.0.2.1 (TEST-NET-1, RFC 5737, wird nicht
//!   geroutet; es wird keine Verbindung aufgebaut). Windows merkt sich einen nicht erreichbaren
//!   Server kurz; direkt nach einem anderen Netzwerktest kann der Test deshalb bestehen.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(missing_debug_implementations)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use scry_config::{EditOp, load_str};
use serde_json::json;

// ---------------------------------------------------------------------------------------------
// Die Quelle von `app/src/icons.rs`, unverändert eingebunden
// ---------------------------------------------------------------------------------------------

mod state {
    /// Ersatz für `scry_app::state::AppState`, soweit `icons.rs` ihn braucht.
    pub struct AppState {
        pub icons: Option<std::sync::Arc<scry_win::icons::IconService>>,
    }
}

#[allow(dead_code)]
#[path = "../src/icons.rs"]
mod icons;

/// Einfacher, reproduzierbarer Zufall (xorshift), damit der Test ohne weitere Abhängigkeit läuft.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn pick<'a>(&mut self, pool: &'a [&'a str]) -> &'a str {
        pool[usize::try_from(self.next() % pool.len() as u64).unwrap()]
    }
}

/// P3-H1 (nachgeprüft): Kein Ziel bringt `allowed_target` oder `parse` zum Absturz, auch nicht
/// mit Mehrbyte-Zeichen an jeder Stelle rund um das Präfix `shell:AppsFolder\`. Was
/// angenommen wird, ist immer ein Laufwerkspfad oder ein Eintrag des Apps-Ordners.
#[test]
fn icon_targets_with_any_characters_never_panic() {
    let pool = [
        "C:",
        "\\",
        "/",
        "shell:AppsFolder",
        "shell:appsfolder\\",
        "ä",
        "Ö",
        "ü",
        "ß",
        "日本",
        "😀",
        "İ",
        "..",
        "{",
        "}",
        "x",
        "Jörg",
        "%",
        "\0",
        ":",
        "\\\\",
        "?",
        "\u{200b}",
    ];
    let mut rng = Rng(0x5EED_1234_ABCD_0001);
    for _ in 0..20_000 {
        let n = 1 + rng.next() % 8;
        let target: String = (0..n).map(|_| rng.pick(&pool)).collect();
        let allowed = std::panic::catch_unwind(|| icons::allowed_target(&target));
        assert!(allowed.is_ok(), "allowed_target panikt bei {target:?}");
        if allowed.unwrap() {
            let b = target.as_bytes();
            let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':';
            let apps = target
                .to_ascii_lowercase()
                .starts_with("shell:appsfolder\\");
            assert!(drive || apps, "unerwartet angenommen: {target:?}");
            assert!(
                !target.contains('\0') && !target.starts_with("\\\\"),
                "{target:?}"
            );
        }
        let uri = format!(
            "http://scry-icon.localhost/?s=32&t={}",
            url::form_urlencoded::byte_serialize(target.as_bytes()).collect::<String>()
        );
        assert!(
            std::panic::catch_unwind(|| icons::parse(&uri)).is_ok(),
            "parse panikt bei {uri}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Einstellungen: Listeneinträge, die das Laden überspringt
// ---------------------------------------------------------------------------------------------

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

/// Eine eigene, leere Datei pro Test (die App hat `tempfile` nicht als Abhängigkeit).
fn temp_file(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p3v2-{name}-{}", std::process::id()));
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

const BROKEN_ENGINE: &str =
    "[[web.engines]]\nkeyword = \"x\"\nurl = \"https://example.internal/?q={query}\"\n";
const DDG: &str = "[[web.engines]]\nkeyword = \"ddg\"\nname = \"DuckDuckGo\"\nurl = \"https://duckduckgo.com/?q={query}\"\n";
const SP: &str = "[[web.engines]]\nkeyword = \"sp\"\nname = \"Startpage\"\nurl = \"https://www.startpage.com/do/search?q={query}\"\n";

/// Was das Einstellungsfenster nach dem Speichern sieht (die Datei neu geladen), oder `None`,
/// wenn das Speichern abgelehnt wurde. Beides ist zulässig; falsch ist nur „gespeichert“ mit
/// einem anderen Ergebnis als dem gezeigten.
fn save(file: &Path, operations: serde_json::Value) -> Option<String> {
    match scry_config::edit::save(file, &ops(operations)) {
        Ok(_) => Some(std::fs::read_to_string(file).unwrap()),
        Err(e) => {
            eprintln!("Speichern abgelehnt: {e}");
            None
        }
    }
}

/// Seit P3-M4 überspringt das Laden eine fehlerhafte Suchmaschine (hier ohne `name`). Das
/// Fenster zeigt dann [ddg, sp] und adressiert sp mit Index 1. In der Datei steht an Index 1
/// aber ddg: „sp entfernen“ entfernt ddg, und das Fenster meldet „Gespeichert“.
#[test]
fn befund_removing_an_engine_after_a_skipped_one_removes_the_shown_engine() {
    let file = temp_file("remove", &format!("{BROKEN_ENGINE}{DDG}{SP}"));
    assert_eq!(
        keywords(&std::fs::read_to_string(&file).unwrap()),
        ["ddg", "sp"]
    );
    // Das Fenster entfernt den zweiten gezeigten Eintrag (sp).
    let out = save(&file, json!([{"path": ["web", "engines", 1]}]));
    remove_temp(&file);
    if let Some(out) = out {
        assert_eq!(keywords(&out), ["ddg"], "entfernt wurde nicht sp:\n{out}");
    }
}

/// Dasselbe beim Ändern: Die URL der zweiten gezeigten Maschine (sp) landet in der Datei bei
/// ddg; danach sucht `ddg …` bei Startpage, `sp` bleibt unverändert.
#[test]
fn befund_editing_an_engine_after_a_skipped_one_edits_the_shown_engine() {
    let file = temp_file("edit", &format!("{BROKEN_ENGINE}{DDG}{SP}"));
    let url = "https://www.startpage.com/sp/search?query={query}";
    let out = save(
        &file,
        json!([{"path": ["web", "engines", 1, "url"], "value": url}]),
    );
    remove_temp(&file);
    if let Some(out) = out {
        let l = load_str(&out);
        let by = |k: &str| {
            l.config
                .web
                .engines
                .iter()
                .find(|e| e.keyword == k)
                .map(|e| e.url.clone())
        };
        assert_eq!(by("sp").as_deref(), Some(url), "sp nicht geändert:\n{out}");
        assert_eq!(
            by("ddg").as_deref(),
            Some("https://duckduckgo.com/?q={query}"),
            "ddg verändert:\n{out}"
        );
    }
}

/// Auch die Prüfung (`validate.rs`) überspringt Maschinen, hier ein doppeltes Keyword. Gezeigt
/// werden [g, sp]; das Hinzufügen einer dritten Maschine schickt Index 2, der in der Datei sp ist.
#[test]
fn befund_adding_an_engine_after_a_skipped_duplicate_keeps_the_others() {
    let g = "[[web.engines]]\nkeyword = \"g\"\nname = \"Google\"\nurl = \"https://www.google.com/search?q={query}\"\n";
    let again = "[[web.engines]]\nkeyword = \"g\"\nname = \"Again\"\nurl = \"https://example.internal/?q={query}\"\n";
    let file = temp_file("add", &format!("{g}{again}{SP}"));
    assert_eq!(
        keywords(&std::fs::read_to_string(&file).unwrap()),
        ["g", "sp"]
    );
    let out = save(
        &file,
        json!([{"path": ["web", "engines", 2], "value": {"keyword": "ddg", "name": "DuckDuckGo", "url": "https://duckduckgo.com/?q={query}", "global": false}}]),
    );
    remove_temp(&file);
    if let Some(out) = out {
        assert_eq!(keywords(&out), ["g", "sp", "ddg"], "{out}");
    }
}

/// Bei Vaults genauso: Ein Eintrag ohne `path` wird übersprungen, gezeigt wird nur „Notizen“
/// (Index 0). Dessen Umbenennen trifft in der Datei den kaputten Eintrag.
#[test]
fn befund_renaming_a_vault_after_a_skipped_one_renames_the_shown_vault() {
    let text = "[[obsidian.vaults]]\nname = \"Kaputt\"\n\
                [[obsidian.vaults]]\npath = 'C:\\Notes'\nname = \"Notizen\"\n";
    let shown: Vec<_> = load_str(text)
        .config
        .obsidian
        .vaults
        .iter()
        .map(|v| v.name.clone())
        .collect();
    assert_eq!(shown, [Some("Notizen".to_owned())]);
    let file = temp_file("vault", text);
    let out = save(
        &file,
        json!([{"path": ["obsidian", "vaults", 0, "name"], "value": "Neu"}]),
    );
    remove_temp(&file);
    if let Some(out) = out {
        let vaults = load_str(&out).config.obsidian.vaults;
        assert_eq!(vaults.len(), 1, "{out}");
        assert_eq!(vaults[0].name.as_deref(), Some("Neu"), "{out}");
        assert_eq!(vaults[0].path, PathBuf::from(r"C:\Notes"), "{out}");
    }
}

/// P3-H2 (nachgeprüft): Verschieben in der eingebauten Liste schickt feldweise Operationen (vgl.
/// `LocalSources.test.ts`, „moves search engines up and down“); zusammen mit dem Entfernen der
/// letzten ergibt das die gezeigte Reihenfolge, gespeichert gegen eine echte leere Datei.
#[test]
fn moving_and_removing_built_in_engines_in_one_save() {
    let file = temp_file("move", "# eigene Notiz\n");
    let out = save(
        &file,
        json!([
            {"path": ["web", "engines", 0, "keyword"], "value": "ddg"},
            {"path": ["web", "engines", 0, "name"], "value": "DuckDuckGo"},
            {"path": ["web", "engines", 0, "url"], "value": "https://duckduckgo.com/?q={query}"},
            {"path": ["web", "engines", 1, "keyword"], "value": "g"},
            {"path": ["web", "engines", 1, "name"], "value": "Google"},
            {"path": ["web", "engines", 1, "url"], "value": "https://www.google.com/search?q={query}"},
            {"path": ["web", "engines", 5]}
        ]),
    )
    .expect("gespeichert");
    remove_temp(&file);
    assert_eq!(keywords(&out), ["ddg", "g", "gh", "yt", "wiki"], "{out}");
    assert!(out.contains("# eigene Notiz"), "{out}");
}

/// P3-M4 (nachgeprüft): Ein falscher Eintrag in einer Ausschlussliste kostet nur diesen Eintrag.
#[test]
fn a_wrong_entry_in_an_exclusion_list_keeps_the_others() {
    let l = load_str(
        "[files]\nexclude = ['C:\\Privat', 5]\n[obsidian]\nexclude_folders = ['Privat', true]\n",
    );
    assert_eq!(
        l.config.files.exclude,
        [r"C:\Privat"],
        "{:#?}",
        l.diagnostics
    );
    assert_eq!(
        l.config.obsidian.exclude_folders,
        ["Privat"],
        "{:#?}",
        l.diagnostics
    );
}

/// Nach 64 Reparaturen gibt `load_tolerant` auf und liefert stumm die Standardwerte: Die eigene
/// Maschine verschwindet, die sechs eingebauten kommen zurück, und keine Meldung sagt das.
#[test]
fn befund_many_mistakes_do_not_bring_back_the_built_in_engines_silently() {
    let mut text = String::new();
    for i in 0..70 {
        text.push_str(&format!(
            "[[web.engines]]\nkeyword = \"x{i}\"\nurl = \"https://example.internal/?q={{query}}\"\n"
        ));
    }
    text.push_str(DDG);
    let l = load_str(&text);
    let kept: Vec<_> = l
        .config
        .web
        .engines
        .iter()
        .map(|e| e.keyword.as_str())
        .collect();
    let says_defaults = l
        .diagnostics
        .iter()
        .any(|d| d.message.to_lowercase().contains("default"));
    assert!(
        kept == ["ddg"] || says_defaults,
        "Ergebnis {kept:?} ohne Hinweis auf Standardwerte ({} Meldungen)",
        l.diagnostics.len()
    );
}

// ---------------------------------------------------------------------------------------------
// Rechner
// ---------------------------------------------------------------------------------------------

/// Deutsche Eingabe mit Punkt (seit P3-N3): „ein Punkt vor genau drei Ziffern trennt Tausender“.
/// Nach einer führenden Null kann er das nicht: `0.125` ist 0,125, nicht 125.
#[test]
fn befund_german_dot_after_a_leading_zero_is_a_decimal_point() {
    use scry_local::calc::{Locale, evaluate};
    assert_eq!(evaluate("1.5 * 2", Locale::De), Ok(3.0));
    assert_eq!(evaluate("1.000 * 2", Locale::De), Ok(2000.0));
    assert_eq!(
        evaluate("0.125 * 8", Locale::De),
        Ok(1.0),
        "0.125 wurde als 125 gelesen"
    );
}

// ---------------------------------------------------------------------------------------------
// Obsidian: ein nicht erreichbarer Vault
// ---------------------------------------------------------------------------------------------

/// P3-M2 ist behoben (der Start wartet nicht mehr). Der Indexer prüft aber alle Vaults
/// gemeinsam und wartet auf die langsamste Prüfung, bevor er einen davon liest: Ein lokaler
/// Vault ist erst nach der Zeitüberschreitung der Freigabe (~21 s) durchsuchbar, beim Start und
/// nach jedem `>reload`. Laut Kommentar in `provider.rs` soll „one offline share not hold up the
/// others“.
#[test]
#[ignore = "Netzwerk; wartet auf die Zeitüberschreitung einer TEST-NET-1-Adresse"]
fn befund_reachable_vault_is_not_held_up_by_an_unreachable_one() {
    let local = std::env::temp_dir().join(format!("scry-review-p3v2-vault-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&local);
    std::fs::create_dir_all(&local).unwrap();
    std::fs::write(local.join("Notiz.md"), "# Notiz\nInhalt").unwrap();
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
    let deadline = started + Duration::from_secs(40);
    while p.vaults().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let took = started.elapsed();
    let _ = std::fs::remove_dir_all(&local);
    println!("lokaler Vault nach {took:?} indexiert");
    assert!(
        took < Duration::from_secs(3),
        "der lokale Vault war erst nach {took:?} durchsuchbar"
    );
}

// ---------------------------------------------------------------------------------------------
// Icon-Dienst: Verknüpfung mit einem Symbol auf einer Freigabe
// ---------------------------------------------------------------------------------------------

/// Das Protokoll lehnt UNC-Ziele ab. Eine lokale `.lnk`, deren Symbol (`IconLocation`) auf einer
/// Freigabe liegt, ist aber ein lokales Ziel. Misst, ob die Shell beim Rendern versucht, die
/// Freigabe zu erreichen (dann dauert der Aufruf bis zur Zeitüberschreitung des Icon-Dienstes).
/// Die Verknüpfung legt PowerShell (`WScript.Shell`) im Temp-Ordner an; sie wird danach gelöscht.
#[test]
#[ignore = "Netzwerk; wartet auf die Zeitüberschreitung einer TEST-NET-1-Adresse"]
fn messung_lnk_with_icon_on_a_share() {
    let dir = std::env::temp_dir().join(format!("scry-review-p3v2-lnk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let lnk = dir.join("Werkzeug.lnk");
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}'); \
         $s.TargetPath=\"$env:WINDIR\\notepad.exe\"; \
         $s.IconLocation='\\\\192.0.2.1\\share\\symbol.ico,0'; $s.Save()",
        lnk.display()
    );
    let made = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()
        .unwrap();
    assert!(
        made.success() && lnk.is_file(),
        "Verknüpfung nicht angelegt"
    );
    let service = scry_win::icons::IconService::start().unwrap();
    let target = lnk.display().to_string();
    assert!(icons::allowed_target(&target), "lokales Ziel");
    let t = Instant::now();
    let result = service.png(&target, 32);
    let took = t.elapsed();
    let _ = std::fs::remove_dir_all(&dir);
    println!(
        "Icon der Verknüpfung nach {took:?}: {}",
        match &result {
            Ok(png) => format!("{} Bytes", png.len()),
            Err(e) => e.clone(),
        }
    );
}
