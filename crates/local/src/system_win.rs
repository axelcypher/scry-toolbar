//! [`SystemControl`] on Windows.

use scry_win::power;

use crate::system::{Completion, SystemCommand, SystemControl};

/// Runs the system commands through Windows.
#[derive(Debug, Default, Clone, Copy)]
pub struct WinSystem;

impl SystemControl for WinSystem {
    fn run(&self, command: SystemCommand) -> Result<Completion, String> {
        match command {
            SystemCommand::Lock => power::lock(),
            SystemCommand::Sleep => power::suspend(false),
            SystemCommand::Hibernate => power::suspend(true),
            SystemCommand::SignOut => power::sign_out(),
            SystemCommand::Restart => power::shut_down(true),
            SystemCommand::ShutDown => power::shut_down(false),
            SystemCommand::EmptyRecycleBin => return empty_recycle_bin(),
        }
        .map(|()| Completion::Done)
    }

    fn hibernate_available(&self) -> bool {
        power::hibernate_available()
    }
}

/// Windows reports an error for an empty recycle bin, so its content is checked first.
fn empty_recycle_bin() -> Result<Completion, String> {
    if power::recycle_bin_items() == Some(0) {
        return Ok(Completion::NothingToDo);
    }
    match power::empty_recycle_bin() {
        Ok(()) => Ok(Completion::Done),
        // Emptied in the meantime (by another program, or the error came after the last file).
        Err(_) if power::recycle_bin_items() == Some(0) => Ok(Completion::Done),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_without_side_effects() {
        // Only harmless queries: nothing here may lock, suspend, sign out, shut down or delete.
        let _ = WinSystem.hibernate_available();
        let _ = power::recycle_bin_items();
    }
}
