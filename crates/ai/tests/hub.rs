//! The hub and the runner against a stand-in program (`scry-ai-test-cli`), which records how it
//! was started and prints what `fake.json` in its working folder says.
//!
//! Timing-based checks use generous limits: the machine may be busy with other builds.

#![allow(clippy::unwrap_used, clippy::expect_used)]
// The tests that run the stand-in program are Windows-only; their helpers stay unused elsewhere.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use scry_ai::{AiEvent, AiHub, CopyWhat, ErrorCode, ExchangeState, Settings, Tool, ToolSettings};
use serde_json::{Value, json};
use tokio::sync::Notify;

const FAKE: &str = env!("CARGO_BIN_EXE_scry-ai-test-cli");
const WAIT: Duration = Duration::from_secs(60);

fn fixture_lines(name: &str) -> Vec<String> {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
    .lines()
    .map(str::to_owned)
    .collect()
}

struct Env {
    dir: tempfile::TempDir,
    hub: AiHub,
    events: Arc<Mutex<Vec<AiEvent>>>,
    notify: Arc<Notify>,
}

fn settings(dir: &Path, keep_sessions: bool, timeout: Duration) -> Settings {
    let tool = ToolSettings {
        enabled: true,
        path: Some(PathBuf::from(FAKE)),
        model: None,
    };
    Settings {
        enabled: true,
        default_tool: Some(Tool::Claude),
        timeout,
        working_dir: dir.to_path_buf(),
        own_working_dir: false,
        keep_sessions,
        codex_read_files: false,
        claude: tool.clone(),
        codex: tool,
    }
}

fn env_with(runs: Value, keep_sessions: bool, timeout: Duration) -> Env {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("fake.json"),
        serde_json::to_string(&json!({ "runs": runs })).unwrap(),
    )
    .unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let notify = Arc::new(Notify::new());
    let (e, n) = (events.clone(), notify.clone());
    let hub = AiHub::with_path(
        settings(dir.path(), keep_sessions, timeout),
        tokio::runtime::Handle::current(),
        Arc::new(move |event| {
            e.lock().push(event);
            n.notify_waiters();
        }),
        Some(OsString::new()),
    );
    Env {
        dir,
        hub,
        events,
        notify,
    }
}

fn env(runs: Value) -> Env {
    env_with(runs, true, Duration::from_secs(120))
}

impl Env {
    /// Waits for the end (`done` or `failed`) of `turn` of `conversation`.
    async fn end(&self, conversation: u64, turn: usize) -> AiEvent {
        let started = Instant::now();
        loop {
            let notified = self.notify.notified();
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
                "no end: {:#?}",
                self.events.lock()
            );
            let _ = tokio::time::timeout(Duration::from_millis(200), notified).await;
        }
    }

    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.dir.path().join("calls.jsonl"))
            .unwrap_or_default()
            // Only complete lines: the stand-in may be writing the next one right now.
            .split_inclusive('\n')
            .filter(|l| l.ends_with('\n'))
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn args(&self, call: usize) -> Vec<String> {
        self.calls()[call]["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_owned())
            .collect()
    }

    fn deltas(&self, conversation: u64, turn: usize) -> Vec<String> {
        self.events
            .lock()
            .iter()
            .filter_map(|e| match e {
                AiEvent::Delta {
                    conversation: c,
                    turn: t,
                    text,
                } if *c == conversation && *t == turn => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn warnings(&self) -> Vec<(Option<&'static str>, String)> {
        self.events
            .lock()
            .iter()
            .filter_map(|e| match e {
                AiEvent::Warning { code, text, .. } => Some((*code, text.clone())),
                _ => None,
            })
            .collect()
    }

    async fn wait_for_file(&self, name: &str) {
        let started = Instant::now();
        while !self.dir.path().join(name).exists() {
            assert!(started.elapsed() < WAIT, "{name} did not appear");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

fn error_of(event: &AiEvent) -> &scry_ai::AiError {
    match event {
        AiEvent::Failed { error, .. } => error,
        other => panic!("expected a failure, got {other:?}"),
    }
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_streams_an_answer_from_the_recorded_output() {
    let env = env(json!([{ "lines": fixture_lines("claude-answer.jsonl"), "delay_ms": 5 }]));
    let id = env.hub.ask(Some(Tool::Claude), "  Say OK  ").unwrap();
    let end = env.end(id, 0).await;
    assert_eq!(
        end,
        AiEvent::Done {
            conversation: id,
            turn: 0,
            text: "OK".into(),
            session_id: Some("11111111-2222-4333-8444-555555555555".into()),
        }
    );
    assert_eq!(env.deltas(id, 0), ["O", "K"]);
    assert!(matches!(
        env.events.lock()[0],
        AiEvent::Started { conversation, turn: 0, tool: Tool::Claude } if conversation == id
    ));

    let call = &env.calls()[0];
    let args = env.args(0);
    assert_eq!(args[0], "-p");
    assert!(args.windows(2).any(|w| w == ["--tools", "WebSearch"]));
    assert!(args.contains(&"--strict-mcp-config".to_owned()));
    assert_eq!(&args[args.len() - 2..], ["--", "Say OK"]);
    assert!(!args.contains(&"--resume".to_owned()));
    // stdin is closed and the program runs in the working folder.
    assert_eq!(call["stdin"], "eof");
    assert_eq!(
        Path::new(call["cwd"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        env.dir.path().canonicalize().unwrap()
    );

    let view = env.hub.conversation(id).unwrap();
    assert_eq!(view.exchanges[0].question, "Say OK");
    assert_eq!(view.exchanges[0].answer, "OK");
    assert_eq!(view.exchanges[0].state, ExchangeState::Done);
    assert!(view.resumable && view.terminal);
    assert!(!env.hub.is_running(id));
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn follow_ups_resume_the_session() {
    let env = env(json!([
        { "lines": fixture_lines("claude-answer.jsonl") },
        { "lines": fixture_lines("claude-tools.jsonl") }
    ]));
    let id = env.hub.ask(Some(Tool::Claude), "first").unwrap();
    env.end(id, 0).await;
    assert_eq!(env.hub.follow_up(id, "second").unwrap(), 1);
    let end = env.end(id, 1).await;
    assert!(matches!(&end, AiEvent::Done { text, .. } if text.ends_with("newest edition.")));
    let args = env.args(1);
    let at = args.iter().position(|a| a == "--resume").unwrap();
    assert_eq!(args[at + 1], "11111111-2222-4333-8444-555555555555");
    assert_eq!(&args[args.len() - 2..], ["--", "second"]);
    // The second answer brought a new session id.
    let t = env.hub.terminal(id).unwrap();
    assert_eq!(t.program, PathBuf::from(FAKE));
    assert_eq!(t.args, ["--resume", "22222222-3333-4444-8555-666666666666"]);
    assert_eq!(t.cwd, env.dir.path());
    assert_eq!(env.hub.conversation(id).unwrap().exchanges.len(), 2);
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_runs_exec_and_resumes_its_thread() {
    // The second recording comes from a run with a shell; without file access its commands
    // would end the run, so they are left out here.
    let two: Vec<String> = fixture_lines("codex-two-messages.jsonl")
        .into_iter()
        .filter(|l| !l.contains("command_execution"))
        .collect();
    let env = env(json!([
        { "lines": fixture_lines("codex-answer.jsonl") },
        { "lines": two }
    ]));
    let id = env.hub.ask(Some(Tool::Codex), "hello").unwrap();
    let end = env.end(id, 0).await;
    assert!(
        matches!(&end, AiEvent::Done { text, session_id: Some(s), .. }
            if text == "OK" && s == "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"),
        "{end:?}"
    );
    // Configuration notes are warnings, the answer still arrives.
    assert_eq!(env.warnings().len(), 2);
    let args = env.args(0);
    assert_eq!(&args[..2], ["exec", "--json"]);
    assert!(args.windows(2).any(|w| w == ["--sandbox", "read-only"]));
    assert!(
        args.windows(2)
            .any(|w| w[0] == "-C" && Path::new(&w[1]) == env.dir.path())
    );

    env.hub.follow_up(id, "more").unwrap();
    env.end(id, 1).await;
    let args = env.args(1);
    assert_eq!(&args[..2], ["exec", "resume"]);
    assert!(args.contains(&"sandbox_mode=\"read-only\"".to_owned()));
    assert_eq!(
        &args[args.len() - 3..],
        ["aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee", "--", "more"]
    );
    assert_eq!(
        env.hub.copy_text(id, CopyWhat::Answer).unwrap(),
        "First part.\n\nSecond part with `code`."
    );
    assert_eq!(
        env.hub.copy_text(id, CopyWhat::Exchange).unwrap(),
        "> hello\n\nOK\n\n---\n\n> more\n\nFirst part.\n\nSecond part with `code`."
    );
    let t = env.hub.terminal(id).unwrap();
    assert_eq!(t.args, ["resume", "cccccccc-dddd-4eee-8fff-000000000000"]);
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_kept_sessions_follow_ups_carry_the_exchange() {
    let env = env_with(
        json!([{ "lines": fixture_lines("claude-answer.jsonl") }]),
        false,
        Duration::from_secs(120),
    );
    let id = env.hub.ask(Some(Tool::Claude), "first").unwrap();
    env.end(id, 0).await;
    assert!(env.args(0).contains(&"--no-session-persistence".to_owned()));
    env.hub.follow_up(id, "second").unwrap();
    env.end(id, 1).await;
    let args = env.args(1);
    assert!(!args.contains(&"--resume".to_owned()));
    let prompt = args.last().unwrap();
    assert!(prompt.contains("first") && prompt.contains("OK") && prompt.ends_with("second"));
    let view = env.hub.conversation(id).unwrap();
    assert!(!view.resumable && !view.terminal);
    assert_eq!(env.hub.terminal(id).unwrap_err().code, ErrorCode::NoSession);
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn questions_reach_the_program_verbatim_without_a_shell() {
    let env = env(json!([{ "lines": fixture_lines("claude-answer.jsonl") }]));
    let question = r#"-x & echo pwned > pwned.txt | type %PATH% ^& "quoted" \"#;
    let id = env.hub.ask(Some(Tool::Claude), question).unwrap();
    env.end(id, 0).await;
    assert_eq!(env.args(0).last().unwrap(), question);
    assert!(!env.dir.path().join("pwned.txt").exists());
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelling_ends_the_whole_process_tree() {
    let env = env(json!([{ "lines": [], "child": true, "hang": true }]));
    let id = env.hub.ask(Some(Tool::Claude), "wait").unwrap();
    env.wait_for_file("heartbeat.txt").await;
    assert!(env.hub.is_running(id));
    env.hub.cancel(Some(id));
    let end = env.end(id, 0).await;
    assert_eq!(error_of(&end).code, ErrorCode::Cancelled);
    // The child the program started is gone as well: its heartbeat stops.
    let beat = env.dir.path().join("heartbeat.txt");
    let started = Instant::now();
    loop {
        let before = std::fs::read_to_string(&beat).unwrap_or_default();
        tokio::time::sleep(Duration::from_millis(600)).await;
        let after = std::fs::read_to_string(&beat).unwrap_or_default();
        if before == after {
            break;
        }
        assert!(started.elapsed() < WAIT, "the child is still running");
    }
    let view = env.hub.conversation(id).unwrap();
    assert!(matches!(
        &view.exchanges[0].state,
        ExchangeState::Failed { error } if error.code == ErrorCode::Cancelled
    ));
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_question_cancels_the_running_one() {
    let env = env(json!([
        { "lines": [], "hang": true },
        { "lines": fixture_lines("claude-answer.jsonl") }
    ]));
    let first = env.hub.ask(Some(Tool::Claude), "slow").unwrap();
    // Wait until it runs, then ask again.
    let started = Instant::now();
    while env.calls().is_empty() {
        assert!(started.elapsed() < WAIT);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let second = env.hub.ask(Some(Tool::Claude), "fast").unwrap();
    assert_ne!(first, second);
    assert_eq!(
        error_of(&env.end(first, 0).await).code,
        ErrorCode::Cancelled
    );
    assert!(matches!(env.end(second, 0).await, AiEvent::Done { .. }));
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hanging_program_times_out() {
    let env = env_with(
        json!([{ "lines": ["{\"type\":\"system\",\"subtype\":\"init\"}"], "hang": true, "child": true }]),
        true,
        Duration::from_millis(2500),
    );
    let started = Instant::now();
    let id = env.hub.ask(None, "never answered").unwrap();
    let end = env.end(id, 0).await;
    assert_eq!(error_of(&end).code, ErrorCode::Timeout);
    assert!(started.elapsed() >= Duration::from_millis(2400));
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn login_and_limit_problems_are_recognised() {
    let env = env(json!([
        { "lines": fixture_lines("claude-not-logged-in.jsonl") },
        { "lines": fixture_lines("claude-rate-limited.jsonl") },
        { "lines": [], "stderr": "Error: Not logged in. Run codex login.", "exit_code": 1 },
        { "lines": fixture_lines("codex-failed.jsonl"), "exit_code": 1 }
    ]));
    let a = env.hub.ask(Some(Tool::Claude), "a").unwrap();
    assert_eq!(error_of(&env.end(a, 0).await).code, ErrorCode::NotLoggedIn);
    let b = env.hub.ask(Some(Tool::Claude), "b").unwrap();
    let e = error_of(&env.end(b, 0).await).clone();
    assert_eq!(e.code, ErrorCode::RateLimited);
    assert!(e.detail.unwrap().contains("hit your limit"));
    let c = env.hub.ask(Some(Tool::Codex), "c").unwrap();
    assert_eq!(error_of(&env.end(c, 0).await).code, ErrorCode::NotLoggedIn);
    let d = env.hub.ask(Some(Tool::Codex), "d").unwrap();
    assert_eq!(error_of(&env.end(d, 0).await).code, ErrorCode::NotLoggedIn);
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exit_codes_and_missing_answers() {
    let env = env(json!([
        { "lines": ["not json"], "stderr": "line 1\nboom happened", "exit_code": 3 },
        { "lines": [] },
        { "lines": fixture_lines("claude-garbage.jsonl") }
    ]));
    let a = env.hub.ask(Some(Tool::Claude), "a").unwrap();
    let e = error_of(&env.end(a, 0).await).clone();
    assert_eq!(e.code, ErrorCode::ExitCode);
    assert_eq!(e.exit_code, Some(3));
    assert!(e.detail.unwrap().contains("boom happened"));
    let b = env.hub.ask(Some(Tool::Claude), "b").unwrap();
    assert_eq!(error_of(&env.end(b, 0).await).code, ErrorCode::BadOutput);
    let c = env.hub.ask(Some(Tool::Claude), "c").unwrap();
    assert!(matches!(env.end(c, 0).await, AiEvent::Done { text, .. } if text == "Still fine."));
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn output_is_bounded() {
    let env = env(json!([
        { "long_line_bytes": 5_000_000, "lines": fixture_lines("claude-answer.jsonl") },
        { "flood_bytes": 70_000_000u64 }
    ]));
    // A line longer than the limit is skipped with a warning; the program is a JSON stream, so
    // it comes first here and the answer still arrives.
    let a = env.hub.ask(Some(Tool::Claude), "a").unwrap();
    assert!(matches!(env.end(a, 0).await, AiEvent::Done { text, .. } if text == "OK"));
    assert!(
        env.warnings()
            .iter()
            .any(|(code, _)| *code == Some("overlong-line")),
        "{:?}",
        env.warnings()
    );
    let b = env.hub.ask(Some(Tool::Claude), "b").unwrap();
    assert_eq!(error_of(&env.end(b, 0).await).code, ErrorCode::BadOutput);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refusals_before_starting() {
    let env = env(json!([{ "lines": fixture_lines("claude-answer.jsonl") }]));
    assert_eq!(
        env.hub.ask(None, "   ").unwrap_err().code,
        ErrorCode::EmptyQuestion
    );
    assert_eq!(
        env.hub.ask(None, &"x".repeat(30_000)).unwrap_err().code,
        ErrorCode::TooLong
    );
    assert_eq!(
        env.hub.follow_up(999, "x").unwrap_err().code,
        ErrorCode::UnknownConversation
    );
    let mut s = env.hub.settings();
    s.codex.enabled = false;
    env.hub.set_settings(s.clone());
    assert_eq!(
        env.hub.ask(Some(Tool::Codex), "x").unwrap_err().code,
        ErrorCode::Disabled
    );
    // A missing program is reported as the answer's failure.
    s.claude.path = Some(env.dir.path().join("missing.exe"));
    env.hub.set_settings(s);
    let id = env.hub.ask(None, "x").unwrap();
    assert_eq!(error_of(&env.end(id, 0).await).code, ErrorCode::NotFound);
    assert!(env.calls().is_empty(), "nothing was started");
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_settings_check_finds_programs_and_their_version() {
    let env = env(json!([]));
    let mut s = env.hub.settings();
    s.codex.path = None;
    env.hub.set_settings(s);
    let status = env.hub.check().await;
    assert_eq!(status[0].tool, Tool::Claude);
    assert_eq!(status[0].version.as_deref(), Some("9.9.9 (test cli)"));
    assert_eq!(status[0].program.as_deref(), Some(Path::new(FAKE)));
    // An empty PATH: Codex is not found.
    assert_eq!(status[1].error.as_ref().unwrap().code, ErrorCode::NotFound);
    assert!(env.calls().is_empty(), "--version is not a question");
    // A program that is switched off is not started.
    let mut s = env.hub.settings();
    s.claude.enabled = false;
    env.hub.set_settings(s);
    let status = env.hub.check().await;
    assert!(!status[0].enabled && status[0].version.is_none() && status[0].error.is_none());
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_answer_stands_once_the_final_event_arrived() {
    // The program prints its result, then does not exit.
    let env = env(
        json!([{ "lines": fixture_lines("claude-answer.jsonl"), "hang": true, "child": true }]),
    );
    let id = env.hub.ask(Some(Tool::Claude), "q").unwrap();
    let started = Instant::now();
    while env.deltas(id, 0).len() < 2 {
        assert!(started.elapsed() < WAIT);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    // Esc now ends the lingering program, but the complete answer is kept.
    env.hub.cancel(Some(id));
    assert!(matches!(env.end(id, 0).await, AiEvent::Done { text, .. } if text == "OK"));
    assert!(!env.hub.is_running(id));
}

/// Whether the heartbeat file of the stand-in's child changes within 300 ms (it is written
/// every 50 ms while the child lives).
async fn heartbeat_moves(env: &Env) -> bool {
    let beat = env.dir.path().join("heartbeat.txt");
    let before = std::fs::read_to_string(&beat).unwrap_or_default();
    tokio::time::sleep(Duration::from_millis(300)).await;
    std::fs::read_to_string(&beat).unwrap_or_default() != before
}

/// Waits until the heartbeat file of the stand-in's child stops changing.
async fn heartbeat_stops(env: &Env) {
    let beat = env.dir.path().join("heartbeat.txt");
    let started = Instant::now();
    loop {
        let before = std::fs::read_to_string(&beat).unwrap_or_default();
        tokio::time::sleep(Duration::from_millis(600)).await;
        let after = std::fs::read_to_string(&beat).unwrap_or_default();
        if before == after {
            break;
        }
        assert!(started.elapsed() < WAIT, "the child is still running");
    }
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_answer_is_reported_with_the_final_event_and_the_program_ends_later() {
    // The program prints its result and then neither exits nor lets its child go.
    let env = env(
        json!([{ "lines": fixture_lines("claude-answer.jsonl"), "hang": true, "child": true }]),
    );
    let id = env.hub.ask(Some(Tool::Claude), "q").unwrap();
    assert!(matches!(env.end(id, 0).await, AiEvent::Done { text, .. } if text == "OK"));
    assert!(!env.hub.is_running(id));
    // No wait for the exit of the program: when the answer is reported, the child it started is
    // still alive (its heartbeat moves on). Waiting for the exit would have taken EXIT_GRACE and
    // ended the child first. Checked by the heartbeat instead of the elapsed time, which also
    // counts the start of the program and varies with the load of the machine.
    env.wait_for_file("heartbeat.txt").await;
    assert!(
        heartbeat_moves(&env).await,
        "the answer was reported only after the program ended"
    );
    // It is ended in the background, with everything it started.
    heartbeat_stops(&env).await;
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_child_started_at_once_ends_with_the_question() {
    // The stand-in starts its child before anything else and then exits at once: the child
    // belongs to the job all the same (the program was resumed only once it was in the job).
    let env = env(json!([{ "lines": [], "child": true, "exit_code": 3 }]));
    let id = env.hub.ask(Some(Tool::Claude), "q").unwrap();
    assert_eq!(error_of(&env.end(id, 0).await).code, ErrorCode::ExitCode);
    env.wait_for_file("heartbeat.txt").await;
    heartbeat_stops(&env).await;
}

// Windows only: Scry starts only `.exe` programs, and the stand-in is one only there.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_follow_up_adds_no_turn() {
    let env = env(json!([{ "lines": fixture_lines("claude-answer.jsonl") }]));
    let id = env.hub.ask(Some(Tool::Claude), "q").unwrap();
    env.end(id, 0).await;
    let long = "x".repeat(scry_ai::args::PROMPT_MAX + 1);
    assert_eq!(
        env.hub.follow_up(id, &long).unwrap_err().code,
        ErrorCode::TooLong
    );
    // The next one is turn 1, the number its events carry.
    assert_eq!(env.hub.follow_up(id, "next").unwrap(), 1);
    assert!(matches!(env.end(id, 1).await, AiEvent::Done { .. }));
    assert_eq!(env.hub.conversation(id).unwrap().exchanges.len(), 2);
}
