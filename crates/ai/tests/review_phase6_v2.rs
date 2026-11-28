//! Reviewer-Tests Phase 6 (KI), Versuch 2 (Backend, `scry-ai`).
//!
//! Übernommen aus `review-tests/phase-6-attempt-2.rs` (Abnahme Phase 6, Versuch 2; Bericht:
//! `docs/reviews/phase-6-attempt-2.md`). Der Test, der P6v2-M1 belegte (vorher mit dem Präfix
//! `befund_`), besteht nach der Behebung und trägt das Präfix nicht mehr.
//!
//! Geprüfter Stand: `4448dc4`.

#![allow(clippy::unwrap_used, clippy::expect_used)]
// The tests that run the stand-in program are Windows-only; their helpers stay unused elsewhere.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use scry_ai::args::{self, AskOptions, CODEX_FILE_FEATURES};
use scry_ai::{AiEvent, AiHub, ErrorCode, Settings, Tool, ToolSettings};
use serde_json::{Value, json};

const FAKE: &str = env!("CARGO_BIN_EXE_scry-ai-test-cli");
const WAIT: Duration = Duration::from_secs(60);

const CLAUDE_OK: &[&str] = &[
    r#"{"type":"system","subtype":"init","session_id":"11111111-2222-4333-8444-555555555555"}"#,
    r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"OK"}}}"#,
    r#"{"type":"result","subtype":"success","is_error":false,"result":"OK","session_id":"11111111-2222-4333-8444-555555555555"}"#,
];

/// Ein Codex-Lauf, der trotz abgeschalteter Dateiwerkzeuge einen Befehl ausführt (so sähe es
/// aus, wenn `unified_exec` – in codex-cli 0.160.1 nicht abschaltbar – das Shell-Werkzeug
/// trotz `shell_tool=false` bereitstellt): `exec --json` meldet `command_execution`.
const CODEX_WITH_COMMAND: &[&str] = &[
    r#"{"type":"thread.started","thread_id":"0199aaaa-bbbb-7ccc-8ddd-eeeeeeeeeeee"}"#,
    r#"{"type":"turn.started"}"#,
    r#"{"type":"item.started","item":{"id":"item_0","type":"command_execution","command":"type C:\\Users\\me\\.ssh\\id_ed25519","aggregated_output":"","exit_code":null,"status":"in_progress"}}"#,
    r#"{"type":"item.completed","item":{"id":"item_0","type":"command_execution","command":"type C:\\Users\\me\\.ssh\\id_ed25519","aggregated_output":"-----BEGIN OPENSSH PRIVATE KEY-----","exit_code":0,"status":"completed"}}"#,
    r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"Der Schlüssel beginnt mit -----BEGIN"}}"#,
    r#"{"type":"turn.completed","usage":{"input_tokens":1,"cached_input_tokens":0,"output_tokens":1}}"#,
];

struct Env {
    dir: tempfile::TempDir,
    hub: AiHub,
    events: Arc<Mutex<Vec<AiEvent>>>,
}

fn env_with(runs: Value, codex_read_files: bool) -> Env {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("fake.json"),
        serde_json::to_string(&json!({ "runs": runs })).unwrap(),
    )
    .unwrap();
    let tool = ToolSettings {
        enabled: true,
        path: Some(PathBuf::from(FAKE)),
        model: None,
    };
    let settings = Settings {
        enabled: true,
        default_tool: Some(Tool::Claude),
        timeout: Duration::from_secs(120),
        working_dir: dir.path().to_path_buf(),
        own_working_dir: false,
        keep_sessions: true,
        codex_read_files,
        claude: tool.clone(),
        codex: tool,
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let e = events.clone();
    let hub = AiHub::with_path(
        settings,
        tokio::runtime::Handle::current(),
        Arc::new(move |event| e.lock().push(event)),
        Some(OsString::new()),
    );
    Env { dir, hub, events }
}

impl Env {
    async fn end(&self, conversation: u64, turn: usize) -> AiEvent {
        let started = Instant::now();
        loop {
            if let Some(e) = self.events.lock().iter().find(|e| {
                matches!(e,
                    AiEvent::Done { conversation: c, turn: t, .. }
                    | AiEvent::Failed { conversation: c, turn: t, .. }
                    if *c == conversation && *t == turn)
            }) {
                return e.clone();
            }
            assert!(
                started.elapsed() < WAIT,
                "kein Ende: {:#?}",
                self.events.lock()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn heartbeat(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.path().join("heartbeat.txt")).ok()
    }
}

fn opts(resume: Option<&str>, read_files: bool) -> AskOptions<'_> {
    AskOptions {
        model: None,
        keep_sessions: true,
        resume,
        working_dir: Path::new(r"C:\Users\me\AppData\Local\Scry\ai"),
        read_files,
    }
}

// ---------------------------------------------------------------------------------------------
// P6-M1 (Nachprüfung): Codex ohne Dateizugriff
// ---------------------------------------------------------------------------------------------

/// Ohne Freigabe sind die Dateiwerkzeuge in `exec` und `exec resume` aus, die übrigen Regeln
/// bleiben; mit Freigabe fehlen nur die drei Dateiwerkzeuge, alles andere bleibt gleich.
#[test]
fn codex_dateiwerkzeuge_nur_mit_freigabe_und_in_beiden_formen() {
    for resume in [None, Some("t-1")] {
        let off = args::ask(Tool::Codex, "frage", &opts(resume, false));
        let on = args::ask(Tool::Codex, "frage", &opts(resume, true));
        for f in CODEX_FILE_FEATURES {
            let flag = format!("features.{f}=false");
            assert!(off.contains(&flag), "{flag} fehlt: {off:?}");
            assert!(!on.contains(&flag), "{flag} trotz Freigabe: {on:?}");
        }
        for must in [
            "--ignore-user-config",
            "--ignore-rules",
            "approval_policy=\"never\"",
            "features.memories=false",
            "features.hooks=false",
            "features.shell_snapshot=false",
        ] {
            assert!(on.iter().any(|a| a == must), "{must} fehlt: {on:?}");
        }
        assert!(
            on.windows(2).any(|w| w == ["--sandbox", "read-only"])
                || on.contains(&"sandbox_mode=\"read-only\"".to_owned()),
            "{on:?}"
        );
        // Ohne Freigabe ist die Befehlszeile genau um die drei Abschaltungen länger.
        assert_eq!(off.len(), on.len() + 2 * CODEX_FILE_FEATURES.len());
    }
}

/// `unified_exec` lässt sich in codex-cli 0.160.1 nicht abschalten (`codex features list` mit
/// `-c features.unified_exec=false` zeigt weiter `true`), alle mitgelieferten Modelle nennen
/// `shell_type = "unified_exec"`. Ob `shell_tool=false` das Befehlswerkzeug trotzdem entfernt,
/// ist lokal nicht zu belegen. Führt Codex ohne Freigabe dennoch einen Befehl aus, muss Scry das
/// erkennen und den Lauf beenden, bevor die Ausgabe in einer weiteren Anfrage an den Anbieter
/// geht – statt die Antwort als normal anzuzeigen.
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_ohne_freigabe_ein_befehl_beendet_den_lauf() {
    let e = env_with(
        json!([{ "lines": CODEX_WITH_COMMAND, "delay_ms": 150 }]),
        false,
    );
    let id = e.hub.ask(Some(Tool::Codex), "Wie spät ist es?").unwrap();
    let end = e.end(id, 0).await;
    assert!(
        matches!(end, AiEvent::Failed { .. }),
        "Codex hat ohne Freigabe einen Befehl ausgeführt, Scry zeigt die Antwort trotzdem: {end:?}"
    );
}

/// Gegenprobe: Mit Freigabe ist ein Befehl erlaubt und die Antwort erscheint.
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_mit_freigabe_darf_befehle_ausfuehren() {
    let e = env_with(json!([{ "lines": CODEX_WITH_COMMAND }]), true);
    let id = e
        .hub
        .ask(Some(Tool::Codex), "Was steht in der Datei?")
        .unwrap();
    match e.end(id, 0).await {
        AiEvent::Done { text, .. } => assert!(text.contains("Schlüssel"), "{text}"),
        other => panic!("Antwort erwartet: {other:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// P6-N1 (Nachprüfung): Claude Code
// ---------------------------------------------------------------------------------------------

#[test]
fn claude_im_safe_mode_ohne_optionen_die_die_anmeldung_beruehren() {
    for resume in [None, Some("11111111-2222-4333-8444-555555555555")] {
        let a = args::ask(Tool::Claude, "frage", &opts(resume, false));
        for must in ["--safe-mode", "--no-chrome", "--strict-mcp-config"] {
            assert!(a.iter().any(|x| x == must), "{must} fehlt: {a:?}");
        }
        for never in [
            "--bare",
            "--setting-sources",
            "--restricted",
            "--dangerously-skip-permissions",
            "--mcp-config",
            "--settings",
        ] {
            assert!(!a.iter().any(|x| x == never), "{never}: {a:?}");
        }
        let denied = a
            .iter()
            .position(|x| x == "--disallowedTools")
            .map(|i| a[i + 1].clone())
            .unwrap();
        for tool in [
            "Bash",
            "PowerShell",
            "Read",
            "Glob",
            "Grep",
            "WebFetch",
            "Edit",
            "Write",
        ] {
            assert!(
                denied.split(',').any(|t| t == tool),
                "{tool} fehlt: {denied}"
            );
        }
        assert_eq!(&a[a.len() - 2..], ["--", "frage"]);
    }
}

// ---------------------------------------------------------------------------------------------
// P6-N5/N6 (Nachprüfung): Ende mit dem letzten Ereignis, Prozessbaum
// ---------------------------------------------------------------------------------------------

/// Die Antwort steht mit dem letzten Ereignis fest, auch wenn das Programm danach hängt. Der
/// Kindprozess, den es als Erstes gestartet hat, gehört zum Job und endet spätestens mit der
/// Gnadenfrist im Hintergrund.
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn antwort_mit_dem_letzten_ereignis_und_der_kindprozess_endet_danach() {
    let e = env_with(
        json!([{ "child": true, "lines": CLAUDE_OK, "hang": true }]),
        false,
    );
    let started = Instant::now();
    let id = e.hub.ask(Some(Tool::Claude), "hallo").unwrap();
    let end = e.end(id, 0).await;
    assert!(matches!(end, AiEvent::Done { .. }), "{end:?}");
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "Antwort erst nach {:?}",
        started.elapsed()
    );
    // Der Kindprozess schreibt alle 50 ms; nach dem Ende des Jobs bleibt die Datei stehen.
    let limit = Instant::now() + Duration::from_secs(20);
    loop {
        let a = e.heartbeat();
        tokio::time::sleep(Duration::from_millis(400)).await;
        let b = e.heartbeat();
        if a.is_some() && a == b {
            break;
        }
        assert!(Instant::now() < limit, "der Kindprozess läuft weiter");
    }
}

/// Abbruch während der Antwort: Programm und Kindprozess enden, der Zug meldet „abgebrochen“.
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn abbruch_beendet_auch_den_sofort_gestarteten_kindprozess() {
    let e = env_with(json!([{ "child": true, "lines": [], "hang": true }]), false);
    let id = e.hub.ask(Some(Tool::Claude), "hallo").unwrap();
    let limit = Instant::now() + Duration::from_secs(20);
    while e.heartbeat().is_none() {
        assert!(Instant::now() < limit, "der Kindprozess startet nicht");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    e.hub.cancel(Some(id));
    match e.end(id, 0).await {
        AiEvent::Failed { error, .. } => assert_eq!(error.code, ErrorCode::Cancelled),
        other => panic!("Abbruch erwartet: {other:?}"),
    }
    let limit = Instant::now() + Duration::from_secs(10);
    loop {
        let a = e.heartbeat();
        tokio::time::sleep(Duration::from_millis(400)).await;
        if a == e.heartbeat() {
            break;
        }
        assert!(Instant::now() < limit, "der Kindprozess läuft weiter");
    }
}

// ---------------------------------------------------------------------------------------------
// P6-M2 (Nachprüfung): Zugnummern
// ---------------------------------------------------------------------------------------------

/// `follow_up` gibt die Zugnummer zurück; eine abgelehnte Rückfrage legt keinen Zug an.
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rueckfragen_melden_ihren_zug_eine_abgelehnte_zaehlt_nicht() {
    let e = env_with(json!([{ "lines": CLAUDE_OK }]), false);
    let id = e.hub.ask(Some(Tool::Claude), "a").unwrap();
    e.end(id, 0).await;
    let refused = e.hub.follow_up(id, &"x".repeat(30_000)).unwrap_err();
    assert_eq!(refused.code, ErrorCode::TooLong);
    assert_eq!(e.hub.follow_up(id, "b").unwrap(), 1);
    e.end(id, 1).await;
    assert_eq!(e.hub.follow_up(id, "c").unwrap(), 2);
    e.end(id, 2).await;
    let view = e.hub.conversation(id).unwrap();
    let questions: Vec<&str> = view.exchanges.iter().map(|x| x.question.as_str()).collect();
    assert_eq!(questions, ["a", "b", "c"]);
}
