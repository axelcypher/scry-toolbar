//! [`scry_core::Platform`] for Windows.

use std::path::Path;

use scry_core::PlatformError;

use crate::clipboard;
use crate::shell::ShellThread;

/// Runs the engine's built-in actions with the Windows shell and clipboard.
#[derive(Debug)]
pub struct WinPlatform {
    shell: ShellThread,
}

impl WinPlatform {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            shell: ShellThread::start()?,
        })
    }
}

impl scry_core::Platform for WinPlatform {
    fn open(&self, target: &str) -> Result<(), PlatformError> {
        self.shell.open(target)
    }

    fn launch(
        &self,
        program: &Path,
        args: &[String],
        cwd: Option<&Path>,
        elevated: bool,
    ) -> Result<(), PlatformError> {
        self.shell.launch(program, args, cwd, elevated)
    }

    fn copy(&self, text: &str) -> Result<(), PlatformError> {
        clipboard::set_text(text, false)
    }

    fn reveal(&self, path: &Path) -> Result<(), PlatformError> {
        self.shell.reveal(path)
    }
}
