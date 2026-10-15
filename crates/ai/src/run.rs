//! Running one question: start the program, read its output, end it.
//!
//! The program is started directly (no shell), with its arguments as a vector, stdin connected
//! to nothing (Codex would otherwise wait for more input), stdout read line by line and stderr
//! kept (only its end) for error messages. On Windows it runs without a console window and in a
//! job object ([`scry_win::job::ProcessTree`]), so cancelling, a time-out or the end of the
//! question ends every process it started. The program is created suspended and runs only once
//! it is in the job, so nothing it starts escapes the job; if it cannot be put into one, it is
//! ended before it ran and the question fails.
//!
//! The answer is complete with the program's final event: it is reported at once, and the
//! program is given a few seconds to exit in the background before it is ended.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio_util::sync::CancellationToken;

use crate::error::{AiError, ErrorCode};
use crate::parse::{Failure, Parsed, StreamParser};

/// Longest line read from a program; longer ones are skipped.
pub const LINE_MAX: usize = 4 << 20;
/// Most output read from a program for one question; the program is ended beyond.
pub const OUTPUT_MAX: usize = 64 << 20;
/// Longest answer kept (characters); the rest is dropped with a warning.
pub const ANSWER_MAX: usize = 1 << 20;
/// How much of the end of the error output is kept.
pub const STDERR_MAX: usize = 16 << 10;
/// No console window for the program (Scry has none to share).
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// How long a program may take to exit after its final event or the end of its output.
const EXIT_GRACE: Duration = Duration::from_secs(5);
/// How long output is still read after the program exited (a helper it left behind may hold
/// its output open; it is ended with the job).
const DRAIN: Duration = Duration::from_secs(1);

/// What to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRequest {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub timeout: Duration,
}

/// Progress of a running question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEvent {
    Session(String),
    Delta(String),
    Warning {
        code: Option<&'static str>,
        text: String,
    },
}

/// A complete answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub text: String,
    pub session: Option<String>,
    pub exit_code: Option<i32>,
    pub duration: Duration,
}

/// Starts the program and waits for its answer; `on_event` sees the progress. Cancelling
/// `cancel` ends the program (and everything it started) and returns
/// [`ErrorCode::Cancelled`].
pub async fn run(
    req: &RunRequest,
    mut parser: Box<dyn StreamParser>,
    cancel: &CancellationToken,
    mut on_event: impl FnMut(RunEvent) + Send,
) -> Result<Answer, AiError> {
    let started = Instant::now();
    let mut cmd = tokio::process::Command::new(&req.program);
    cmd.args(&req.args)
        .current_dir(&req.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        // Set by Claude Code in its own sessions; Scry is not one.
        .env_remove("CLAUDECODE");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW | scry_win::job::CREATE_SUSPENDED);
    let mut child = cmd.spawn().map_err(|e| {
        let code = if e.kind() == std::io::ErrorKind::NotFound {
            ErrorCode::NotFound
        } else {
            ErrorCode::Spawn
        };
        AiError::new(code, format!("cannot start {}", req.program.display()))
            .with_detail(e.to_string())
    })?;
    let tree = confine(&mut child, Tree::adopt).await?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stderr_task = tokio::spawn(async move {
        match stderr {
            Some(s) => read_tail(s, STDERR_MAX).await,
            None => String::new(),
        }
    });

    let deadline = tokio::time::sleep(req.timeout);
    tokio::pin!(deadline);
    let drain = tokio::time::sleep(DRAIN);
    tokio::pin!(drain);
    let mut state = State::default();
    let mut ended: Option<AiError> = None;
    // The program exited while its output was still being read.
    let mut exited: Option<std::process::ExitStatus> = None;

    if let Some(stdout) = stdout {
        let mut reader = BufReader::with_capacity(64 << 10, stdout);
        let mut lines = LineReader::default();
        loop {
            let line = tokio::select! {
                () = cancel.cancelled() => {
                    ended = Some(AiError::new(ErrorCode::Cancelled, "cancelled"));
                    break;
                }
                () = &mut deadline => {
                    ended = Some(timeout_error(req.timeout));
                    break;
                }
                status = child.wait(), if exited.is_none() => {
                    // What is left in the pipe is still read; a helper that keeps it open
                    // does not hold up the answer.
                    exited = Some(status.unwrap_or_default());
                    drain.as_mut().reset(tokio::time::Instant::now() + DRAIN);
                    continue;
                }
                () = &mut drain, if exited.is_some() => break,
                line = lines.next(&mut reader, LINE_MAX) => line,
            };
            if exited.is_some() {
                drain.as_mut().reset(tokio::time::Instant::now() + DRAIN);
            }
            match line {
                Ok(Line::Eof) | Err(_) => break,
                Ok(Line::TooLong(n)) => {
                    state.read += n;
                    if !state.warned_line {
                        state.warned_line = true;
                        on_event(RunEvent::Warning {
                            code: Some("overlong-line"),
                            text: "a line of output was too long and was skipped".to_owned(),
                        });
                    }
                }
                Ok(Line::Text(n)) => {
                    state.read += n;
                    let text = String::from_utf8_lossy(lines.text());
                    let text = text.trim_end_matches(['\r', '\n']);
                    for parsed in parser.line(text) {
                        state.apply(parsed, &mut on_event);
                    }
                    // The final event: the answer is complete, whatever else the program does
                    // before it exits.
                    if state.done.is_some() || state.failed.is_some() {
                        break;
                    }
                }
            }
            if state.read > OUTPUT_MAX {
                ended = Some(AiError::new(
                    ErrorCode::BadOutput,
                    "the program printed far more than an answer; it was ended",
                ));
                break;
            }
        }
    }

    // The final event arrived: the answer stands and is reported now. The program may take a
    // moment to exit; it is given EXIT_GRACE in the background and then ended with everything
    // it started.
    if ended.is_none() && (state.done.is_some() || state.failed.is_some()) {
        // A forbidden tool: end the program now, before it can send what the tool read.
        if matches!(state.failed, Some((Failure::ToolUsed, _))) {
            tree.kill();
            let _ = child.start_kill();
        }
        tokio::spawn(async move {
            let _ = tokio::time::timeout(EXIT_GRACE, child.wait()).await;
            tree.kill();
            let _ = child.start_kill();
            let _ = child.wait().await;
        });
        drop(stderr_task);
        return finish(state, None, started.elapsed(), &mut on_event);
    }

    // The output has ended (or the question): wait for the program to exit, within limits.
    let status = if ended.is_some() {
        None
    } else if exited.is_some() {
        exited
    } else {
        tokio::select! {
            () = cancel.cancelled() => {
                ended = Some(AiError::new(ErrorCode::Cancelled, "cancelled"));
                None
            }
            () = &mut deadline => {
                ended = Some(timeout_error(req.timeout));
                None
            }
            status = tokio::time::timeout(EXIT_GRACE, child.wait()) => status.ok().and_then(Result::ok),
        }
    };
    let status = match status {
        Some(s) => Some(s),
        None => {
            tree.kill();
            let _ = child.start_kill();
            tokio::time::timeout(Duration::from_secs(5), child.wait())
                .await
                .ok()
                .and_then(Result::ok)
        }
    };
    // Helpers the program left behind end with it.
    tree.kill();
    let stderr = tokio::time::timeout(Duration::from_secs(2), stderr_task)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let exit_code = status.and_then(|s| s.code());
    let duration = started.elapsed();

    if let Some(e) = ended {
        return Err(e);
    }
    let said = [state.last_error.as_deref(), Some(stderr.trim())]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if exit_code != Some(0) {
        let kind = crate::parse::classify(&said);
        if kind != Failure::Other {
            return Err(failure(kind, &said));
        }
        return Err(AiError::new(
            ErrorCode::ExitCode,
            match exit_code {
                Some(c) => format!("the program ended with exit code {c}"),
                None => "the program was ended".to_owned(),
            },
        )
        .with_detail(last_lines(&said, 6))
        .with_exit_code(exit_code));
    }
    if !state.text.trim().is_empty() {
        // Ended normally after an answer, without the final event.
        return Ok(Answer {
            text: state.text,
            session: state.session,
            exit_code,
            duration,
        });
    }
    Err(AiError::new(
        ErrorCode::BadOutput,
        "the program ended without an answer; is it Claude Code or Codex?",
    )
    .with_detail(last_lines(&said, 6)))
}

/// The answer (or failure) after the program's final event.
fn finish(
    state: State,
    exit_code: Option<i32>,
    duration: Duration,
    on_event: &mut impl FnMut(RunEvent),
) -> Result<Answer, AiError> {
    if let Some((kind, message)) = state.failed {
        return Err(failure(kind, &message));
    }
    let mut text = state.text;
    if text.trim().is_empty()
        && let Some(Some(own)) = state.done
    {
        on_event(RunEvent::Delta(own.clone()));
        text = own;
    }
    Ok(Answer {
        text,
        session: state.session,
        exit_code,
        duration,
    })
}

/// Puts the (suspended) program into a process tree with `adopt` and lets it run. If that fails,
/// the program is ended before it ran a single instruction and the question fails: a program
/// outside the job could leave processes behind that Scry can no longer end.
async fn confine(
    child: &mut tokio::process::Child,
    adopt: impl FnOnce(&tokio::process::Child) -> Result<Tree, String>,
) -> Result<Tree, AiError> {
    match adopt(child) {
        Ok(tree) => Ok(tree),
        Err(e) => {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
            Err(AiError::new(
                ErrorCode::Spawn,
                "cannot run the program in a job object, so it was not started",
            )
            .with_detail(e))
        }
    }
}

fn timeout_error(limit: Duration) -> AiError {
    AiError::new(
        ErrorCode::Timeout,
        format!(
            "no answer within {}s; the program was ended",
            limit.as_secs()
        ),
    )
}

fn failure(kind: Failure, message: &str) -> AiError {
    let (code, text) = match kind {
        Failure::NotLoggedIn => (ErrorCode::NotLoggedIn, "the program is not signed in"),
        Failure::RateLimited => (ErrorCode::RateLimited, "the usage limit is reached"),
        Failure::ToolUsed => (
            ErrorCode::ToolUsed,
            "the program started a command or a file change without file access; it was ended",
        ),
        Failure::Other => (ErrorCode::Failed, "the program reported an error"),
    };
    AiError::new(code, text).with_detail(message)
}

fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// What the parser reported so far.
#[derive(Default)]
struct State {
    text: String,
    chars: usize,
    truncated: bool,
    session: Option<String>,
    done: Option<Option<String>>,
    failed: Option<(Failure, String)>,
    last_error: Option<String>,
    read: usize,
    warned_line: bool,
}

impl State {
    fn apply(&mut self, parsed: Parsed, on_event: &mut impl FnMut(RunEvent)) {
        match parsed {
            Parsed::Session(id) => {
                if crate::args::is_session_id(&id) && self.session.as_deref() != Some(&id) {
                    self.session = Some(id.clone());
                    on_event(RunEvent::Session(id));
                }
            }
            Parsed::Delta(text) => {
                if self.truncated {
                    return;
                }
                let n = text.chars().count();
                if self.chars + n > ANSWER_MAX {
                    let keep: String = text.chars().take(ANSWER_MAX - self.chars).collect();
                    self.chars = ANSWER_MAX;
                    self.text.push_str(&keep);
                    self.truncated = true;
                    if !keep.is_empty() {
                        on_event(RunEvent::Delta(keep));
                    }
                    on_event(RunEvent::Warning {
                        code: Some("truncated"),
                        text: "the answer is very long; the rest was left out".to_owned(),
                    });
                    return;
                }
                self.chars += n;
                self.text.push_str(&text);
                on_event(RunEvent::Delta(text));
            }
            Parsed::Warning { code, text } => on_event(RunEvent::Warning { code, text }),
            Parsed::Error(message) => self.last_error = Some(message),
            Parsed::Done { text } => self.done = Some(text),
            Parsed::Failed { kind, message } => {
                self.failed.get_or_insert((kind, message));
            }
        }
    }
}

enum Line {
    Text(usize),
    TooLong(usize),
    Eof,
}

/// Reads lines of at most `max` bytes (longer ones are counted, not kept). Cancel-safe: a line
/// read in part when [`LineReader::next`] is cancelled is continued by the next call.
#[derive(Default)]
struct LineReader {
    buf: Vec<u8>,
    total: usize,
    too_long: bool,
    /// The last call returned a complete line; the next one starts a new one.
    complete: bool,
}

impl LineReader {
    async fn next<R: AsyncBufRead + Unpin>(
        &mut self,
        reader: &mut R,
        max: usize,
    ) -> std::io::Result<Line> {
        if self.complete {
            self.buf.clear();
            self.total = 0;
            self.too_long = false;
            self.complete = false;
        }
        loop {
            let chunk = reader.fill_buf().await?;
            if chunk.is_empty() {
                self.complete = true;
                return Ok(if self.total == 0 {
                    Line::Eof
                } else if self.too_long {
                    Line::TooLong(self.total)
                } else {
                    Line::Text(self.total)
                });
            }
            let (part, found) = match chunk.iter().position(|b| *b == b'\n') {
                Some(i) => (&chunk[..=i], true),
                None => (chunk, false),
            };
            let n = part.len();
            if !self.too_long {
                if self.buf.len() + n > max {
                    self.too_long = true;
                    self.buf.clear();
                } else {
                    self.buf.extend_from_slice(part);
                }
            }
            reader.consume(n);
            self.total += n;
            if found {
                self.complete = true;
                return Ok(if self.too_long {
                    Line::TooLong(self.total)
                } else {
                    Line::Text(self.total)
                });
            }
        }
    }

    /// The text of the line returned last.
    fn text(&self) -> &[u8] {
        &self.buf
    }
}

/// Reads everything and keeps the last `max` bytes as text.
async fn read_tail<R: AsyncRead + Unpin>(mut r: R, max: usize) -> String {
    let mut kept: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; 8192];
    loop {
        match r.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                kept.extend_from_slice(&chunk[..n]);
                if kept.len() > max * 2 {
                    kept.drain(..kept.len() - max);
                }
            }
        }
    }
    if kept.len() > max {
        kept.drain(..kept.len() - max);
    }
    String::from_utf8_lossy(&kept).into_owned()
}

/// The process tree of the program (a job object on Windows).
struct Tree {
    #[cfg(windows)]
    job: scry_win::job::ProcessTree,
}

impl Tree {
    /// Puts the suspended program into a new job object, then resumes it.
    fn adopt(child: &tokio::process::Child) -> Result<Self, String> {
        #[cfg(windows)]
        {
            let job = scry_win::job::ProcessTree::new()?;
            let (Some(handle), Some(pid)) = (child.raw_handle(), child.id()) else {
                return Err("the program has already ended".to_owned());
            };
            job.adopt(handle, pid)?;
            Ok(Self { job })
        }
        #[cfg(not(windows))]
        {
            let _ = child;
            Ok(Self {})
        }
    }

    fn kill(&self) {
        #[cfg(windows)]
        self.job.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lines_are_bounded() {
        let data = b"short\nxxxxxxxxxxxxxxxxxxxx\nend".to_vec();
        let mut r = BufReader::with_capacity(4, &data[..]);
        let mut lines = LineReader::default();
        assert!(matches!(
            lines.next(&mut r, 10).await.unwrap(),
            Line::Text(6)
        ));
        assert_eq!(lines.text(), b"short\n");
        assert!(matches!(
            lines.next(&mut r, 10).await.unwrap(),
            Line::TooLong(21)
        ));
        assert!(matches!(
            lines.next(&mut r, 10).await.unwrap(),
            Line::Text(3)
        ));
        assert_eq!(lines.text(), b"end");
        assert!(matches!(lines.next(&mut r, 10).await.unwrap(), Line::Eof));
    }

    #[tokio::test]
    async fn only_the_end_of_stderr_is_kept() {
        let data: Vec<u8> = (0..50_000u32)
            .map(|i| b'a' + u8::try_from(i % 26).unwrap())
            .collect();
        let tail = read_tail(&data[..], 100).await;
        assert_eq!(tail.len(), 100);
        assert_eq!(tail.as_bytes(), &data[data.len() - 100..]);
    }

    #[tokio::test]
    async fn a_line_read_in_part_is_continued_after_a_cancelled_read() {
        let (mut tx, rx) = tokio::io::duplex(64);
        let mut r = BufReader::new(rx);
        let mut lines = LineReader::default();
        tokio::io::AsyncWriteExt::write_all(&mut tx, b"{\"a\":")
            .await
            .unwrap();
        // The read waits for the rest of the line and is given up (as `select!` does).
        let waited =
            tokio::time::timeout(Duration::from_millis(100), lines.next(&mut r, 100)).await;
        assert!(waited.is_err());
        tokio::io::AsyncWriteExt::write_all(&mut tx, b"1}\n")
            .await
            .unwrap();
        assert!(matches!(
            lines.next(&mut r, 100).await.unwrap(),
            Line::Text(8)
        ));
        assert_eq!(lines.text(), b"{\"a\":1}\n");
    }

    #[test]
    fn long_answers_are_cut_once() {
        let mut s = State::default();
        let mut events = Vec::new();
        s.apply(Parsed::Delta("a".repeat(ANSWER_MAX - 1)), &mut |e| {
            events.push(e)
        });
        s.apply(Parsed::Delta("bcd".into()), &mut |e| events.push(e));
        s.apply(Parsed::Delta("efg".into()), &mut |e| events.push(e));
        assert_eq!(s.text.chars().count(), ANSWER_MAX);
        assert!(s.text.ends_with('b'));
        let warnings = events
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    RunEvent::Warning {
                        code: Some("truncated"),
                        ..
                    }
                )
            })
            .count();
        assert_eq!(warnings, 1);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_program_that_cannot_be_put_into_a_job_is_ended_before_it_runs() {
        let system = std::env::var_os("SystemRoot").unwrap();
        let cmd = std::path::Path::new(&system).join(r"System32\cmd.exe");
        let marker = tempfile::tempdir().unwrap();
        let file = marker.path().join("ran.txt");
        let mut child = tokio::process::Command::new(cmd)
            .args(["/d", "/c", "echo ran>"])
            .arg(&file)
            .creation_flags(CREATE_NO_WINDOW | scry_win::job::CREATE_SUSPENDED)
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let err = confine(&mut child, |_| Err("refused for the test".to_owned()))
            .await
            .err()
            .unwrap();
        assert_eq!(err.code, ErrorCode::Spawn);
        assert_eq!(err.detail.as_deref(), Some("refused for the test"));
        // It was ended while still suspended: it never wrote its file.
        let status = tokio::time::timeout(Duration::from_secs(5), child.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(!status.success());
        assert!(!file.exists());
    }

    #[test]
    fn untrusted_session_ids_are_dropped() {
        let mut s = State::default();
        let mut events = Vec::new();
        s.apply(Parsed::Session("--help".into()), &mut |e| events.push(e));
        s.apply(Parsed::Session("x y".into()), &mut |e| events.push(e));
        assert!(s.session.is_none() && events.is_empty());
        s.apply(Parsed::Session("s-1".into()), &mut |e| events.push(e));
        s.apply(Parsed::Session("s-1".into()), &mut |e| events.push(e));
        assert_eq!(events, [RunEvent::Session("s-1".into())]);
    }
}
