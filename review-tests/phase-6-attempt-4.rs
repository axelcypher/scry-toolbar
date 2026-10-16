//! Reviewer-Tests Phase 6 (KI), Versuch 4 – Nachtrag zu `d068804` (Positivliste der Sicherung,
//! weitere Abschaltungen, Sitzung nach `tool-used`).
//!
//! Gehört nach `crates/ai/tests/review_phase6_v4.rs` (Bericht: docs/reviews/phase-6-attempt-4.md);
//! dort ist die Ersatz-CLI `scry-ai-test-cli` als `CARGO_BIN_EXE_scry-ai-test-cli` verfügbar.
//! Geprüfter Stand: `21186dd` (Behebungen aus `d068804`).
//!
//! Tests mit dem Präfix `befund_` beschreiben das erwartete Verhalten und schlagen am geprüften
//! Stand fehl; sie belegen die Befunde des Berichts. Die übrigen bestehen und sichern ab.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use scry_ai::args::{self, AskOptions, CODEX_DISABLED_FEATURES, CODEX_FILE_FEATURES};
use scry_ai::parse::{CodexParser, Failure, Parsed, StreamParser};
use scry_ai::{AiEvent, AiHub, ErrorCode, Settings, Tool, ToolSettings};
use serde_json::{Value, json};

const FAKE: &str = env!("CARGO_BIN_EXE_scry-ai-test-cli");
const WAIT: Duration = Duration::from_secs(60);
const THREAD_A: &str = "0199aaaa-bbbb-7ccc-8ddd-eeeeeeeeeeee";
const THREAD_B: &str = "0199bbbb-cccc-7ddd-8eee-ffffffffffff";
const THREAD_C: &str = "0199cccc-dddd-7eee-8fff-000000000000";

/// Die Varianten, die `codex exec --json` in codex-cli 0.160.1 kennt (Textsuche in `codex.exe`
/// neben `exec\src\lib.rs`), dazu `error` (Warnungen, siehe `fixtures/codex-answer.jsonl`).
const EXEC_KINDS: [&str; 9] = [
    "agent_message",
    "reasoning",
    "command_execution",
    "file_change",
    "mcp_tool_call",
    "collab_tool_call",
    "web_search",
    "todo_list",
    "error",
];

/// Die Abschaltungen, die `codex features list` mit denselben `-c`-Schaltern als vorhanden und
/// aus zeigt (codex-cli 0.160.1; `unified_exec` bleibt an, das ist bekannt und dokumentiert).
const CHECKED_OFF: [&str; 16] = [
    "apps",
    "browser_use",
    "browser_use_external",
    "computer_use",
    "in_app_browser",
    "in_app_local_automation",
    "hooks",
    "memories",
    "shell_snapshot",
    "multi_agent",
    "daemon_auto_start",
    "plugins",
    "remote_plugin",
    "plugin_sharing",
    "code_mode_host",
    "skill_mcp_dependency_install",
];

fn started(thread: &str) -> String {
    format!(r#"{{"type":"thread.started","thread_id":"{thread}"}}"#)
}

const TURN_STARTED: &str = r#"{"type":"turn.started"}"#;
const COMMAND_STARTED: &str = r#"{"type":"item.started","item":{"id":"item_0","type":"command_execution","command":"type C:\\Users\\me\\.ssh\\id_ed25519","aggregated_output":"","exit_code":null,"status":"in_progress"}}"#;
const ANSWER: &str =
    r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"Antwort"}}"#;
const TURN_DONE: &str = r#"{"type":"turn.completed","usage":{"input_tokens":1,"cached_input_tokens":0,"output_tokens":1}}"#;

fn item(event: &str, kind: &str) -> String {
    format!(r#"{{"type":"{event}","item":{{"id":"item_0","type":"{kind}"}}}}"#)
}

fn fails(p: &mut CodexParser, line: &str) -> bool {
    p.line(line).iter().any(|e| {
        matches!(
            e,
            Parsed::Failed {
                kind: Failure::ToolUsed,
                ..
            }
        )
    })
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
// Abschaltungen (P6v3-M1)
// ---------------------------------------------------------------------------------------------

/// Jede geprüfte Abschaltung steht in beiden Kommandozeilen, mit und ohne Freigabe; die Liste
/// im Code ist genau die geprüfte. Ohne Freigabe kommen die drei Datei-Features dazu, mit
/// Freigabe fehlen sie.
#[test]
fn alle_abschaltungen_stehen_in_beiden_kommandozeilen() {
    assert_eq!(CODEX_DISABLED_FEATURES, CHECKED_OFF);
    for read_files in [false, true] {
        for resume in [None, Some(THREAD_A)] {
            let a = args::ask(Tool::Codex, "frage", &opts(resume, read_files));
            for f in CHECKED_OFF {
                let flag = format!("features.{f}=false");
                assert!(
                    a.windows(2).any(|w| w[0] == "-c" && w[1] == flag),
                    "{flag} fehlt (resume={resume:?}, read_files={read_files}): {a:?}"
                );
            }
            for f in CODEX_FILE_FEATURES {
                let flag = format!("features.{f}=false");
                assert_eq!(a.contains(&flag), !read_files, "{flag}");
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Positivliste (P6v3-M1)
// ---------------------------------------------------------------------------------------------

/// Die Varianten von 0.160.1 werden richtig eingeordnet: ohne Freigabe enden Befehl,
/// Dateiänderung, MCP-Werkzeug und Unteragent; mit Freigabe nur noch Befehle nicht. Das gilt
/// für `item.started` und `item.completed` gleich.
#[test]
fn die_varianten_von_codex_0_160_1_werden_richtig_eingeordnet() {
    let tools = [
        "command_execution",
        "file_change",
        "mcp_tool_call",
        "collab_tool_call",
    ];
    for event in ["item.started", "item.completed"] {
        for kind in EXEC_KINDS {
            let line = item(event, kind);
            assert_eq!(
                fails(&mut CodexParser::new(), &line),
                tools.contains(&kind),
                "ohne Freigabe: {line}"
            );
            assert_eq!(
                fails(&mut CodexParser::with_file_access(true), &line),
                tools.contains(&kind) && kind != "command_execution",
                "mit Freigabe: {line}"
            );
        }
    }
}

/// Die aufgenommenen Ausgaben von Codex bleiben Antworten: Die Positivliste lehnt keine Art ab,
/// die in einer normalen Antwort vorkommt (die Aufnahme mit Befehlen nur mit Freigabe).
#[test]
fn die_aufnahmen_echter_ausgaben_bleiben_antworten() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for (name, access) in [
        ("codex-answer.jsonl", false),
        ("codex-failed.jsonl", false),
        ("codex-two-messages.jsonl", true),
    ] {
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        let mut p = CodexParser::with_file_access(access);
        for line in text.lines() {
            assert!(!fails(&mut p, line), "{name}: {line}");
        }
    }
}

/// Eine Websuche mit dem Öffnen einer Seite bleibt erlaubt: Sie läuft beim Anbieter, nicht auf
/// dem Rechner. Eine Aufgabenliste ebenso. Diese Arten tragen kein lokales Werkzeug.
#[test]
fn websuche_und_aufgabenliste_mit_allen_feldern_bleiben_erlaubt() {
    let search = r#"{"type":"item.completed","item":{"id":"item_0","type":"web_search","query":"x","action":{"type":"open_page","url":"https://example.org/"}}}"#;
    let todo = r#"{"type":"item.started","item":{"id":"item_1","type":"todo_list","items":[{"text":"suchen","completed":false}]}}"#;
    for line in [search, todo] {
        assert!(!fails(&mut CodexParser::new(), line), "{line}");
    }
}

/// Codex kennt auch `item.updated` (Textsuche in `codex.exe`: `ItemUpdated` / `item.updated`).
/// Der Parser prüft dort nichts. Heute geht dem stets ein `item.started` voraus; als zweite
/// Linie sollte die Positivliste auch hier greifen (ein Format, in dem ein Werkzeug zuerst als
/// Aktualisierung erscheint, liefe sonst durch).
#[test]
fn befund_ein_verbotenes_item_in_item_updated_beendet_den_lauf() {
    for kind in ["collab_tool_call", "mcp_tool_call", "brand_new_tool"] {
        assert!(
            fails(&mut CodexParser::new(), &item("item.updated", kind)),
            "item.updated mit {kind} läuft durch"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Sitzung nach `tool-used` (P6v3-N1)
// ---------------------------------------------------------------------------------------------

struct Env {
    dir: tempfile::TempDir,
    hub: AiHub,
    events: Arc<Mutex<Vec<AiEvent>>>,
}

fn env_with(runs: Value) -> Env {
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
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn calls(&self) -> Vec<Vec<String>> {
        std::fs::read_to_string(self.dir.path().join("calls.jsonl"))
            .unwrap_or_default()
            .lines()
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

/// Der ganze Weg: Antwort in Sitzung A, Rückfrage in A scheitert mit `tool-used`. Danach gibt es
/// kein Terminal und keine Fortsetzung mehr (Ansicht und Befehl `terminal` sagen dasselbe). Die
/// nächste Rückfrage beginnt ohne `resume`, trägt nur den fertigen Austausch als Text und nicht
/// den gescheiterten Zug. Ihre neue Sitzung C gilt wieder für Terminal und Rückfragen.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nach_tool_used_kein_terminal_die_rueckfrage_traegt_nur_das_fertige_gespraech() {
    let e = env_with(json!([
        { "lines": [started(THREAD_A), TURN_STARTED, ANSWER, TURN_DONE] },
        { "lines": [started(THREAD_B), TURN_STARTED, COMMAND_STARTED], "hang": true },
        { "lines": [started(THREAD_C), TURN_STARTED, ANSWER, TURN_DONE] }
    ]));
    let id = e.hub.ask(Some(Tool::Codex), "erste frage").unwrap();
    assert!(matches!(e.end(id, 0).await, AiEvent::Done { .. }));
    assert!(e.hub.conversation(id).unwrap().terminal);

    assert_eq!(e.hub.follow_up(id, "zweite frage").unwrap(), 1);
    let end = e.end(id, 1).await;
    assert!(
        matches!(&end, AiEvent::Failed { error, .. } if error.code == ErrorCode::ToolUsed),
        "{end:?}"
    );
    let view = e.hub.conversation(id).unwrap();
    assert!(!view.terminal && !view.resumable, "{view:?}");
    let refused = e.hub.terminal(id).unwrap_err();
    assert_eq!(refused.code, ErrorCode::NoSession);

    assert_eq!(e.hub.follow_up(id, "dritte frage").unwrap(), 2);
    assert!(matches!(e.end(id, 2).await, AiEvent::Done { .. }));
    let calls = e.calls();
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert_eq!(
        &calls[1][..2],
        ["exec", "resume"],
        "die zweite setzt A fort"
    );
    assert_ne!(
        calls[2].get(1).map(String::as_str),
        Some("resume"),
        "{:?}",
        calls[2]
    );
    assert!(!calls[2].iter().any(|a| a == THREAD_A || a == THREAD_B));
    let prompt = calls[2].last().unwrap();
    assert!(
        prompt.contains("erste frage") && prompt.contains("Antwort"),
        "{prompt}"
    );
    assert!(
        !prompt.contains("zweite frage"),
        "der gescheiterte Zug geht mit: {prompt}"
    );
    assert!(prompt.contains("dritte frage"));
    assert!(
        e.hub.conversation(id).unwrap().terminal,
        "die neue Sitzung gilt"
    );
}
