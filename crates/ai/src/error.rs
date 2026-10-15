//! Why a question did not get an answer.

use serde::Serialize;

/// Stable code of an [`AiError`]; the user interface words it in its language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    /// The AI tools or this program are switched off.
    Disabled,
    /// The program was not found (configured path or `PATH`).
    NotFound,
    /// Only a script (an npm shim such as `claude.cmd`) was found; Scry never starts scripts.
    ScriptOnly,
    /// The program could not be started.
    Spawn,
    /// The working folder does not exist and cannot be created.
    WorkingDir,
    /// The program says the user is not signed in.
    NotLoggedIn,
    /// The program reports a usage or rate limit.
    RateLimited,
    /// Codex started a command or a file change without file access; it was ended at once.
    ToolUsed,
    /// No answer within the time limit; the program was ended.
    Timeout,
    /// The user cancelled (Esc, a new question).
    Cancelled,
    /// The program ended with an error code and no recognised message.
    ExitCode,
    /// The program reported an error of its own (see the detail).
    Failed,
    /// The output was not what the program normally prints (or far too much of it).
    BadOutput,
    /// The question is empty.
    EmptyQuestion,
    /// The question (with the earlier exchange) is too long for a command line.
    TooLong,
    /// The conversation is no longer kept.
    UnknownConversation,
    /// The conversation has no session the program can resume.
    NoSession,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::NotFound => "not-found",
            Self::ScriptOnly => "script-only",
            Self::Spawn => "spawn",
            Self::WorkingDir => "working-dir",
            Self::NotLoggedIn => "not-logged-in",
            Self::RateLimited => "rate-limited",
            Self::ToolUsed => "tool-used",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::ExitCode => "exit-code",
            Self::Failed => "failed",
            Self::BadOutput => "bad-output",
            Self::EmptyQuestion => "empty-question",
            Self::TooLong => "too-long",
            Self::UnknownConversation => "unknown-conversation",
            Self::NoSession => "no-session",
        }
    }
}

/// A failed question: a code, an English message and, where it helps, the program's own words
/// (shortened). Never contains the question or the answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct AiError {
    pub code: ErrorCode,
    pub message: String,
    /// What the program itself said (its error text or the end of its error output).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Exit code of the program, for `exit-code`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
}

/// Longest detail kept from a program's own error text.
pub const DETAIL_MAX: usize = 600;

impl AiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: None,
            exit_code: None,
        }
    }

    /// Adds the program's own words, trimmed and shortened to [`DETAIL_MAX`] characters.
    pub fn with_detail(mut self, detail: impl AsRef<str>) -> Self {
        let d = detail.as_ref().trim();
        self.detail = (!d.is_empty()).then(|| shorten(d, DETAIL_MAX));
        self
    }

    pub fn with_exit_code(mut self, code: Option<i32>) -> Self {
        self.exit_code = code;
        self
    }
}

/// The first `max` characters of `text`, with "…" when something was cut.
pub fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialises_as_code_and_texts() {
        let e = AiError::new(ErrorCode::NotLoggedIn, "not signed in")
            .with_detail("  Please run /login  ");
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["code"], "not-logged-in");
        assert_eq!(v["detail"], "Please run /login");
        assert!(v.get("exit_code").is_none());
        assert_eq!(
            serde_json::to_value(ErrorCode::UnknownConversation).unwrap(),
            ErrorCode::UnknownConversation.as_str()
        );
        let long = AiError::new(ErrorCode::Failed, "x").with_detail("a".repeat(5000));
        assert_eq!(long.detail.unwrap().chars().count(), DETAIL_MAX);
        assert!(
            AiError::new(ErrorCode::Failed, "x")
                .with_detail(" ")
                .detail
                .is_none()
        );
    }
}
