//! Reviewer-Tests Phase 3, Versuch 8 (Nachtrag PowerShell/cmd in Warp, Rust).
//!
//! Ziel: `app/tests/review_phase3_v8.rs` (Bericht: `docs/reviews/phase-3-attempt-8.md`).
//! Geprüfter Stand: `39c784a` (Zweig `warp`).
//!
//! Kein Test öffnet einen `warp://`-Link oder schreibt in Warps echten `tab_configs`-Ordner:
//! Die Engine-Tests nutzen ein aufzeichnendes `Terminal`, der Warp-Test einen Temp-Ordner und
//! `RecordingPlatform`. Die Tests zur Weitergabe an cmd führen die erzeugte Zeile in
//! `powershell.exe -NoProfile` aus (nur `echo` und `where.exe`, nur unter Windows).
//!
//! Tests mit dem Präfix `befund_` belegen einen Befund und scheitern auf dem geprüften Stand:
//! * `befund_m1_*`: P3v8-M1 (konstante Item-ID `run`, die Engine führt den zuletzt
//!   zwischengespeicherten Befehl aus, nicht den angezeigten).
//! * `befund_m2_*`: P3v8-M2 (`cmd.exe --% /c` reicht `^|` und Befehle mit Anführungszeichen
//!   um Programm und Argument nicht unverändert an cmd weiter).
//! * `befund_n1_*`: P3v8-N1 (abgelehnte Befehle zeigen keinen Grund, die Engine verwirft sie).
//! * `befund_n2_*`: P3v8-N2 (im Nur-Lesen-Modus verspricht der Untertitel „ausführen“, Enter
//!   kopiert).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use indexmap::IndexMap;
use parking_lot::Mutex;
use scry_config::{AccessMode, ConfirmPolicy, ProviderSettings};
use scry_core::{
    ActionKind, Engine, EngineConfig, ExecError, History, PlatformCall, Provider, RecordingPlatform,
};
use scry_local::shell::{Shell, ShellProvider, Terminal, TerminalError, Warp, tab_config};

#[derive(Debug, Default)]
struct Recorder {
    runs: Mutex<Vec<(Shell, String)>>,
}

impl Terminal for Recorder {
    fn run(&self, shell: Shell, command: &str) -> Result<(), TerminalError> {
        self.runs.lock().push((shell, command.to_owned()));
        Ok(())
    }
}

fn engine_with(
    rec: &Arc<Recorder>,
    config: EngineConfig,
    overrides: &IndexMap<String, ProviderSettings>,
    history: Option<Arc<History>>,
) -> Engine {
    let engine = Engine::new(Arc::new(RecordingPlatform::default()), history, config);
    let ps = Arc::new(ShellProvider::new(Shell::PowerShell, rec.clone(), true));
    let cmd = Arc::new(ShellProvider::new(Shell::Cmd, rec.clone(), true));
    engine.set_providers(vec![ps as Arc<dyn Provider>, cmd], overrides);
    engine
}

fn mem() -> Arc<History> {
    Arc::new(History::in_memory(Duration::from_secs(86_400)).unwrap())
}

async fn final_items(engine: &Engine, raw: &str) -> Vec<scry_core::Ranked> {
    let mut rx = engine.search(raw);
    let mut items = Vec::new();
    while let Some(update) = rx.recv().await {
        items = update.items;
        if update.done {
            break;
        }
    }
    items
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p3v8-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ---------------------------------------------------------------------------------------------
// P3v8-M1: Ausgeführt wird, was zuletzt unter `powershell:run` im Cache liegt
// ---------------------------------------------------------------------------------------------

/// Die Oberfläche zeigt das Ergebnis einer Suche und schickt bei Enter dessen ID. Liegt in der
/// Engine schon das Ergebnis einer neueren Suche (die Liste ist noch nicht nachgezogen, oder
/// ein späteres Update ist unterwegs), führt die Engine dessen Befehl aus: Alle Befehle heißen
/// `powershell:run`. Erwartet: ausgeführt wird der Befehl des angezeigten Ergebnisses.
#[tokio::test]
async fn befund_m1_ausgefuehrt_wird_der_angezeigte_befehl() {
    let rec = Arc::new(Recorder::default());
    let engine = engine_with(&rec, EngineConfig::default(), &IndexMap::new(), Some(mem()));
    let shown = final_items(&engine, "ps Get-Process").await;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].item.title, "Get-Process");
    // Eine neuere Suche (z. B. weitergetippt) landet im Cache, bevor die Liste sie zeigt.
    let newer = final_items(&engine, "ps Stop-Computer").await;
    assert_eq!(
        newer[0].item.id, shown[0].item.id,
        "dieselbe ID für jeden Befehl"
    );

    engine
        .execute(&shown[0].item.id, "run", None, "ps Get-Process")
        .await
        .unwrap();
    assert_eq!(
        *rec.runs.lock(),
        [(Shell::PowerShell, "Get-Process".to_owned())],
        "angezeigt war „Get-Process“"
    );
}

/// Dasselbe mit Bestätigung (`confirm = "changes"`): Das Token gilt für `powershell:run`, nicht
/// für den Befehl, nach dem gefragt wurde.
#[tokio::test]
async fn befund_m1_die_bestaetigung_gilt_dem_erfragten_befehl() {
    let rec = Arc::new(Recorder::default());
    let config = EngineConfig {
        confirm: ConfirmPolicy::Changes,
        ..EngineConfig::default()
    };
    let engine = engine_with(&rec, config, &IndexMap::new(), Some(mem()));
    let shown = final_items(&engine, "ps Get-Process").await;
    let token = match engine
        .execute(&shown[0].item.id, "run", None, "ps Get-Process")
        .await
    {
        Err(ExecError::ConfirmationRequired { prompt, token, .. }) => {
            assert!(prompt.contains("Get-Process"), "{prompt}");
            token
        }
        other => panic!("Rückfrage erwartet: {other:?}"),
    };
    let _ = final_items(&engine, "ps Stop-Computer").await;
    let _ = engine
        .execute(&shown[0].item.id, "run", Some(&token), "ps Get-Process")
        .await;
    let runs = rec.runs.lock().clone();
    assert!(
        runs.iter().all(|(_, c)| c == "Get-Process"),
        "bestätigt war „Get-Process“, ausgeführt: {runs:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// P3v8-M2: Die Weitergabe an cmd (`cmd.exe --% /c <befehl>`), echt ausgeführt
// ---------------------------------------------------------------------------------------------

/// Führt die Zeile, die Warps PowerShell bekäme, in `powershell.exe` aus.
#[cfg(windows)]
fn run_in_powershell(name: &str, line: &str) -> (String, String) {
    let dir = temp_dir(name);
    let script = dir.join("line.ps1");
    std::fs::write(&script, line).unwrap();
    let out = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Gegenprobe: `&`, ein Pipe-Zeichen in Anführungszeichen und `%VAR%` verhalten sich wie in cmd.
#[cfg(windows)]
#[test]
fn cmd_und_zeichen_in_anfuehrungszeichen_und_variablen_wie_in_cmd() {
    let line =
        Shell::Cmd.pane_command(r#"echo q & echo "x|y" & echo %SystemRoot% %SCRY_NOPE_P3V8%"#);
    let (out, err) = run_in_powershell("amp", &line);
    assert!(err.trim().is_empty(), "{err}");
    let lines: Vec<&str> = out.lines().map(str::trim).collect();
    assert_eq!(lines[0], "q", "{out}");
    assert_eq!(lines[1], "\"x|y\"", "{out}");
    assert!(lines[2].ends_with("%SCRY_NOPE_P3V8%"), "{out}");
    assert!(!lines[2].starts_with("%SystemRoot%"), "{out}");
}

/// `^|` ist in cmd ein wörtliches Pipe-Zeichen. `--%` endet aber am ersten `|` außerhalb von
/// Anführungszeichen: Der Rest (`b`) läuft als PowerShell-Befehl.
#[cfg(windows)]
#[test]
fn befund_m2_ein_maskiertes_pipe_zeichen_bleibt_bei_cmd() {
    let line = Shell::Cmd.pane_command("echo a^|b");
    let (out, err) = run_in_powershell("caret", &line);
    assert_eq!(out.trim(), "a|b", "stdout: {out}\nstderr: {err}");
    assert!(
        err.trim().is_empty(),
        "PowerShell hat einen Teil ausgeführt: {err}"
    );
}

/// Ein Programm mit Pfad in Anführungszeichen und ein Argument in Anführungszeichen, in cmd
/// alltäglich: `cmd /c` ohne `/s` und äußere Anführungszeichen entfernt das erste und das letzte
/// Anführungszeichen, der Befehl wird nicht gefunden.
#[cfg(windows)]
#[test]
fn befund_m2_programm_und_argument_in_anfuehrungszeichen() {
    let line = Shell::Cmd.pane_command(r#""C:\Windows\System32\where.exe" "cmd.exe""#);
    let (out, err) = run_in_powershell("quotes", &line);
    assert!(
        out.to_lowercase().contains("system32\\cmd.exe"),
        "stdout: {out}\nstderr: {err}"
    );
}

// ---------------------------------------------------------------------------------------------
// P3v8-N1/N2: Was die Engine aus dem Ergebnis macht
// ---------------------------------------------------------------------------------------------

/// Der Provider liefert für `{{` ein Ergebnis ohne Aktion mit dem Grund als Untertitel. Die
/// Engine verwirft Ergebnisse ohne Aktion: Der Nutzer sieht nichts und erfährt keinen Grund.
#[tokio::test]
async fn befund_n1_ein_abgelehnter_befehl_nennt_den_grund() {
    let rec = Arc::new(Recorder::default());
    let engine = engine_with(&rec, EngineConfig::default(), &IndexMap::new(), None);
    let items = final_items(&engine, "ps Write-Host {{x}}").await;
    assert_eq!(items.len(), 1, "kein Ergebnis, kein Grund");
    assert!(
        items[0]
            .item
            .subtitle
            .as_deref()
            .unwrap_or("")
            .contains("Parameter"),
        "{:?}",
        items[0].item.subtitle
    );
}

/// Nur-Lesen-Modus: „In Warp ausführen“ ist weg, die Ausführung wird abgelehnt (Gegenprobe).
/// Das Ergebnis bleibt aber mit „Befehl kopieren“ als erster Aktion, und der Untertitel sagt
/// weiter „In Warp mit PowerShell ausführen“: Enter kopiert.
#[tokio::test]
async fn befund_n2_nur_lesen_verspricht_kein_ausfuehren() {
    let rec = Arc::new(Recorder::default());
    let mut overrides = IndexMap::new();
    overrides.insert(
        "powershell".to_owned(),
        ProviderSettings {
            mode: Some(AccessMode::ReadOnly),
            ..ProviderSettings::default()
        },
    );
    let engine = engine_with(&rec, EngineConfig::default(), &overrides, Some(mem()));
    let items = final_items(&engine, "ps Get-Process").await;
    assert_eq!(items.len(), 1);
    let it = &items[0].item;
    assert!(it.actions.iter().all(|a| a.id != "run"));
    assert!(matches!(it.actions[0].kind, ActionKind::Copy { .. }));
    assert!(
        engine
            .execute(&it.id, "run", None, "ps Get-Process")
            .await
            .is_err()
    );
    assert!(rec.runs.lock().is_empty());
    assert!(
        !it.subtitle.as_deref().unwrap_or("").contains("ausführen"),
        "Untertitel: {:?}, erste Aktion: {:?}",
        it.subtitle,
        it.actions[0].title
    );
}

// ---------------------------------------------------------------------------------------------
// Gegenproben (bestehen)
// ---------------------------------------------------------------------------------------------

/// Ohne Keyword nichts, auch mit `global = true` und als Ersatzsuche.
#[tokio::test]
async fn ohne_keyword_nie_ein_befehl() {
    let rec = Arc::new(Recorder::default());
    let mut overrides = IndexMap::new();
    overrides.insert(
        "powershell".to_owned(),
        ProviderSettings {
            global: Some(true),
            ..ProviderSettings::default()
        },
    );
    let config = EngineConfig {
        fallback: "ps".to_owned(),
        ..EngineConfig::default()
    };
    let engine = engine_with(&rec, config, &overrides, None);
    assert!(final_items(&engine, "Stop-Computer").await.is_empty());
    assert!(final_items(&engine, "cmd").await.is_empty());
    assert!(final_items(&engine, "ps").await.is_empty());
    assert!(final_items(&engine, "psStop-Computer").await.is_empty());
    assert!(rec.runs.lock().is_empty());
}

/// Das Audit-Log hält den Befehl als Titel fest, vor dem Lauf; nicht unter „zuletzt“.
#[tokio::test]
async fn audit_log_mit_befehl_und_nicht_zuletzt() {
    let rec = Arc::new(Recorder::default());
    let history = mem();
    let engine = engine_with(
        &rec,
        EngineConfig::default(),
        &IndexMap::new(),
        Some(history.clone()),
    );
    let items = final_items(&engine, "cmd net use X: \\\\nas\\s /user:me geheim").await;
    engine
        .execute(&items[0].item.id, "run", None, "cmd …")
        .await
        .unwrap();
    let audit = history.audit_entries(10).unwrap();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].item_title, "net use X: \\\\nas\\s /user:me geheim");
    assert!(history.recent(10).unwrap().is_empty());
    assert!(final_items(&engine, "").await.is_empty());
}

/// Ohne Audit-Datenbank (Log an) läuft nichts.
#[tokio::test]
async fn ohne_audit_datenbank_kein_lauf() {
    let rec = Arc::new(Recorder::default());
    let engine = engine_with(&rec, EngineConfig::default(), &IndexMap::new(), None);
    let items = final_items(&engine, "ps Get-Process").await;
    let e = engine
        .execute(&items[0].item.id, "run", None, "ps Get-Process")
        .await
        .unwrap_err();
    assert!(matches!(e, ExecError::AuditUnavailable(_)), "{e:?}");
    assert!(rec.runs.lock().is_empty());
}

/// Warp mit Temp-Ordner: eine Datei, ein `warp://`-Aufruf; frische eigene Dateien bleiben beim
/// nächsten Lauf (kein Rennen mit Warp), alte gehen, fremde mit ähnlichem Namen bleiben.
#[test]
fn warp_raeumt_nur_alte_eigene_dateien() {
    let dir = temp_dir("warp");
    let platform = Arc::new(RecordingPlatform::default());
    let warp = Warp::with_folder(Some(dir.clone()), platform.clone());
    warp.run(Shell::PowerShell, "Get-Date").unwrap();
    warp.run(Shell::PowerShell, "Get-Date").unwrap();
    let ours = |d: &PathBuf| {
        std::fs::read_dir(d)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("scry-run-"))
            .count()
    };
    assert_eq!(ours(&dir), 2, "die erste Datei ist frisch und bleibt");
    assert_eq!(platform.calls.lock().len(), 2);
    for c in platform.calls.lock().iter() {
        assert!(matches!(c, PlatformCall::Open(u) if u.starts_with("warp://tab_config/scry-run-")));
    }
    // Alt machen.
    let past = SystemTime::now() - Duration::from_secs(61);
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        std::fs::File::options()
            .write(true)
            .open(e.path())
            .unwrap()
            .set_modified(past)
            .unwrap();
    }
    let other = dir.join("scry-run-notes.txt");
    std::fs::write(&other, "x").unwrap();
    warp.run(Shell::Cmd, "ver").unwrap();
    assert_eq!(ours(&dir), 2, "zwei alte weg, eine neue, die .txt bleibt");
    assert!(other.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// TOML: jede Eingabe wird zu einem gültigen Basic String, der wieder den Befehl ergibt
/// (geprüft mit einem Decoder nach TOML 1.0, Abschnitt „String“).
#[test]
fn toml_strings_sind_gueltig_und_umkehrbar() {
    let samples = [
        r#"Write-Host "a\b" 'c'"#,
        "tab\there",
        "bell\u{7} esc\u{1b} del\u{7f} nul\u{0} nel\u{85}",
        "emoji 😀 und Umlaute äöü ß und \u{2028}",
        r#"''' """ # ] [ = \u0041 \n"#,
        "C:\\Program Files\\x\\",
    ];
    for s in samples {
        let cfg = tab_config(Shell::PowerShell, s);
        let line = cfg
            .lines()
            .find(|l| l.starts_with("commands = ["))
            .unwrap_or_else(|| panic!("{cfg}"));
        let inner = line
            .strip_prefix("commands = [")
            .and_then(|r| r.strip_suffix(']'))
            .unwrap();
        assert_eq!(decode_basic(inner).as_deref(), Some(s), "{line}");
        for l in cfg.lines() {
            assert!(
                !l.chars()
                    .any(|c| (c.is_control() && c != '\t') || c == '\u{7f}'),
                "Steuerzeichen roh in {l:?}"
            );
        }
    }
}

/// Decodiert genau einen TOML-Basic-String; `None` bei Ungültigem.
fn decode_basic(s: &str) -> Option<String> {
    let body = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut it = body.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => return None,
            c if (c.is_control() && c != '\t') || c == '\u{7f}' => return None,
            '\\' => match it.next()? {
                'b' => out.push('\u{8}'),
                't' => out.push('\t'),
                'n' => out.push('\n'),
                'f' => out.push('\u{c}'),
                'r' => out.push('\r'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'u' => {
                    let h: String = it.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
                }
                'U' => {
                    let h: String = it.by_ref().take(8).collect();
                    out.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
    Some(out)
}
