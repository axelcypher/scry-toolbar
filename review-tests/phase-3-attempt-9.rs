//! Reviewer-Tests Phase 3, Versuch 9 (Nachtrag PowerShell/cmd in Warp, Rust).
//!
//! Ziel: `app/tests/review_phase3_v9.rs` (Integrationstest des Crates `scry-app`, wie die
//! übernommenen Tests `app/tests/review_phase3_v8.rs`). Geprüfter Stand: `c5a80a4`.
//! Bericht: `docs/reviews/phase-3-attempt-9.md`.
//!
//! Tests mit dem Präfix `befund_` belegen einen Befund und schlagen auf dem geprüften Stand fehl;
//! die übrigen sind Gegenproben und bestehen.
//!
//! Kein Test öffnet einen `warp://`- oder `warppreview://`-Link oder schreibt in Warps echten
//! `tab_configs`-Ordner: Die Engine-Tests nutzen ein aufzeichnendes `Terminal`, der Warp-Test
//! einen Temp-Ordner und `RecordingPlatform`. Die Tests zur Weitergabe an cmd führen die
//! erzeugte Zeile in `powershell.exe -NoProfile` aus (nur `echo`, `where.exe` und eine
//! Batch-Datei mit `echo` im Temp-Ordner, nur unter Windows).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use parking_lot::Mutex;
use scry_config::ConfirmPolicy;
use scry_core::{
    ActionKind, Engine, EngineConfig, ExecError, History, Provider, RecordingPlatform,
};
use scry_local::shell::{
    Refusal, Shell, ShellProvider, Terminal, TerminalError, Warp, check_command, item_id,
};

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

fn engine_with(rec: &Arc<Recorder>, config: EngineConfig) -> Engine {
    let history = Arc::new(History::in_memory(Duration::from_secs(86_400)).unwrap());
    let engine = Engine::new(
        Arc::new(RecordingPlatform::default()),
        Some(history),
        config,
    );
    let ps = Arc::new(ShellProvider::new(Shell::PowerShell, rec.clone(), true));
    let cmd = Arc::new(ShellProvider::new(Shell::Cmd, rec.clone(), true));
    engine.set_providers(vec![ps as Arc<dyn Provider>, cmd], &IndexMap::new());
    engine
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
    let dir = std::env::temp_dir().join(format!("scry-review-p3v9-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Führt die Zeile, die Warps PowerShell bekäme, in `powershell.exe` aus. Das Skript bekommt
/// eine BOM, damit Windows PowerShell 5.1 typografische Zeichen nicht als ANSI liest.
#[cfg(windows)]
fn run_in_powershell(name: &str, line: &str) -> (String, String) {
    let dir = temp_dir(name);
    let script = dir.join("line.ps1");
    std::fs::write(&script, format!("\u{feff}{line}")).unwrap();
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

/// Dieselbe Zeile direkt in cmd (als Batch-Datei), zum Vergleich: so versteht cmd sie selbst.
#[cfg(windows)]
fn run_in_cmd_directly(name: &str, command: &str) -> String {
    let dir = temp_dir(name);
    let script = dir.join("line.cmd");
    std::fs::write(&script, format!("@{command}\r\n")).unwrap();
    let out = std::process::Command::new("cmd.exe")
        .args(["/d", "/c"])
        .arg(&script)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&out.stdout).into_owned()
}

// ---------------------------------------------------------------------------------------------
// P3v9-N1: Ein Befehl, der mit `"` beginnt und kein Leerzeichen außerhalb von Anführungszeichen
// hat, verliert sein erstes und letztes Anführungszeichen
// ---------------------------------------------------------------------------------------------

/// `"C:\…\where.exe"/?` ist in cmd gültig (Gegenprobe als Batch-Datei). Über die Weitergabe
/// setzt PowerShell keine Anführungszeichen (kein Leerzeichen außerhalb), endet nicht auf `"`
/// (kein angehängtes Leerzeichen), und `/s` nimmt das erste und das letzte `"` weg: cmd sucht
/// `C:\Windows\System32\where.exe/?`.
#[cfg(windows)]
#[test]
fn befund_n1_programm_in_anfuehrungszeichen_ohne_leerzeichen_danach() {
    let command = r#""C:\Windows\System32\where.exe"/?"#;
    let direct = run_in_cmd_directly("n1-direct", command);
    assert!(
        direct.contains("WHERE"),
        "Gegenprobe direkt in cmd: {direct}"
    );
    let line = Shell::Cmd.pane_command(command);
    let (out, err) = run_in_powershell("n1", &line);
    assert!(
        out.contains("WHERE"),
        "Zeile: {line}\nstdout: {out}\nstderr: {err}"
    );
}

/// Dasselbe mit Leerzeichen im Pfad und `&` ohne Leerzeichen: `"…\a b\t.bat"&echo.danach`.
/// cmd selbst führt beides aus; über die Weitergabe sucht cmd das Programm `…\a`.
#[cfg(windows)]
#[test]
fn befund_n1_pfad_mit_leerzeichen_und_und_zeichen() {
    let dir = temp_dir("n1-bat");
    let sub = dir.join("a b");
    std::fs::create_dir_all(&sub).unwrap();
    let bat = sub.join("t.bat");
    std::fs::write(&bat, "@echo bat[%*]\r\n").unwrap();
    let command = format!("\"{}\"&echo.danach", bat.display());
    let direct = run_in_cmd_directly("n1-bat-direct", &command);
    assert!(
        direct.contains("bat[]") && direct.contains("danach"),
        "Gegenprobe direkt in cmd: {direct}"
    );
    let line = Shell::Cmd.pane_command(&command);
    let (out, err) = run_in_powershell("n1-bat-ps", &line);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.contains("bat[]") && out.contains("danach"),
        "Zeile: {line}\nstdout: {out}\nstderr: {err}"
    );
}

// ---------------------------------------------------------------------------------------------
// Gegenproben: die Weitergabe an cmd (bestehen)
// ---------------------------------------------------------------------------------------------

/// Zeichen, die PowerShell oder cmd umdeuten könnten, kommen bei cmd an wie getippt.
#[cfg(windows)]
#[test]
fn cmd_weitergabe_ist_treu() {
    let cases = [
        (r"echo a b\", r"a b\"),
        (r"echo C:\temp\", r"C:\temp\"),
        (r#"echo "a b\""#, r#""a b\""#),
        (r#"echo \"a b\""#, r#"\"a b\""#),
        ("echo a^|b", "a|b"),
        ("echo ^& ^< ^> ^^", "& < > ^"),
        (
            "echo $HOME `t $(Get-Date) @x --% y",
            "$HOME `t $(Get-Date) @x --% y",
        ),
        ("echo '' '''", "'' '''"),
        (r#"echo "unbalanced"#, r#""unbalanced"#),
        (r#"echo "a b"x"#, r#""a b"x"#),
    ];
    for (i, (command, expected)) in cases.into_iter().enumerate() {
        let line = Shell::Cmd.pane_command(command);
        let (out, err) = run_in_powershell(&format!("treu-{i}"), &line);
        assert_eq!(
            out.trim(),
            expected,
            "Befehl {command:?}, Zeile {line:?}\nstderr: {err}"
        );
        assert!(err.trim().is_empty(), "{command:?}: {err}");
    }
}

/// Ein ganz in Anführungszeichen stehendes Programm (angehängtes Leerzeichen) und Programm
/// plus Argument in Anführungszeichen.
#[cfg(windows)]
#[test]
fn cmd_programm_ganz_in_anfuehrungszeichen() {
    for command in [
        r#""C:\Windows\System32\where.exe" cmd.exe"#,
        r#""%SystemRoot%\System32\where.exe" "cmd.exe""#,
    ] {
        let line = Shell::Cmd.pane_command(command);
        let (out, err) = run_in_powershell("ganz", &line);
        assert!(
            out.to_lowercase().contains("system32\\cmd.exe"),
            "{line}\nstdout: {out}\nstderr: {err}"
        );
    }
}

/// Typografische Anführungszeichen beenden PowerShells Zeichenkette nicht: Der Versuch, mit
/// `’` auszubrechen und `Write-Error` laufen zu lassen, landet als Text bei cmd. Mit
/// `chcp 65001` gibt cmd die Zeichen als UTF-8 aus, sie kommen unverändert an.
#[cfg(windows)]
#[test]
fn typografische_anfuehrungszeichen_brechen_nicht_aus() {
    let payload = "’; Write-Error SCRYAUSBRUCH; ‘ ‚ ‛ ' “x” – y";
    let command = format!("chcp 65001 >nul & echo {payload}");
    let line = Shell::Cmd.pane_command(&command);
    // Nur für die Ausgabe: PowerShell liest cmds Ausgabe dann als UTF-8.
    let script = format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8\n{line}");
    let (out, err) = run_in_powershell("typo", &script);
    assert!(
        !err.contains("SCRYAUSBRUCH"),
        "PowerShell hat Teile ausgeführt: {err}"
    );
    assert!(err.trim().is_empty(), "{err}");
    assert_eq!(out.trim(), payload, "{line}");
}

// ---------------------------------------------------------------------------------------------
// Gegenproben: Prüfung, ID, Bestätigung, abgelehnte Befehle (bestehen)
// ---------------------------------------------------------------------------------------------

/// Steuerzeichen (C0, DEL, C1 einschließlich U+0085 und U+009B) werden abgelehnt. Tab und
/// U+2028 gehen durch (PowerShell nimmt U+2028 als Leerraum, nicht als Zeilenende; gemessen).
#[test]
fn steuerzeichen_werden_abgelehnt() {
    for c in ['\u{0}', '\u{3}', '\u{1b}', '\u{7f}', '\u{85}', '\u{9b}'] {
        assert_eq!(
            check_command(&format!("echo a{c}b")),
            Err(Refusal::Control),
            "U+{:04X}",
            c as u32
        );
    }
    assert!(check_command("echo a\tb").is_ok());
    assert!(check_command("echo a\u{2028}b").is_ok());
}

/// Die ID hängt nur an Shell und (getrimmtem) Befehl; sie ist über Provider-Instanzen gleich.
#[tokio::test]
async fn die_id_bindet_shell_und_befehl() {
    let rec = Arc::new(Recorder::default());
    let a = ShellProvider::new(Shell::PowerShell, rec.clone(), true);
    let b = ShellProvider::new(Shell::PowerShell, rec.clone(), false);
    let q = |t: &str| scry_core::Query {
        raw: format!("ps {t}"),
        text: t.into(),
        keyword: Some("ps".into()),
        generation: 1,
    };
    let x = a.search(&q("  Get-Process  ")).await.unwrap();
    let y = b.search(&q("Get-Process")).await.unwrap();
    assert_eq!(x[0].id, y[0].id);
    assert_eq!(x[0].id, item_id(Shell::PowerShell, "Get-Process"));
    assert_ne!(x[0].id, item_id(Shell::Cmd, "Get-Process"));
    assert_ne!(x[0].id, item_id(Shell::PowerShell, "Get-Process "));
}

/// Ein Token, das für „Get-Process“ ausgestellt wurde, führt kein anderes Ergebnis aus.
#[tokio::test]
async fn ein_token_gilt_nur_fuer_seinen_befehl() {
    let rec = Arc::new(Recorder::default());
    let engine = engine_with(
        &rec,
        EngineConfig {
            confirm: ConfirmPolicy::Changes,
            ..EngineConfig::default()
        },
    );
    let a = final_items(&engine, "ps Get-Process").await;
    let token = match engine
        .execute(&a[0].item.id, "run", None, "ps Get-Process")
        .await
    {
        Err(ExecError::ConfirmationRequired { token, .. }) => token,
        other => panic!("Rückfrage erwartet: {other:?}"),
    };
    let b = final_items(&engine, "ps Stop-Computer").await;
    let r = engine
        .execute(&b[0].item.id, "run", Some(&token), "ps Stop-Computer")
        .await;
    assert!(
        matches!(r, Err(ExecError::ConfirmationRequired { .. })),
        "{r:?}"
    );
    // Das Token ist verbraucht, auch für „Get-Process“.
    let r = engine
        .execute(&a[0].item.id, "run", Some(&token), "ps Get-Process")
        .await;
    assert!(
        matches!(r, Err(ExecError::ConfirmationRequired { .. })),
        "{r:?}"
    );
    assert!(rec.runs.lock().is_empty());
}

/// Ein abgelehnter Befehl ist sichtbar, bietet nur Kopieren und lässt sich nicht ausführen.
#[tokio::test]
async fn abgelehnter_befehl_nur_kopierbar() {
    let rec = Arc::new(Recorder::default());
    let engine = engine_with(&rec, EngineConfig::default());
    let items = final_items(&engine, "cmd echo \u{1b}[2J").await;
    assert_eq!(items.len(), 1);
    let it = &items[0].item;
    assert_eq!(
        it.subtitle.as_deref(),
        Some("Der Befehl enthält Steuerzeichen")
    );
    assert_eq!(it.actions.len(), 1);
    assert!(matches!(it.actions[0].kind, ActionKind::Copy { .. }));
    let r = engine.execute(&it.id, "run", None, "cmd …").await;
    assert!(matches!(r, Err(ExecError::UnknownAction(_))), "{r:?}");
    assert!(rec.runs.lock().is_empty());
}

/// Lässt sich Warp nicht aufrufen, ist die Tab-Konfiguration gleich wieder weg.
#[test]
fn warp_entfernt_die_datei_wenn_der_aufruf_scheitert() {
    let dir = temp_dir("fail");
    let platform = Arc::new(RecordingPlatform::default());
    *platform.fail_with.lock() = Some("kein Handler".to_owned());
    let warp = Warp::with_folder(Some(dir.clone()), platform);
    let r = warp.run(Shell::PowerShell, "Get-Date");
    assert!(matches!(r, Err(TerminalError::Failed(_))), "{r:?}");
    let start = Instant::now();
    let count = || {
        std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("scry-run-"))
            .count()
    };
    while count() > 0 && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(count(), 0, "die Datei bleibt liegen");
    let _ = std::fs::remove_dir_all(&dir);
}
