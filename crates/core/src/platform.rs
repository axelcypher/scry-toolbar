//! Operating system operations the engine needs to run actions.
//!
//! Implemented by `scry-win` on Windows; tests use [`RecordingPlatform`].

use std::path::{Path, PathBuf};

use parking_lot::Mutex;

/// Runs the built-in action kinds.
pub trait Platform: Send + Sync {
    /// Opens a URL, file or folder with its default program.
    fn open(&self, target: &str) -> Result<(), String>;
    /// Starts a program, optionally elevated (UAC).
    fn launch(
        &self,
        program: &Path,
        args: &[String],
        cwd: Option<&Path>,
        elevated: bool,
    ) -> Result<(), String>;
    /// Puts text on the clipboard.
    fn copy(&self, text: &str) -> Result<(), String>;
    /// Selects a file or folder in Explorer.
    fn reveal(&self, path: &Path) -> Result<(), String>;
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
    /// When set, every call fails with this message.
    pub fail_with: Mutex<Option<String>>,
}

impl RecordingPlatform {
    fn record(&self, call: PlatformCall) -> Result<(), String> {
        if let Some(msg) = self.fail_with.lock().clone() {
            return Err(msg);
        }
        self.calls.lock().push(call);
        Ok(())
    }
}

impl Platform for RecordingPlatform {
    fn open(&self, target: &str) -> Result<(), String> {
        self.record(PlatformCall::Open(target.to_owned()))
    }

    fn launch(
        &self,
        program: &Path,
        args: &[String],
        cwd: Option<&Path>,
        elevated: bool,
    ) -> Result<(), String> {
        self.record(PlatformCall::Launch {
            program: program.to_path_buf(),
            args: args.to_vec(),
            cwd: cwd.map(Path::to_path_buf),
            elevated,
        })
    }

    fn copy(&self, text: &str) -> Result<(), String> {
        self.record(PlatformCall::Copy(text.to_owned()))
    }

    fn reveal(&self, path: &Path) -> Result<(), String> {
        self.record(PlatformCall::Reveal(path.to_path_buf()))
    }
}
