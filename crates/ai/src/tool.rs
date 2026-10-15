//! The supported command line programs.

use serde::{Deserialize, Serialize};

/// Claude Code or Codex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tool {
    Claude,
    Codex,
}

impl Tool {
    pub const ALL: [Tool; 2] = [Tool::Claude, Tool::Codex];

    /// Stable id (`claude`, `codex`), as in the configuration.
    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    /// Display name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    /// The program's file name.
    pub fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude.exe",
            Self::Codex => "codex.exe",
        }
    }

    /// The command the user types in a terminal to sign in once.
    pub fn login_hint(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex login",
        }
    }
}

impl From<scry_config::AiToolKind> for Tool {
    fn from(k: scry_config::AiToolKind) -> Self {
        match k {
            scry_config::AiToolKind::Claude => Self::Claude,
            scry_config::AiToolKind::Codex => Self::Codex,
        }
    }
}

impl std::fmt::Display for Tool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}
