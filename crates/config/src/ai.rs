//! Settings of the AI tools: Claude Code and Codex through their official command line programs.

use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::duration::Dur;

/// One of the supported command line programs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AiToolKind {
    /// Claude Code (`claude`).
    #[default]
    Claude,
    /// Codex CLI (`codex`).
    Codex,
}

/// Settings of one AI command line program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct AiTool {
    /// Offer this program in the launcher.
    pub enabled: bool,
    /// Path of the program (`claude.exe`, `codex.exe`); found on PATH when unset. Scripts
    /// (`.cmd`, `.bat`, `.ps1`) are never started.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-path" = "program"))]
    pub path: Option<PathBuf>,
    /// Model passed to the program (`--model`/`-m`); unset uses the program's own choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

impl Default for AiTool {
    fn default() -> Self {
        Self {
            enabled: true,
            path: None,
            model: None,
        }
    }
}

/// Questions to Claude Code and Codex from the launcher (keywords `ai`, `cc`, `cx`). Scry starts
/// the official programs with the user's own login and never reads their credentials.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Ai {
    /// Offer the AI tools in the launcher.
    pub enabled: bool,
    /// The program the keyword `ai` asks.
    pub default_tool: AiToolKind,
    /// Time an answer may take before it is cancelled (10s–60m).
    #[schemars(extend("x-range" = ["10s", "60m"]))]
    pub timeout: Dur,
    /// Folder the programs run in; unset: an empty folder in Scry's data folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-path" = "folder"))]
    pub working_dir: Option<PathBuf>,
    /// Let the programs keep their sessions, so follow-up questions continue them and "open in
    /// terminal" can resume them. Off, follow-ups send the earlier exchange again.
    pub keep_sessions: bool,
    /// Let Codex read files: its shell runs in the read-only sandbox and can read any file your
    /// account can read, including keys and other programs' credential files, and Codex sends
    /// what it reads to the provider. Off (the default), Scry switches Codex's command and file
    /// tools off and ends a run at once if Codex still starts a command or a file change.
    pub codex_read_files: bool,
    /// Claude Code.
    pub claude: AiTool,
    /// Codex.
    pub codex: AiTool,
}

impl Default for Ai {
    fn default() -> Self {
        Self {
            enabled: true,
            default_tool: AiToolKind::Claude,
            timeout: Dur::secs(300),
            working_dir: None,
            keep_sessions: true,
            codex_read_files: false,
            claude: AiTool::default(),
            codex: AiTool::default(),
        }
    }
}

impl Ai {
    /// Settings of one program.
    pub fn tool(&self, kind: AiToolKind) -> &AiTool {
        match kind {
            AiToolKind::Claude => &self.claude,
            AiToolKind::Codex => &self.codex,
        }
    }

    /// The program the keyword `ai` asks: the default one, or the other if it is switched off.
    pub fn effective_default(&self) -> Option<AiToolKind> {
        let other = match self.default_tool {
            AiToolKind::Claude => AiToolKind::Codex,
            AiToolKind::Codex => AiToolKind::Claude,
        };
        [self.default_tool, other]
            .into_iter()
            .find(|k| self.enabled && self.tool(*k).enabled)
    }
}

/// Checks a model name: a short word without spaces, quotes or a leading dash (it becomes one
/// argument of the program and must not look like an option).
pub fn check_model(model: &str) -> Result<(), String> {
    if model.is_empty() {
        return Err("the model name is empty".to_owned());
    }
    if model.chars().count() > 100 {
        return Err("the model name is longer than 100 characters".to_owned());
    }
    if model.starts_with('-') {
        return Err("the model name must not start with '-'".to_owned());
    }
    if !model
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '/' | '[' | ']'))
    {
        return Err(format!(
            "the model name {model:?} may only contain letters, digits and - _ . : / [ ]"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_tool_falls_back_to_the_other_one() {
        let mut ai = Ai::default();
        assert_eq!(ai.effective_default(), Some(AiToolKind::Claude));
        ai.claude.enabled = false;
        assert_eq!(ai.effective_default(), Some(AiToolKind::Codex));
        ai.codex.enabled = false;
        assert_eq!(ai.effective_default(), None);
        ai.claude.enabled = true;
        ai.enabled = false;
        assert_eq!(ai.effective_default(), None);
    }

    #[test]
    fn model_names() {
        for good in ["model-x", "provider/model-x:latest", "m[1m]", "a.b_c"] {
            assert!(check_model(good).is_ok(), "{good}");
        }
        for bad in ["", "-h", "two words", "a\"b", "a;b", &"x".repeat(101)] {
            assert!(check_model(bad).is_err(), "{bad}");
        }
    }
}
