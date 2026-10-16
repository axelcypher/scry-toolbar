//! The command lines of the programs.
//!
//! ## Claude Code
//!
//! `claude -p --output-format stream-json --verbose --include-partial-messages`
//! streams the answer as JSON lines (`--verbose` is required for `stream-json` in print mode;
//! `--include-partial-messages` adds the text as it is written). The tool policy cannot change
//! anything on the computer and reads no files:
//!
//! * `--tools WebSearch` makes web search the only built-in tool (no shell, no file access);
//! * `--allowedTools WebSearch` lets it run without a permission prompt, which print mode cannot
//!   show;
//! * `--disallowedTools` ([`CLAUDE_DENIED`]) denies the tools that run commands, read or change
//!   files, fetch pages or start agents, should `--tools` ever be ignored;
//! * `--strict-mcp-config` (without `--mcp-config`) loads no MCP servers, so tools of the user's
//!   own servers (which may control systems) are not available;
//! * `--no-chrome` keeps the browser integration off, whatever the user's settings say;
//! * `--safe-mode` starts without the user's customisations (hooks, plugins, skills,
//!   `CLAUDE.md`, custom agents and commands); by its help, sign-in, model selection, built-in
//!   tools and permissions work normally, so the user's login is used as it is.
//!
//! A follow-up adds `--resume <session id>`. With `keep_sessions = false`,
//! `--no-session-persistence` keeps the session from being written; follow-ups then send the
//! earlier exchange as part of the question.
//!
//! ## Codex
//!
//! `codex exec --json --skip-git-repo-check --ignore-user-config --ignore-rules --sandbox
//! read-only -C <dir>` prints JSON lines. `--ignore-user-config` leaves out
//! `~/.codex/config.toml` (MCP servers, profiles; the login is still used), `--ignore-rules`
//! the user's and projects' execution policy rules (which could allow commands without asking),
//! and `-c approval_policy="never"` makes anything that would need an approval fail instead of
//! waiting. `-c features.<name>=false` switches off the built-in features that act outside the
//! sandbox or keep data ([`CODEX_DISABLED_FEATURES`]: apps, browser and computer use, local
//! automation, hooks, memories, shell snapshots) and, unless the user allowed Codex to read
//! files (`ai.codex_read_files`), the tools that run commands or read local files
//! ([`CODEX_FILE_FEATURES`]): Codex then answers like Claude Code, without access to the
//! computer. A feature name a version does not know is ignored by Codex (it may say so as a
//! warning). With the file tools allowed, the commands run in the read-only sandbox: they can
//! read what the user can read, but not change files or reach the network.
//!
//! A follow-up is `codex exec resume <thread id>`, which has no `--sandbox` or `-C` option: the
//! sandbox is set with `-c sandbox_mode="read-only"` and the folder is the process's working
//! folder. With `keep_sessions = false`, `--ephemeral` keeps the session from being written.
//!
//! Every command line ends with `--` and the question, so a question that starts with `-` is
//! never read as an option.

use std::path::{Path, PathBuf};

use crate::error::shorten;
use crate::tool::Tool;

/// The only built-in tool of Claude Code in Scry's questions.
pub const CLAUDE_TOOLS: &str = "WebSearch";
/// Tools denied explicitly: they run commands or code, read or change files, fetch pages or
/// start agents.
pub const CLAUDE_DENIED: &str =
    "Bash,PowerShell,REPL,Edit,Write,MultiEdit,NotebookEdit,Read,Glob,Grep,WebFetch,Task,Agent";
/// Codex features that are always off: they act outside the read-only sandbox (apps, browser and
/// computer use, local automation, the user's hooks, plugins and skills that install MCP servers,
/// the code mode host), start sub-agents (`multi_agent`), run the turn in a background app
/// server outside Scry's job object (`daemon_auto_start`), or keep data across sessions
/// (memories, shell snapshots).
pub const CODEX_DISABLED_FEATURES: &[&str] = &[
    "apps",
    "browser_use",
    "browser_use_external",
    "computer_use",
    "in_app_browser",
    "in_app_local_automation",
    "hooks",
    "memories",
    "shell_snapshot",
    "multi_agent",
    "daemon_auto_start",
    "plugins",
    "remote_plugin",
    "plugin_sharing",
    "code_mode_host",
    "skill_mcp_dependency_install",
];
/// Codex features that run commands or read local files; off unless `ai.codex_read_files`
/// allows them. `shell_tool` is the shell itself, `unified_exec` its newer form (Codex 0.160.1
/// keeps it on whatever the setting says), `view_image` reads image files from disk. Because the
/// switches are not a guarantee, the parser also ends a run that starts a command
/// ([`crate::parse::CodexParser`]).
pub const CODEX_FILE_FEATURES: &[&str] = &["shell_tool", "unified_exec", "view_image"];

/// Longest question (with the earlier exchange, if it is sent along) passed to a program.
/// Windows limits a command line to 32 767 characters.
pub const PROMPT_MAX: usize = 24_000;

/// How a question is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskOptions<'a> {
    pub model: Option<&'a str>,
    /// The program keeps its session (for follow-ups and the terminal).
    pub keep_sessions: bool,
    /// Continue this session (a follow-up).
    pub resume: Option<&'a str>,
    /// The working folder (Codex gets it as `-C` as well).
    pub working_dir: &'a Path,
    /// Codex may run commands in its read-only sandbox, and so read files
    /// (`ai.codex_read_files`).
    pub read_files: bool,
}

/// The arguments for one question.
pub fn ask(tool: Tool, prompt: &str, opts: &AskOptions<'_>) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    match tool {
        Tool::Claude => {
            add(
                &mut a,
                &[
                    "-p",
                    "--output-format",
                    "stream-json",
                    "--verbose",
                    "--include-partial-messages",
                    "--tools",
                    CLAUDE_TOOLS,
                    "--allowedTools",
                    CLAUDE_TOOLS,
                    "--disallowedTools",
                    CLAUDE_DENIED,
                    "--strict-mcp-config",
                    "--no-chrome",
                    "--safe-mode",
                ],
            );
            if !opts.keep_sessions {
                add(&mut a, &["--no-session-persistence"]);
            }
            if let Some(model) = opts.model {
                add(&mut a, &["--model", model]);
            }
            if let Some(session) = opts.resume {
                add(&mut a, &["--resume", session]);
            }
        }
        Tool::Codex => {
            add(&mut a, &["exec"]);
            if opts.resume.is_some() {
                add(&mut a, &["resume"]);
            }
            add(
                &mut a,
                &[
                    "--json",
                    "--skip-git-repo-check",
                    "--ignore-user-config",
                    "--ignore-rules",
                ],
            );
            if opts.resume.is_some() {
                add(&mut a, &["-c", "sandbox_mode=\"read-only\""]);
            } else {
                let dir = opts.working_dir.display().to_string();
                add(&mut a, &["--sandbox", "read-only", "-C", &dir]);
            }
            add(&mut a, &["-c", "approval_policy=\"never\""]);
            let file_features = if opts.read_files {
                &[][..]
            } else {
                CODEX_FILE_FEATURES
            };
            for feature in CODEX_DISABLED_FEATURES.iter().chain(file_features) {
                add(&mut a, &["-c", &format!("features.{feature}=false")]);
            }
            if !opts.keep_sessions {
                add(&mut a, &["--ephemeral"]);
            }
            if let Some(model) = opts.model {
                add(&mut a, &["-m", model]);
            }
            if let Some(session) = opts.resume {
                add(&mut a, &[session]);
            }
        }
    }
    add(&mut a, &["--", prompt]);
    a
}

fn add(args: &mut Vec<String>, items: &[&str]) {
    args.extend(items.iter().map(|s| (*s).to_owned()));
}

/// A session or thread id from a program's output, as far as Scry passes it on (`--resume`,
/// `resume`): 1–128 letters, digits, `-` and `_`, starting with a letter or digit (so it is
/// never read as an option). Anything else is not used.
pub fn is_session_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// A question with the earlier exchanges, for follow-ups without a kept session. The newest
/// exchanges are kept; long answers are shortened, so the whole stays below [`PROMPT_MAX`].
pub fn with_history(history: &[(String, String)], question: &str) -> String {
    const ANSWER_MAX: usize = 6_000;
    const KEEP: usize = 4;
    let mut parts: Vec<String> = history
        .iter()
        .rev()
        .take(KEEP)
        .rev()
        .map(|(q, a)| {
            format!(
                "Question:\n{}\n\nAnswer:\n{}",
                shorten(q, ANSWER_MAX),
                shorten(a, ANSWER_MAX)
            )
        })
        .collect();
    let tail = format!("Follow-up question:\n{question}");
    let frame = "This continues an earlier conversation:\n\n";
    loop {
        let body = parts.join("\n\n---\n\n");
        let all = format!("{frame}{body}\n\n---\n\n{tail}");
        if parts.is_empty() {
            return question.to_owned();
        }
        if all.chars().count() <= PROMPT_MAX {
            return all;
        }
        parts.remove(0);
    }
}

/// A program to start in a new console window: the conversation, resumed interactively.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Terminal {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
}

/// The command that resumes `session` in a terminal: in Windows Terminal (`wt`) when it is
/// installed, otherwise the program itself in a new console window. Windows Terminal reads `;`
/// as the start of another command, so with a `;` anywhere the program is started directly.
pub fn terminal(
    tool: Tool,
    program: &Path,
    session: &str,
    model: Option<&str>,
    cwd: &Path,
    wt: Option<&Path>,
) -> Terminal {
    let mut cli: Vec<String> = match tool {
        Tool::Claude => vec!["--resume".to_owned(), session.to_owned()],
        Tool::Codex => vec!["resume".to_owned(), session.to_owned()],
    };
    if let Some(m) = model {
        let flag = match tool {
            Tool::Claude => "--model",
            Tool::Codex => "-m",
        };
        // Options of the interactive program come before its subcommand (`codex -m x resume`).
        cli.splice(0..0, [flag.to_owned(), m.to_owned()]);
    }
    let program_text = program.display().to_string();
    let cwd_text = cwd.display().to_string();
    let semicolon =
        cli.iter().any(|a| a.contains(';')) || program_text.contains(';') || cwd_text.contains(';');
    match wt {
        Some(wt) if !semicolon => {
            let mut args = vec!["-d".to_owned(), cwd_text, program_text];
            args.extend(cli);
            Terminal {
                program: wt.to_path_buf(),
                args,
                cwd: cwd.to_path_buf(),
            }
        }
        _ => Terminal {
            program: program.to_path_buf(),
            args: cli,
            cwd: cwd.to_path_buf(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(resume: Option<&'static str>) -> AskOptions<'static> {
        AskOptions {
            model: None,
            keep_sessions: true,
            resume,
            working_dir: Path::new(r"C:\Users\me\AppData\Local\Scry\data\ai"),
            read_files: false,
        }
    }

    #[test]
    fn claude_runs_in_print_mode_with_web_search_only() {
        let a = ask(Tool::Claude, "-h what is 2+2?", &opts(None));
        assert_eq!(
            a,
            [
                "-p",
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
                "--tools",
                "WebSearch",
                "--allowedTools",
                "WebSearch",
                "--disallowedTools",
                "Bash,PowerShell,REPL,Edit,Write,MultiEdit,NotebookEdit,Read,Glob,Grep,WebFetch,Task,Agent",
                "--strict-mcp-config",
                "--no-chrome",
                "--safe-mode",
                "--",
                "-h what is 2+2?"
            ]
        );
        let a = ask(
            Tool::Claude,
            "and then?",
            &AskOptions {
                model: Some("model-x"),
                keep_sessions: false,
                ..opts(Some("s-1"))
            },
        );
        let tail: Vec<&str> = a.iter().skip(14).map(String::as_str).collect();
        assert_eq!(
            tail,
            [
                "--no-session-persistence",
                "--model",
                "model-x",
                "--resume",
                "s-1",
                "--",
                "and then?"
            ]
        );
    }

    #[test]
    fn codex_runs_read_only_and_resumes_with_config_overrides() {
        let a = ask(Tool::Codex, "why?", &opts(None));
        assert_eq!(
            a,
            [
                "exec",
                "--json",
                "--skip-git-repo-check",
                "--ignore-user-config",
                "--ignore-rules",
                "--sandbox",
                "read-only",
                "-C",
                r"C:\Users\me\AppData\Local\Scry\data\ai",
                "-c",
                "approval_policy=\"never\"",
                "-c",
                "features.apps=false",
                "-c",
                "features.browser_use=false",
                "-c",
                "features.browser_use_external=false",
                "-c",
                "features.computer_use=false",
                "-c",
                "features.in_app_browser=false",
                "-c",
                "features.in_app_local_automation=false",
                "-c",
                "features.hooks=false",
                "-c",
                "features.memories=false",
                "-c",
                "features.shell_snapshot=false",
                "-c",
                "features.multi_agent=false",
                "-c",
                "features.daemon_auto_start=false",
                "-c",
                "features.plugins=false",
                "-c",
                "features.remote_plugin=false",
                "-c",
                "features.plugin_sharing=false",
                "-c",
                "features.code_mode_host=false",
                "-c",
                "features.skill_mcp_dependency_install=false",
                "-c",
                "features.shell_tool=false",
                "-c",
                "features.unified_exec=false",
                "-c",
                "features.view_image=false",
                "--",
                "why?"
            ]
        );
        let a = ask(
            Tool::Codex,
            "more",
            &AskOptions {
                model: Some("model-x"),
                keep_sessions: false,
                ..opts(Some("t-1"))
            },
        );
        assert_eq!(
            &a[..7],
            [
                "exec",
                "resume",
                "--json",
                "--skip-git-repo-check",
                "--ignore-user-config",
                "--ignore-rules",
                "-c"
            ]
        );
        assert_eq!(a[7], "sandbox_mode=\"read-only\"");
        assert!(!a.contains(&"-C".to_owned()) && !a.contains(&"--sandbox".to_owned()));
        let tail: Vec<&str> = a.iter().rev().take(6).rev().map(String::as_str).collect();
        assert_eq!(tail, ["--ephemeral", "-m", "model-x", "t-1", "--", "more"]);
    }

    #[test]
    fn codex_reads_files_only_when_allowed() {
        let off = ask(Tool::Codex, "q", &opts(None));
        let on = ask(
            Tool::Codex,
            "q",
            &AskOptions {
                read_files: true,
                ..opts(Some("t-1"))
            },
        );
        for feature in CODEX_FILE_FEATURES {
            let flag = format!("features.{feature}=false");
            assert!(off.contains(&flag), "{off:?}");
            assert!(!on.contains(&flag), "{on:?}");
        }
        // Either way: read-only, no hooks, no memories, no rules of the user.
        for a in [&off, &on] {
            for always in [
                "features.hooks=false",
                "features.memories=false",
                "--ignore-rules",
            ] {
                assert!(a.contains(&always.to_owned()), "{a:?}");
            }
            assert!(
                a.windows(2).any(|w| w == ["--sandbox", "read-only"])
                    || a.contains(&"sandbox_mode=\"read-only\"".to_owned())
            );
        }
    }

    #[test]
    fn session_ids_are_checked() {
        assert!(is_session_id("05eb5825-d938-4fc5-8d64-3c8865856ccb"));
        assert!(is_session_id("thread_1"));
        for bad in [
            "",
            "a b",
            "--help",
            "-x",
            "x;y",
            "a\"b",
            "ä",
            &"a".repeat(129),
        ] {
            assert!(!is_session_id(bad), "{bad}");
        }
    }

    #[test]
    fn follow_ups_without_a_session_carry_the_history() {
        assert_eq!(with_history(&[], "q"), "q");
        let h = vec![
            ("first?".to_owned(), "one".to_owned()),
            ("second?".to_owned(), "two".to_owned()),
        ];
        let p = with_history(&h, "third?");
        assert!(p.starts_with("This continues an earlier conversation:"));
        assert!(p.find("first?").unwrap() < p.find("second?").unwrap());
        assert!(p.ends_with("Follow-up question:\nthird?"));
        // Long histories lose their oldest exchanges first.
        let long: Vec<(String, String)> = (0..4)
            .map(|i| (format!("q{i}"), "x".repeat(7000)))
            .collect();
        let p = with_history(&long, "new");
        assert!(p.chars().count() <= PROMPT_MAX);
        assert!(!p.contains("q0") && p.contains("q3"));
    }

    #[test]
    fn the_terminal_resumes_the_session() {
        let program = Path::new(r"C:\Tools\claude.exe");
        let cwd = Path::new(r"C:\Users\me\AppData\Local\Scry\data\ai");
        let wt = Path::new(r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\wt.exe");
        let t = terminal(Tool::Claude, program, "s-1", None, cwd, Some(wt));
        assert_eq!(t.program, wt);
        assert_eq!(
            t.args,
            [
                "-d",
                cwd.to_str().unwrap(),
                r"C:\Tools\claude.exe",
                "--resume",
                "s-1"
            ]
        );
        assert_eq!(t.cwd, cwd);
        let t = terminal(
            Tool::Codex,
            Path::new(r"C:\x\codex.exe"),
            "t-1",
            Some("model-x"),
            cwd,
            None,
        );
        assert_eq!(t.program, Path::new(r"C:\x\codex.exe"));
        assert_eq!(t.args, ["-m", "model-x", "resume", "t-1"]);
        // A semicolon would split the command in Windows Terminal: started directly.
        let t = terminal(
            Tool::Claude,
            program,
            "s-1",
            None,
            Path::new(r"C:\a;b"),
            Some(wt),
        );
        assert_eq!(t.program, program);
    }
}
