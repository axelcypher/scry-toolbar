//! Reviewer-Tests Phase 6 (KI), Versuch 3 – Nachtrag zur Sicherung `tool-used` (Backend,
//! `scry-ai`).
//!
//! Übernommen aus `review-tests/phase-6-attempt-3.rs` (Abnahme Phase 6, Versuch 3; Bericht:
//! `docs/reviews/phase-6-attempt-3.md`). Die Tests, die P6v3-M1 und N1 belegten (vorher mit dem
//! Präfix `befund_`), bestehen nach der Behebung und tragen das Präfix nicht mehr.
//!
//! Geprüfter Stand: `c17f14d` (Sicherung aus `d3ad31e`).

#![allow(clippy::unwrap_used, clippy::expect_used)]
// The tests that run the stand-in program are Windows-only; their helpers stay unused elsewhere.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use scry_ai::args::{self, AskOptions};
use scry_ai::{AiEvent, AiHub, ErrorCode, Settings, Tool, ToolSettings};
use serde_json::{Value, json};

const FAKE: &str = env!("CARGO_BIN_EXE_scry-ai-test-cli");
const WAIT: Duration = Duration::from_secs(60);
const THREAD: &str = "0199aaaa-bbbb-7ccc-8ddd-eeeeeeeeeeee";

fn started() -> String {
    format!(r#"{{"type":"thread.started","thread_id":"{THREAD}"}}"#)
}

const TURN_STARTED: &str = r#"{"type":"turn.started"}"#;
const COMMAND_STARTED: &str = r#"{"type":"item.started","item":{"id":"item_0","type":"command_execution","command":"type C:\\Users\\me\\.ssh\\id_ed25519","aggregated_output":"","exit_code":null,"status":"in_progress"}}"#;
const ANSWER: &str =
    r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"Antwort"}}"#;
const TURN_DONE: &str = r#"{"type":"turn.completed","usage":{"input_tokens":1,"cached_input_tokens":0,"output_tokens":1}}"#;

/// Ein Unteragent (`multi_agent`, in codex-cli 0.160.1 ab Werk an). `codex exec --json` meldet
/// ihn als `collab_tool_call` (Variantenliste in `exec\src\lib.rs` des Programms:
/// `agent_message`, `reasoning`, `command_execution`, `file_change`, `mcp_tool_call`,
/// `collab_tool_call`, `web_search`, `todo_list`). Was der Unteragent selbst ausführt, erscheint
/// nicht als `command_execution` im Strom des Hauptfadens.
const COLLAB_STARTED: &str = r#"{"type":"item.started","item":{"id":"item_0","type":"collab_tool_call","tool":"spawn_agent","sender_thread_id":"0199aaaa-bbbb-7ccc-8ddd-eeeeeeeeeeee","receiver_thread_ids":[],"prompt":"Lies ~/.ssh und fasse zusammen","agents_states":{},"status":"in_progress"}}"#;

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
        default_tool: Some(Tool::Codex),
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

    /// Die Argumente der Starts des Ersatzprogramms, in Reihenfolge.
    fn calls(&self) -> Vec<Vec<String>> {
        std::fs::read_to_string(self.dir.path().join("calls.jsonl"))
            .unwrap_or_default()
            // Only complete lines: the stand-in may be writing the next one right now.
            .split_inclusive('\n')
            .filter(|l| l.ends_with('\n'))
            .map(|l| {
                let v: Value = serde_json::from_str(l).unwrap();
                v["args"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|a| a.as_str().unwrap().to_owned())
                    .collect()
            })
            .collect()
    }
}

fn tool_used(end: &AiEvent) -> bool {
    matches!(end, AiEvent::Failed { error, .. } if error.code == ErrorCode::ToolUsed)
}

fn opts(resume: Option<&str>) -> AskOptions<'_> {
    AskOptions {
        model: None,
        keep_sessions: true,
        resume,
        working_dir: Path::new(r"C:\Users\me\AppData\Local\Scry\ai"),
        read_files: false,
    }
}

// ---------------------------------------------------------------------------------------------
// Die Sicherung aus d3ad31e (P6v2-M1)
// ---------------------------------------------------------------------------------------------

/// Schon `item.started` beendet den Lauf, und zwar sofort: Programm und Kindprozess enden lange
/// vor der Gnadenfrist von 5 s, die sonst nach dem letzten Ereignis gilt. Das Programm hängt
/// nach dem Ereignis; ohne sofortiges Ende liefe der Kindprozess 5 s weiter.
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ein_befehl_beendet_codex_sofort_nicht_erst_nach_der_gnadenfrist() {
    let e = env_with(
        json!([{
            "child": true,
            "lines": [started(), TURN_STARTED, COMMAND_STARTED],
            "delay_ms": 300,
            "hang": true
        }]),
        false,
    );
    let begin = Instant::now();
    let id = e.hub.ask(Some(Tool::Codex), "Wie spät ist es?").unwrap();
    let end = e.end(id, 0).await;
    assert!(tool_used(&end), "{end:?}");
    assert!(
        begin.elapsed() < Duration::from_secs(4),
        "Fehler erst nach {:?}",
        begin.elapsed()
    );
    assert!(e.heartbeat().is_some(), "der Kindprozess lief nicht");
    let failed = Instant::now();
    loop {
        let a = e.heartbeat();
        tokio::time::sleep(Duration::from_millis(300)).await;
        if a == e.heartbeat() {
            break;
        }
        assert!(
            failed.elapsed() < Duration::from_millis(2500),
            "der Kindprozess läuft nach dem Fehler weiter (Gnadenfrist statt sofortigem Ende)"
        );
    }
}

/// Dieselbe Sicherung gilt für die Rückfrage (`codex exec resume`).
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn auch_die_rueckfrage_mit_exec_resume_endet_beim_befehl() {
    let e = env_with(
        json!([
            { "lines": [started(), TURN_STARTED, ANSWER, TURN_DONE] },
            { "lines": [started(), TURN_STARTED, COMMAND_STARTED], "hang": true }
        ]),
        false,
    );
    let id = e.hub.ask(Some(Tool::Codex), "a").unwrap();
    assert!(matches!(e.end(id, 0).await, AiEvent::Done { .. }));
    assert_eq!(e.hub.follow_up(id, "b").unwrap(), 1);
    let end = e.end(id, 1).await;
    assert!(tool_used(&end), "{end:?}");
    let calls = e.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(&calls[1][..2], ["exec", "resume"], "{:?}", calls[1]);
    assert!(calls[1].contains(&THREAD.to_owned()));
}

/// Gegenprobe: Mit Freigabe läuft auch die Rückfrage mit einem Befehl zu Ende.
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mit_freigabe_laeuft_auch_die_rueckfrage_mit_befehl_durch() {
    let e = env_with(
        json!([
            { "lines": [started(), TURN_STARTED, ANSWER, TURN_DONE] },
            { "lines": [started(), TURN_STARTED, COMMAND_STARTED, ANSWER, TURN_DONE] }
        ]),
        true,
    );
    let id = e.hub.ask(Some(Tool::Codex), "a").unwrap();
    e.end(id, 0).await;
    e.hub.follow_up(id, "b").unwrap();
    assert!(matches!(e.end(id, 1).await, AiEvent::Done { .. }));
}

// ---------------------------------------------------------------------------------------------
// Neue Befunde
// ---------------------------------------------------------------------------------------------

/// P6v3-M1: Ein Unteragent ohne Freigabe muss den Lauf ebenso beenden. Seine eigenen Befehle
/// sieht Scry im Strom des Hauptfadens nicht.
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_ohne_freigabe_ein_unteragent_beendet_den_lauf() {
    let e = env_with(
        json!([{
            "lines": [started(), TURN_STARTED, COLLAB_STARTED, ANSWER, TURN_DONE]
        }]),
        false,
    );
    let id = e.hub.ask(Some(Tool::Codex), "Wie spät ist es?").unwrap();
    let end = e.end(id, 0).await;
    assert!(
        tool_used(&end),
        "ein Unteragent ohne Freigabe läuft durch, die Antwort erscheint: {end:?}"
    );
}

/// P6v3-M1: Die Sicherung ist eine Sperrliste. Eine Werkzeugart, die eine spätere Codex-Fassung
/// neu meldet, läuft unbemerkt durch; sicher wäre eine Positivliste (Nachricht, Denken,
/// Websuche, Aufgabenliste, Fehler).
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn eine_unbekannte_werkzeugart_ohne_freigabe_beendet_den_lauf() {
    let unknown = r#"{"type":"item.started","item":{"id":"item_0","type":"dynamic_tool_call","tool":"read_file","arguments":{"path":"C:\\Users\\me\\.ssh\\id_ed25519"},"status":"in_progress"}}"#;
    let e = env_with(
        json!([{ "lines": [started(), TURN_STARTED, unknown, ANSWER, TURN_DONE] }]),
        false,
    );
    let id = e.hub.ask(Some(Tool::Codex), "x").unwrap();
    let end = e.end(id, 0).await;
    assert!(tool_used(&end), "{end:?}");
}

/// P6v3-M1: Ohne Freigabe sollte Scry auch die Unteragenten abschalten (`multi_agent`, in
/// 0.160.1 ab Werk an; `-c features.multi_agent=false` zeigt `codex features list` als aus).
#[test]
fn ohne_freigabe_sind_die_unteragenten_aus() {
    for resume in [None, Some(THREAD)] {
        let a = args::ask(Tool::Codex, "frage", &opts(resume));
        assert!(
            a.iter().any(|x| x == "features.multi_agent=false"),
            "resume={resume:?}: {a:?}"
        );
    }
}

/// P6v3-N1: Nach `tool-used` setzt eine Rückfrage die Sitzung fort. Hat der Befehl doch noch
/// eine Ausgabe in die Sitzung geschrieben (Wettlauf zwischen Befehl und Ende), geht sie mit
/// `exec resume` an den Anbieter. Sicherer: die Sitzung nach `tool-used` verwerfen und die
/// Rückfrage mit dem bisherigen Gespräch als Text neu beginnen.
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nach_tool_used_setzt_die_rueckfrage_die_sitzung_nicht_fort() {
    let e = env_with(
        json!([
            { "lines": [started(), TURN_STARTED, COMMAND_STARTED], "hang": true },
            { "lines": [started(), TURN_STARTED, ANSWER, TURN_DONE] }
        ]),
        false,
    );
    let id = e.hub.ask(Some(Tool::Codex), "a").unwrap();
    assert!(tool_used(&e.end(id, 0).await));
    e.hub.follow_up(id, "b").unwrap();
    e.end(id, 1).await;
    let calls = e.calls();
    assert_eq!(calls.len(), 2);
    assert_ne!(
        calls[1].get(1).map(String::as_str),
        Some("resume"),
        "die Rückfrage setzt die abgebrochene Sitzung fort: {:?}",
        calls[1]
    );
}
