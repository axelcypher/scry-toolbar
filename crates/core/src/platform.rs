//! Operating system operations the engine needs to run actions.
//!
//! Implemented by `scry-win` on Windows; tests use [`RecordingPlatform`].

use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use serde::Serialize;

/// What went wrong in the operating system; the user interface words it in its language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlatformErrorKind {
    /// The file, folder or program does not exist.
    NotFound,
    /// Another program holds the clipboard.
    ClipboardBusy,
    /// Windows did not answer in time (a hanging shell extension).
    Timeout,
    /// Scry's connection to the shell is not running.
    Unavailable,
    /// Windows refused; `detail` has its message.
    Failed,
}

/// A failed platform operation. `detail` is Windows' own message, which is already in the
/// language of the system; the rest is a code.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[error("{}", self.describe())]
pub struct PlatformError {
    pub kind: PlatformErrorKind,
    /// What the operation was about (a path or address), if it helps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl PlatformError {
    pub fn new(kind: PlatformErrorKind) -> Self {
        Self {
            kind,
            target: None,
            detail: None,
        }
    }

    /// A refusal with Windows' message.
    pub fn failed(detail: impl Into<String>) -> Self {
        Self::new(PlatformErrorKind::Failed).with_detail(detail)
    }

    pub fn with_target(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        let d = detail.into();
        self.detail = (!d.trim().is_empty()).then_some(d);
        self
    }

    /// English text for logs and the audit log.
    fn describe(&self) -> String {
        let what = match self.kind {
            PlatformErrorKind::NotFound => "not found",
            PlatformErrorKind::ClipboardBusy => "the clipboard is in use by another program",
            PlatformErrorKind::Timeout => "Windows did not respond in time",
            PlatformErrorKind::Unavailable => "the shell integration is not running",
            PlatformErrorKind::Failed => "Windows refused",
        };
        let mut out = what.to_owned();
        if let Some(t) = &self.target {
            out.push_str(&format!(" ({t})"));
        }
        if let Some(d) = &self.detail {
            out.push_str(&format!(": {d}"));
        }
        out
    }
}

/// Runs the built-in action kinds.
pub trait Platform: Send + Sync {
    /// Opens a URL, file or folder with its default program.
    fn open(&self, target: &str) -> Result<(), PlatformError>;
    /// Starts a program, optionally elevated (UAC).
    fn launch(
        &self,
        program: &Path,
        args: &[String],
        cwd: Option<&Path>,
        elevated: bool,
    ) -> Result<(), PlatformError>;
    /// Puts text on the clipboard.
    fn copy(&self, text: &str) -> Result<(), PlatformError>;
    /// Selects a file or folder in Explorer.
    fn reveal(&self, path: &Path) -> Result<(), PlatformError>;
}

/// A platform call recorded by [`RecordingPlatform`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformCall {
    Open(String),
    Launch {
        program: PathBuf,
        args: Vec<String>,
        cwd: Option<PathBuf>,
        elevated: bool,
    },
    Copy(String),
    Reveal(PathBuf),
}

/// Records calls instead of performing them (tests, dry runs).
#[derive(Debug, Default)]
pub struct RecordingPlatform {
    pub calls: Mutex<Vec<PlatformCall>>,
    /// When set, every call fails with this message (as [`PlatformErrorKind::Failed`]).
    pub fail_with: Mutex<Option<String>>,
}

impl RecordingPlatform {
    fn record(&self, call: PlatformCall) -> Result<(), PlatformError> {
        if let Some(msg) = self.fail_with.lock().clone() {
            return Err(PlatformError::failed(msg));
        }
        self.calls.lock().push(call);
        Ok(())
    }
}

impl Platform for RecordingPlatform {
    fn open(&self, target: &str) -> Result<(), PlatformError> {
        self.record(PlatformCall::Open(target.to_owned()))
    }

    fn launch(
        &self,
        program: &Path,
        args: &[String],
        cwd: Option<&Path>,
        elevated: bool,
    ) -> Result<(), PlatformError> {
        self.record(PlatformCall::Launch {
            program: program.to_path_buf(),
            args: args.to_vec(),
            cwd: cwd.map(Path::to_path_buf),
            elevated,
        })
    }

    fn copy(&self, text: &str) -> Result<(), PlatformError> {
        self.record(PlatformCall::Copy(text.to_owned()))
    }

    fn reveal(&self, path: &Path) -> Result<(), PlatformError> {
        self.record(PlatformCall::Reveal(path.to_path_buf()))
    }
}
