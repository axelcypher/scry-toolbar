//! Conversations and the questions running in them.
//!
//! The hub keeps the last few conversations in memory, nowhere else: their questions, answers
//! and the session id of the program (for follow-ups and the terminal). One question runs per
//! program; a new one cancels the one before. Every step is reported to the sink as an
//! [`AiEvent`]. Logs record lengths, durations and exit codes only.

use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::args::{self, AskOptions, PROMPT_MAX};
use crate::error::{AiError, ErrorCode, shorten};
use crate::locate::{self, Located};
use crate::parse::{ClaudeParser, CodexParser, StreamParser};
use crate::run::{self, RunEvent, RunRequest};
use crate::tool::Tool;

/// Conversations kept in memory.
pub const KEEP_CONVERSATIONS: usize = 8;
/// Questions per conversation.
pub const MAX_TURNS: usize = 50;
/// Time `--version` may take.
const VERSION_TIMEOUT: Duration = Duration::from_secs(15);

/// Settings of one program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolSettings {
    pub enabled: bool,
    pub path: Option<PathBuf>,
    pub model: Option<String>,
}

/// The hub's settings, from `[ai]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub enabled: bool,
    pub default_tool: Option<Tool>,
    pub timeout: Duration,
    /// Where the programs run; created when needed.
    pub working_dir: PathBuf,
    /// The working folder is Scry's own (created and kept empty by Scry).
    pub own_working_dir: bool,
    pub keep_sessions: bool,
    /// Codex may run commands in its read-only sandbox, and so read files
    /// (`ai.codex_read_files`); off, it has no shell and no file access.
    pub codex_read_files: bool,
    pub claude: ToolSettings,
    pub codex: ToolSettings,
}

impl Settings {
    /// The settings of `ai`; the working folder defaults to `<data_dir>/ai`.
    pub fn from_config(ai: &scry_config::Ai, data_dir: &Path) -> Self {
        let tool = |t: &scry_config::AiTool| ToolSettings {
            enabled: ai.enabled && t.enabled,
            path: t.path.clone(),
            model: t.model.clone(),
        };
        Self {
            enabled: ai.enabled,
            default_tool: ai.effective_default().map(Tool::from),
            timeout: ai.timeout.get(),
            own_working_dir: ai.working_dir.is_none(),
            working_dir: ai
                .working_dir
                .clone()
                .unwrap_or_else(|| data_dir.join("ai")),
            keep_sessions: ai.keep_sessions,
            codex_read_files: ai.codex_read_files,
            claude: tool(&ai.claude),
            codex: tool(&ai.codex),
        }
    }

    pub fn tool(&self, tool: Tool) -> &ToolSettings {
        match tool {
            Tool::Claude => &self.claude,
            Tool::Codex => &self.codex,
        }
    }
}

/// What the hub reports about a question, in order: `started`, then `delta`s and `warning`s,
/// then `done` or `failed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum AiEvent {
    Started {
        conversation: u64,
        turn: usize,
        tool: Tool,
    },
    Delta {
        conversation: u64,
        turn: usize,
        text: String,
    },
    Warning {
        conversation: u64,
        turn: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<&'static str>,
        text: String,
    },
    Done {
        conversation: u64,
        turn: usize,
        text: String,
        session_id: Option<String>,
    },
    Failed {
        conversation: u64,
        turn: usize,
        error: AiError,
    },
}

/// Receives the events (the app forwards them to the launcher).
pub type Sink = Arc<dyn Fn(AiEvent) + Send + Sync>;

/// State of one question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum ExchangeState {
    Running,
    Done,
    Failed { error: AiError },
}

/// One question and its answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExchangeView {
    pub question: String,
    pub answer: String,
    #[serde(flatten)]
    pub state: ExchangeState,
}

/// A conversation as the user interface shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConversationView {
    pub id: u64,
    pub tool: Tool,
    pub exchanges: Vec<ExchangeView>,
    /// A follow-up continues the program's session.
    pub resumable: bool,
    /// "Open in terminal" is possible.
    pub terminal: bool,
}

/// What to copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CopyWhat {
    /// The last answer.
    Answer,
    /// Every question and answer of the conversation.
    Exchange,
}

/// A program started in a new console window (through the platform's launch).
pub type TerminalLaunch = args::Terminal;

/// What the settings window shows about a program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolStatus {
    pub tool: Tool,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<locate::Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<AiError>,
}

#[derive(Debug)]
struct Conversation {
    id: u64,
    tool: Tool,
    program: Option<PathBuf>,
    session: Option<String>,
    /// The folder of the first question: the programs find their sessions by folder, so
    /// follow-ups and the terminal stay in it even if `ai.working_dir` changes meanwhile.
    folder: Folder,
    exchanges: Vec<ExchangeView>,
}

/// Where a conversation runs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Folder {
    path: PathBuf,
    /// Scry's own folder (created when needed); a configured one must exist.
    own: bool,
}

/// One question to run.
struct Turn {
    tool: Tool,
    id: u64,
    turn: usize,
    folder: Folder,
    question: String,
    /// The session to continue.
    resume: Option<String>,
    /// Earlier questions and answers, sent along when there is no session.
    history: Vec<(String, String)>,
}

#[derive(Debug, Default)]
struct State {
    next: u64,
    conversations: VecDeque<Conversation>,
    /// The running question of each program: conversation, turn and its cancellation.
    running: HashMap<Tool, (u64, usize, CancellationToken)>,
}

impl State {
    fn get_mut(&mut self, id: u64) -> Option<&mut Conversation> {
        self.conversations.iter_mut().find(|c| c.id == id)
    }
}

struct Inner {
    settings: RwLock<Settings>,
    state: Mutex<State>,
    sink: Sink,
    runtime: tokio::runtime::Handle,
    /// `PATH` as the programs are looked up; `None` reads the environment each time.
    path_var: Option<OsString>,
}

/// The conversations and their running questions. Cheap to clone.
#[derive(Clone)]
pub struct AiHub {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for AiHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiHub").finish_non_exhaustive()
    }
}

impl AiHub {
    /// A hub whose questions run on `runtime` and report to `sink`.
    pub fn new(settings: Settings, runtime: tokio::runtime::Handle, sink: Sink) -> Self {
        Self::with_path(settings, runtime, sink, None)
    }

    /// Like [`AiHub::new`], with a fixed `PATH` for finding the programs (tests).
    pub fn with_path(
        settings: Settings,
        runtime: tokio::runtime::Handle,
        sink: Sink,
        path_var: Option<OsString>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                settings: RwLock::new(settings),
                state: Mutex::new(State::default()),
                sink,
                runtime,
                path_var,
            }),
        }
    }

    /// New settings apply to the next question; running ones continue.
    pub fn set_settings(&self, settings: Settings) {
        *self.inner.settings.write() = settings;
    }

    pub fn settings(&self) -> Settings {
        self.inner.settings.read().clone()
    }

    fn path_var(&self) -> Option<OsString> {
        self.inner
            .path_var
            .clone()
            .or_else(|| std::env::var_os("PATH"))
    }

    /// Finds the program of `tool` with the current settings.
    pub fn locate(&self, tool: Tool) -> Result<Located, AiError> {
        let settings = self.settings();
        locate::locate(
            tool,
            settings.tool(tool).path.as_deref(),
            self.path_var().as_deref(),
        )
    }

    /// Asks `tool` (the default program if `None`) a new question. Returns the conversation;
    /// the answer arrives as events. A question still running for the same program is
    /// cancelled.
    pub fn ask(&self, tool: Option<Tool>, question: &str) -> Result<u64, AiError> {
        let settings = self.settings();
        let tool = tool.or(settings.default_tool).ok_or_else(disabled_error)?;
        let question = check_question(question)?;
        if !settings.enabled || !settings.tool(tool).enabled {
            return Err(disabled_error());
        }
        let id = {
            let mut state = self.inner.state.lock();
            state.next += 1;
            let id = state.next;
            state.conversations.push_back(Conversation {
                id,
                tool,
                program: None,
                session: None,
                folder: Folder {
                    path: settings.working_dir.clone(),
                    own: settings.own_working_dir,
                },
                exchanges: Vec::new(),
            });
            // Old conversations are forgotten, but not one whose question still runs.
            while state.conversations.len() > KEEP_CONVERSATIONS {
                let running: Vec<u64> = state.running.values().map(|(c, _, _)| *c).collect();
                match state
                    .conversations
                    .iter()
                    .position(|c| !running.contains(&c.id))
                {
                    Some(i) => {
                        state.conversations.remove(i);
                    }
                    None => break,
                }
            }
            id
        };
        self.start(id, question).ok_or_else(unknown_conversation)?;
        Ok(id)
    }

    /// Asks a follow-up question in conversation `id`: it continues the program's session (or,
    /// without one, sends the earlier exchange along). A question still running in it is
    /// cancelled. Returns the turn of the new question (its events carry it); a refused
    /// follow-up adds no turn.
    pub fn follow_up(&self, id: u64, question: &str) -> Result<usize, AiError> {
        let question = check_question(question)?;
        {
            let state = self.inner.state.lock();
            let c = state
                .conversations
                .iter()
                .find(|c| c.id == id)
                .ok_or_else(unknown_conversation)?;
            if c.exchanges.len() >= MAX_TURNS {
                return Err(AiError::new(
                    ErrorCode::TooLong,
                    "the conversation is long enough; start a new one",
                ));
            }
            let settings = self.settings();
            if !settings.enabled || !settings.tool(c.tool).enabled {
                return Err(disabled_error());
            }
        }
        self.start(id, question).ok_or_else(unknown_conversation)
    }

    /// Cancels the running question of conversation `id`, or every running question.
    pub fn cancel(&self, id: Option<u64>) {
        let state = self.inner.state.lock();
        for (conversation, _, token) in state.running.values() {
            if id.is_none_or(|i| i == *conversation) {
                token.cancel();
            }
        }
    }

    /// Whether a question of conversation `id` is running.
    pub fn is_running(&self, id: u64) -> bool {
        self.inner
            .state
            .lock()
            .running
            .values()
            .any(|(c, _, _)| *c == id)
    }

    /// The conversation as the user interface shows it.
    pub fn conversation(&self, id: u64) -> Option<ConversationView> {
        let keep = self.settings().keep_sessions;
        let state = self.inner.state.lock();
        state.conversations.iter().find(|c| c.id == id).map(|c| {
            let session = keep && c.session.is_some();
            ConversationView {
                id: c.id,
                tool: c.tool,
                exchanges: c.exchanges.clone(),
                resumable: session,
                terminal: session && c.program.is_some(),
            }
        })
    }

    /// Text to copy: the last answer, or the whole conversation as Markdown.
    pub fn copy_text(&self, id: u64, what: CopyWhat) -> Result<String, AiError> {
        let state = self.inner.state.lock();
        let c = state
            .conversations
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(unknown_conversation)?;
        let text = match what {
            CopyWhat::Answer => c
                .exchanges
                .iter()
                .rev()
                .map(|e| e.answer.trim())
                .find(|a| !a.is_empty())
                .unwrap_or_default()
                .to_owned(),
            // Markdown without words of any language: each question as a quote, its answer below.
            CopyWhat::Exchange => c
                .exchanges
                .iter()
                .map(|e| {
                    let quoted: Vec<String> = e
                        .question
                        .trim()
                        .lines()
                        .map(|l| format!("> {l}"))
                        .collect();
                    format!("{}\n\n{}", quoted.join("\n"), e.answer.trim())
                })
                .collect::<Vec<_>>()
                .join("\n\n---\n\n"),
        };
        if text.trim().is_empty() {
            return Err(AiError::new(ErrorCode::BadOutput, "there is no answer yet"));
        }
        Ok(text)
    }

    /// The command that continues conversation `id` in a terminal.
    pub fn terminal(&self, id: u64) -> Result<TerminalLaunch, AiError> {
        let settings = self.settings();
        let state = self.inner.state.lock();
        let c = state
            .conversations
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(unknown_conversation)?;
        let (Some(session), Some(program), true) = (
            c.session.as_deref(),
            c.program.as_deref(),
            settings.keep_sessions,
        ) else {
            return Err(AiError::new(
                ErrorCode::NoSession,
                "the program kept no session of this conversation",
            ));
        };
        let wt = locate::find_on_path("wt.exe", self.path_var().as_deref());
        Ok(args::terminal(
            c.tool,
            program,
            session,
            settings.tool(c.tool).model.as_deref(),
            &c.folder.path,
            wt.as_deref(),
        ))
    }

    /// Finds both programs and asks them for their version (the settings window). A program
    /// that is switched off is not started.
    pub async fn check(&self) -> Vec<ToolStatus> {
        let settings = self.settings();
        let mut out = Vec::new();
        for tool in Tool::ALL {
            let enabled = settings.tool(tool).enabled;
            let mut status = ToolStatus {
                tool,
                enabled,
                program: None,
                source: None,
                version: None,
                error: None,
            };
            if !enabled {
                out.push(status);
                continue;
            }
            match self.locate(tool) {
                Ok(found) => {
                    match version(&found.program).await {
                        Ok(v) => status.version = Some(v),
                        Err(e) => status.error = Some(e),
                    }
                    status.program = Some(found.program);
                    status.source = Some(found.source);
                }
                Err(e) => status.error = Some(e),
            }
            out.push(status);
        }
        out
    }

    /// Adds the question to the conversation and starts it; returns its turn (`None` if the
    /// conversation is gone).
    fn start(&self, id: u64, question: String) -> Option<usize> {
        let settings = self.settings();
        let token = CancellationToken::new();
        let prepared = {
            let mut state = self.inner.state.lock();
            let c = state.get_mut(id)?;
            let tool = c.tool;
            let folder = c.folder.clone();
            let turn = c.exchanges.len();
            let resume = if settings.keep_sessions {
                c.session.clone()
            } else {
                None
            };
            let history: Vec<(String, String)> = c
                .exchanges
                .iter()
                .filter(|e| e.state == ExchangeState::Done)
                .map(|e| (e.question.clone(), e.answer.clone()))
                .collect();
            c.exchanges.push(ExchangeView {
                question: question.clone(),
                answer: String::new(),
                state: ExchangeState::Running,
            });
            // One question per program: the one before is cancelled (it reports that itself).
            if let Some((_, _, old)) = state.running.insert(tool, (id, turn, token.clone())) {
                old.cancel();
            }
            (tool, turn, folder, resume, history)
        };
        let (tool, turn, folder, resume, history) = prepared;
        let spec = Turn {
            tool,
            id,
            turn,
            folder,
            question,
            resume,
            history,
        };
        let hub = self.clone();
        self.inner.runtime.spawn(async move {
            hub.emit(AiEvent::Started {
                conversation: id,
                turn,
                tool,
            });
            let result = hub.run_turn(&settings, &spec, &token).await;
            hub.finish(id, turn, tool, &token, result);
        });
        Some(turn)
    }

    async fn run_turn(
        &self,
        settings: &Settings,
        spec: &Turn,
        token: &CancellationToken,
    ) -> Result<run::Answer, AiError> {
        let Turn {
            tool,
            id,
            turn,
            ref folder,
            ref question,
            ref resume,
            ref history,
        } = *spec;
        let found = locate::locate(
            tool,
            settings.tool(tool).path.as_deref(),
            self.path_var().as_deref(),
        )?;
        if let Some(c) = self.inner.state.lock().get_mut(id) {
            c.program = Some(found.program.clone());
        }
        prepare_dir(folder)?;
        let prompt = if resume.is_none() && !history.is_empty() {
            args::with_history(history, question)
        } else {
            question.to_owned()
        };
        if prompt.chars().count() > PROMPT_MAX {
            return Err(too_long());
        }
        let opts = AskOptions {
            model: settings.tool(tool).model.as_deref(),
            keep_sessions: settings.keep_sessions,
            resume: resume.as_deref(),
            working_dir: &folder.path,
            read_files: settings.codex_read_files,
        };
        let req = RunRequest {
            program: found.program,
            args: args::ask(tool, &prompt, &opts),
            cwd: folder.path.clone(),
            timeout: settings.timeout,
        };
        let parser: Box<dyn StreamParser> = match tool {
            Tool::Claude => Box::new(ClaudeParser::new()),
            Tool::Codex => Box::new(CodexParser::with_file_access(settings.codex_read_files)),
        };
        tracing::info!(
            tool = tool.id(),
            conversation = id,
            turn,
            question_chars = prompt.chars().count(),
            resumed = resume.is_some(),
            "AI question started"
        );
        let hub = self.clone();
        run::run(&req, parser, token, move |event| {
            hub.progress(id, turn, event)
        })
        .await
    }

    fn progress(&self, id: u64, turn: usize, event: RunEvent) {
        match event {
            RunEvent::Session(session) => {
                if let Some(c) = self.inner.state.lock().get_mut(id) {
                    c.session = Some(session);
                }
            }
            RunEvent::Delta(text) => {
                if let Some(e) = self
                    .inner
                    .state
                    .lock()
                    .get_mut(id)
                    .and_then(|c| c.exchanges.get_mut(turn))
                {
                    e.answer.push_str(&text);
                }
                self.emit(AiEvent::Delta {
                    conversation: id,
                    turn,
                    text,
                });
            }
            RunEvent::Warning { code, text } => self.emit(AiEvent::Warning {
                conversation: id,
                turn,
                code,
                text: shorten(&text, 1000),
            }),
        }
    }

    fn finish(
        &self,
        id: u64,
        turn: usize,
        tool: Tool,
        token: &CancellationToken,
        result: Result<run::Answer, AiError>,
    ) {
        let event = {
            let mut state = self.inner.state.lock();
            if state
                .running
                .get(&tool)
                .is_some_and(|(c, t, _)| *c == id && *t == turn)
            {
                state.running.remove(&tool);
            }
            // After a forbidden tool the program's session may hold what the tool read; it is
            // never resumed (nor opened in the terminal): a follow-up starts a new session with
            // only the completed exchanges.
            if matches!(&result, Err(e) if e.code == ErrorCode::ToolUsed)
                && let Some(c) = state.get_mut(id)
            {
                c.session = None;
            }
            let session = state.get_mut(id).and_then(|c| c.session.clone());
            let exchange = state.get_mut(id).and_then(|c| c.exchanges.get_mut(turn));
            match result {
                Ok(answer) => {
                    tracing::info!(
                        tool = tool.id(),
                        conversation = id,
                        turn,
                        answer_chars = answer.text.chars().count(),
                        ms = u64::try_from(answer.duration.as_millis()).unwrap_or(u64::MAX),
                        exit_code = ?answer.exit_code,
                        "AI answer complete"
                    );
                    if let Some(e) = exchange {
                        e.answer = answer.text.clone();
                        e.state = ExchangeState::Done;
                    }
                    AiEvent::Done {
                        conversation: id,
                        turn,
                        text: answer.text,
                        session_id: answer.session.or(session),
                    }
                }
                Err(error) => {
                    tracing::info!(
                        tool = tool.id(),
                        conversation = id,
                        turn,
                        code = error.code.as_str(),
                        exit_code = ?error.exit_code,
                        cancelled = token.is_cancelled(),
                        "AI question failed"
                    );
                    if let Some(e) = exchange {
                        e.state = ExchangeState::Failed {
                            error: error.clone(),
                        };
                    }
                    AiEvent::Failed {
                        conversation: id,
                        turn,
                        error,
                    }
                }
            }
        };
        self.emit(event);
    }

    fn emit(&self, event: AiEvent) {
        (self.inner.sink)(event);
    }
}

fn disabled_error() -> AiError {
    AiError::new(ErrorCode::Disabled, "the AI tools are switched off")
}

fn unknown_conversation() -> AiError {
    AiError::new(
        ErrorCode::UnknownConversation,
        "the conversation is no longer available; ask again",
    )
}

fn too_long() -> AiError {
    AiError::new(
        ErrorCode::TooLong,
        format!("the question is longer than {PROMPT_MAX} characters"),
    )
}

fn check_question(question: &str) -> Result<String, AiError> {
    let q = question.trim();
    if q.is_empty() {
        return Err(AiError::new(
            ErrorCode::EmptyQuestion,
            "the question is empty",
        ));
    }
    if q.chars().count() > PROMPT_MAX {
        return Err(too_long());
    }
    Ok(q.to_owned())
}

/// Creates Scry's own working folder; a configured one must exist.
fn prepare_dir(folder: &Folder) -> Result<(), AiError> {
    let dir = &folder.path;
    if folder.own {
        std::fs::create_dir_all(dir).map_err(|e| {
            AiError::new(
                ErrorCode::WorkingDir,
                format!("cannot create {}", dir.display()),
            )
            .with_detail(e.to_string())
        })?;
    } else if !dir.is_dir() {
        return Err(AiError::new(
            ErrorCode::WorkingDir,
            format!("{} is not a folder", dir.display()),
        )
        .with_detail(dir.display().to_string()));
    }
    Ok(())
}

/// The first line of `<program> --version`.
async fn version(program: &Path) -> Result<String, AiError> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .env_remove("CLAUDECODE");
    #[cfg(windows)]
    cmd.creation_flags(run::CREATE_NO_WINDOW);
    let output = tokio::time::timeout(VERSION_TIMEOUT, cmd.output())
        .await
        .map_err(|_| AiError::new(ErrorCode::Timeout, "the program did not tell its version"))?
        .map_err(|e| {
            AiError::new(
                ErrorCode::Spawn,
                format!("cannot start {}", program.display()),
            )
            .with_detail(e.to_string())
        })?;
    let text = String::from_utf8_lossy(&output.stdout);
    let first = text.lines().map(str::trim).find(|l| !l.is_empty());
    match (output.status.success(), first) {
        (true, Some(v)) => Ok(shorten(v, 100)),
        _ => Err(
            AiError::new(ErrorCode::ExitCode, "the program did not tell its version")
                .with_exit_code(output.status.code()),
        ),
    }
}
