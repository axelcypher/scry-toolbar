//! AI tools of Scry: questions to Claude Code and Codex through their official command line
//! programs, with the user's own login.
//!
//! * [`locate`] finds the programs (configured path, `PATH`, the native `codex.exe` behind an
//!   npm shim) and refuses scripts, which would run through `cmd.exe`.
//! * [`args`] builds the argument vectors: a read-only tool policy, sessions, follow-ups and the
//!   command line that resumes a conversation in a terminal.
//! * [`parse`] reads the JSON lines the programs print, defensively.
//! * [`run`] starts a program directly (no shell), with stdin closed, a time limit, bounded
//!   output and the whole process tree ended on cancellation.
//! * [`AiHub`] keeps the conversations (in memory only), allows one running question per tool
//!   and reports every step as an [`AiEvent`].
//! * [`AiProvider`] offers "ask …" results in the launcher; typing never sends anything.
//!
//! Scry never reads, copies or stores the credentials of these programs; logs record lengths,
//! durations and exit codes, never questions or answers.

pub mod args;
pub mod error;
pub mod hub;
pub mod locate;
pub mod parse;
pub mod provider;
pub mod run;
pub mod tool;

pub use error::{AiError, ErrorCode};
pub use hub::{
    AiEvent, AiHub, ConversationView, CopyWhat, ExchangeState, ExchangeView, Settings,
    TerminalLaunch, ToolSettings, ToolStatus,
};
pub use locate::{Located, Source, locate};
pub use provider::{AiProvider, ai_providers};
pub use tool::Tool;
