//! Reviewer-Tests Phase 6 (KI), Versuch 1 (Backend, `scry-ai`).
//!
//! Übernommen aus `review-tests/phase-6-attempt-1.rs` (Abnahme Phase 6, Versuch 1; Bericht:
//! `docs/reviews/phase-6-attempt-1.md`). Die Tests, die P6-M3, N1, N2 und N3 belegten (vorher mit
//! dem Präfix `befund_`), bestehen nach der Behebung und tragen das Präfix nicht mehr.
//!
//! Geprüfter Stand: `7f46027`. Angepasst nach P6-M1: `Settings` hat das Feld `codex_read_files`
//! und `AskOptions` das Feld `read_files` (beide aus: Codex ohne Dateizugriff).

#![allow(clippy::unwrap_used, clippy::expect_used)]
// The tests that run the stand-in program are Windows-only; their helpers stay unused elsewhere.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use scry_ai::args::{self, AskOptions};
use scry_ai::parse::{Failure, classify};
use scry_ai::{AiEvent, AiHub, ErrorCode, ExchangeState, Settings, Tool, ToolSettings};
use serde_json::{Value, json};

const FAKE: &str = env!("CARGO_BIN_EXE_scry-ai-test-cli");
const WAIT: Duration = Duration::from_secs(60);

const CLAUDE_OK: &[&str] = &[
    r#"{"type":"system","subtype":"init","session_id":"11111111-2222-4333-8444-555555555555"}"#,
    r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"OK"}}}"#,
    r#"{"type":"result","subtype":"success","is_error":false,"result":"OK","session_id":"11111111-2222-4333-8444-555555555555"}"#,
];

struct Env {
    dir: tempfile::TempDir,
    hub: AiHub,
    events: Arc<Mutex<Vec<AiEvent>>>,
}

fn write_fake(dir: &Path, runs: &Value) {
    std::fs::write(
        dir.join("fake.json"),
        serde_json::to_string(&json!({ "runs": runs })).unwrap(),
    )
    .unwrap();
}

fn env(runs: Value) -> Env {
    let dir = tempfile::tempdir().unwrap();
    write_fake(dir.path(), &runs);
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
        codex_read_files: false,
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
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    fn calls_in(dir: &Path) -> Vec<Value> {
        std::fs::read_to_string(dir.join("calls.jsonl"))
            .unwrap_or_default()
            // Only complete lines: the stand-in may be writing the next one right now.
            .split_inclusive('\n')
            .filter(|l| l.ends_with('\n'))
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn args(&self, call: usize) -> Vec<String> {
        Self::calls_in(self.dir.path())[call]["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_owned())
            .collect()
    }
}

fn code_of(e: &AiEvent) -> ErrorCode {
    match e {
        AiEvent::Failed { error, .. } => error.code,
        other => panic!("Fehler erwartet, bekommen: {other:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// Argumente und Werkzeugregeln
// ---------------------------------------------------------------------------------------------

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fragen_kommen_wortgetreu_hinter_doppelstrich_an_auch_bei_rueckfragen() {
    let e = env(json!([{ "lines": CLAUDE_OK }]));
    let q = "--resume x \"zitiert\"\nzweite Zeile ü & | %PATH% ^ \\";
    let id = e.hub.ask(Some(Tool::Claude), q).unwrap();
    e.end(id, 0).await;
    let a = e.args(0);
    assert_eq!(&a[a.len() - 2..], ["--", q.trim()]);
    e.hub.follow_up(id, q).unwrap();
    e.end(id, 1).await;
    let a = e.args(1);
    assert_eq!(&a[a.len() - 2..], ["--", q.trim()]);
    // Die Sitzung steht vor dem Doppelstrich.
    let resume = a.iter().position(|x| x == "--resume").unwrap();
    assert!(resume < a.len() - 2);
}

#[test]
fn codex_bleibt_in_beiden_formen_schreibgeschuetzt_und_ohne_nutzerkonfiguration() {
    let dir = Path::new(r"C:\Users\me\AppData\Local\Scry\ai");
    for resume in [None, Some("t-1")] {
        let a = args::ask(
            Tool::Codex,
            "frage",
            &AskOptions {
                model: Some("model-x"),
                keep_sessions: true,
                resume,
                working_dir: dir,
                read_files: false,
            },
        );
        assert!(a.contains(&"--ignore-user-config".to_owned()), "{a:?}");
        assert!(a.contains(&"approval_policy=\"never\"".to_owned()), "{a:?}");
        assert!(
            a.windows(2).any(|w| w == ["--sandbox", "read-only"])
                || a.contains(&"sandbox_mode=\"read-only\"".to_owned()),
            "{a:?}"
        );
        assert!(!a.iter().any(|x| x.contains("danger")), "{a:?}");
        assert_eq!(&a[a.len() - 2..], ["--", "frage"]);
    }
}

// P6-M3: Eigene Ausführungsregeln des Nutzers (`~/.codex/rules`, `.rules`) können Befehle
// freigeben; `--ignore-rules` gibt es in `exec` und `exec resume` (Hilfe von codex-cli 0.160.1).
#[test]
fn codex_laedt_keine_eigenen_ausfuehrungsregeln() {
    for resume in [None, Some("t-1")] {
        let a = args::ask(
            Tool::Codex,
            "frage",
            &AskOptions {
                model: None,
                keep_sessions: true,
                resume,
                working_dir: Path::new(r"C:\x"),
                read_files: false,
            },
        );
        assert!(a.contains(&"--ignore-rules".to_owned()), "{a:?}");
    }
}

// P6-N1: Claude Code kennt `--no-chrome`; ohne die Option hängt es von den Einstellungen des
// Nutzers ab, ob die Browser-Anbindung im Druckmodus zur Verfügung steht.
#[test]
fn claude_ohne_browser_anbindung() {
    let a = args::ask(
        Tool::Claude,
        "frage",
        &AskOptions {
            model: None,
            keep_sessions: true,
            resume: None,
            working_dir: Path::new(r"C:\x"),
            read_files: false,
        },
    );
    assert!(a.contains(&"--no-chrome".to_owned()), "{a:?}");
}

// ---------------------------------------------------------------------------------------------
// Sitzungen und Arbeitsordner
// ---------------------------------------------------------------------------------------------

// P6-N2: Claude Code findet Sitzungen über den Ordner. Wird `ai.working_dir` zwischen zwei Fragen
// geändert, läuft die Rückfrage (und das Terminal) im neuen Ordner und findet die Sitzung nicht.
// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rueckfrage_und_terminal_bleiben_im_ordner_der_sitzung() {
    let e = env(json!([{ "lines": CLAUDE_OK }]));
    let id = e.hub.ask(Some(Tool::Claude), "eins").unwrap();
    e.end(id, 0).await;
    let other = tempfile::tempdir().unwrap();
    write_fake(other.path(), &json!([{ "lines": CLAUDE_OK }]));
    let mut s = e.hub.settings();
    s.working_dir = other.path().to_path_buf();
    e.hub.set_settings(s);
    assert_eq!(e.hub.terminal(id).unwrap().cwd, e.dir.path(), "Terminal");
    e.hub.follow_up(id, "zwei").unwrap();
    e.end(id, 1).await;
    assert_eq!(
        Env::calls_in(e.dir.path()).len(),
        2,
        "die Rückfrage lief im neuen Ordner"
    );
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sitzungs_ids_die_wie_optionen_aussehen_werden_nie_weitergegeben() {
    let e = env(json!([{ "lines": [
        r#"{"type":"system","subtype":"init","session_id":"--dangerously-skip-permissions"}"#,
        r#"{"type":"result","subtype":"success","is_error":false,"result":"OK","session_id":"x & calc"}"#
    ] }, { "lines": CLAUDE_OK }]));
    let id = e.hub.ask(Some(Tool::Claude), "eins").unwrap();
    assert!(matches!(
        e.end(id, 0).await,
        AiEvent::Done {
            session_id: None,
            ..
        }
    ));
    assert_eq!(e.hub.terminal(id).unwrap_err().code, ErrorCode::NoSession);
    e.hub.follow_up(id, "zwei").unwrap();
    e.end(id, 1).await;
    let a = e.args(1);
    assert!(
        !a.iter()
            .any(|x| x.contains("dangerously") || x == "--resume"),
        "{a:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// Ablauf: Abbruch, Neuladen
// ---------------------------------------------------------------------------------------------

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn eine_rueckfrage_waehrend_der_antwort_bricht_die_alte_ab() {
    let e = env(json!([{ "lines": [CLAUDE_OK[0]], "hang": true }, { "lines": CLAUDE_OK }]));
    let id = e.hub.ask(Some(Tool::Claude), "eins").unwrap();
    let started = Instant::now();
    while Env::calls_in(e.dir.path()).is_empty() {
        assert!(started.elapsed() < WAIT);
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    // Die Sitzung aus `init` ist schon bekannt.
    tokio::time::sleep(Duration::from_millis(300)).await;
    e.hub.follow_up(id, "zwei").unwrap();
    assert_eq!(code_of(&e.end(id, 0).await), ErrorCode::Cancelled);
    assert!(matches!(e.end(id, 1).await, AiEvent::Done { .. }));
    let v = e.hub.conversation(id).unwrap();
    assert!(matches!(v.exchanges[0].state, ExchangeState::Failed { .. }));
    assert_eq!(v.exchanges[1].state, ExchangeState::Done);
    assert!(!e.hub.is_running(id));
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ausschalten_beim_neuladen_laesst_die_laufende_antwort_enden_und_sperrt_rueckfragen() {
    let e = env(json!([{ "lines": CLAUDE_OK, "delay_ms": 400 }]));
    let id = e.hub.ask(Some(Tool::Claude), "eins").unwrap();
    let mut s = e.hub.settings();
    s.enabled = false;
    s.claude.enabled = false;
    e.hub.set_settings(s);
    assert!(matches!(e.end(id, 0).await, AiEvent::Done { .. }));
    assert_eq!(
        e.hub.follow_up(id, "zwei").unwrap_err().code,
        ErrorCode::Disabled
    );
    // Die abgelehnte Rückfrage legt im Backend keinen Zug an (siehe P6-M2 in der Oberfläche).
    assert_eq!(e.hub.conversation(id).unwrap().exchanges.len(), 1);
}

// ---------------------------------------------------------------------------------------------
// Fehlertexte
// ---------------------------------------------------------------------------------------------

// P6-N3: Die Erkennung sucht Teilwörter im ganzen Text: jede Zahl mit „429“, jedes „/login“ und
// „unauthorized“ zählt. Ein Fehler wie „Zeile 14290“ wird so zum Nutzungslimit.
#[test]
fn zahlen_mit_429_sind_kein_nutzungslimit() {
    assert_eq!(
        classify("failed to parse the response at byte 14290"),
        Failure::Other
    );
    assert_eq!(
        classify("unexpected status 429 Too Many Requests"),
        Failure::RateLimited
    );
}
