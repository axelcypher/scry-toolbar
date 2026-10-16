//! PowerShell and cmd commands from the launcher, run in a new tab of Warp.
//!
//! `ps <command>` (PowerShell) and `cmd <command>` (Command Prompt) offer one result: the
//! command. Enter hands it to Warp. Scry writes a tab config, a TOML file in Warp's
//! `tab_configs` folder whose only pane runs the command, and opens `warp://tab_config/<name>`;
//! Warp opens it as a new tab of its active window and runs the command there, so the output
//! stays and the tab can be used on.
//!
//! PowerShell commands run in Warp's shell as they are (PowerShell is Warp's shell on Windows).
//! cmd commands run as `cmd.exe /d /s /c '<command>'`: in a single-quoted string PowerShell
//! changes nothing (no `$`, `|`, `&` or `--%` of its own), and cmd gets the line as typed, as
//! measured for quotes, `^|`, `|`, `&`, `%VAR%` and quoted programs (see [`Shell::pane_command`]).
//!
//! Every command has a result of its own: its id is made from the command ([`item_id`]), and the
//! action runs only the command of that id, so a later search can never put another command
//! under the result that was shown (or confirmed).
//!
//! The tab configs are Scry's own (`scry-run-*.toml`): each is removed half a minute after it
//! was opened (and by the next run, if Scry ended before), since Warp lists every tab config in
//! its "+" menu. Other tab configs are never touched. The command is what the user typed, not
//! data of another system; as it can change anything, the action is hidden in read-only mode
//! and recorded in the audit log (with the command), and using it is not remembered as a recent
//! result.

use std::fmt::Write as _;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use scry_core::{
    Action, ActionOutcome, Icon, Item, Platform, Provider, ProviderError, ProviderInfo, Query,
    Risk, async_trait,
};
use serde_json::{Value, json};

/// Longest command handed to Warp.
pub const MAX_COMMAND_CHARS: usize = 4000;
/// How long a tab config is kept after Warp was asked to open it (Warp reads it at once; a
/// Warp that has to start first takes a few seconds).
const REMOVE_AFTER: Duration = Duration::from_secs(30);
/// File names of Scry's tab configs: `scry-run-<time>-<n>.toml`.
const PREFIX: &str = "scry-run-";

/// The shell a command is meant for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    PowerShell,
    Cmd,
}

impl Shell {
    /// The provider id (`[providers.<id>]`).
    pub fn id(self) -> &'static str {
        match self {
            Self::PowerShell => "powershell",
            Self::Cmd => "cmd",
        }
    }

    /// The default keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            Self::PowerShell => "ps",
            Self::Cmd => "cmd",
        }
    }

    fn name(self, german: bool) -> &'static str {
        match (self, german) {
            (Self::PowerShell, _) => "PowerShell",
            (Self::Cmd, true) => "Eingabeaufforderung",
            (Self::Cmd, false) => "Command Prompt",
        }
    }

    /// What the pane runs in Warp's shell (PowerShell).
    ///
    /// cmd: the command goes to `cmd.exe /d /s /c` as one single-quoted PowerShell string, in
    /// which only a quote is special: `'` and its typographic forms (`‘ ’ ‚ ‛`, which PowerShell
    /// also takes for one) are doubled. PowerShell hands a string with blanks to cmd in quotes,
    /// and `/s` takes exactly those off again. A command that is quoted as a whole (`"C:\x y\a.exe"`)
    /// gets a trailing blank: PowerShell does not add quotes to a string that starts and ends with
    /// one, and `/s` would take the command's own. `/d`: no AutoRun commands of the registry.
    pub fn pane_command(self, command: &str) -> String {
        match self {
            Self::PowerShell => command.to_owned(),
            Self::Cmd => {
                let mut quoted = String::with_capacity(command.len() + 8);
                for c in command.chars() {
                    quoted.push(c);
                    if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
                        quoted.push(c);
                    }
                }
                if command.len() > 1 && command.starts_with('"') && command.ends_with('"') {
                    quoted.push(' ');
                }
                format!("cmd.exe /d /s /c '{quoted}'")
            }
        }
    }
}

/// Why a command is not handed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Empty,
    /// A line break: a tab config runs each command to its end, and a second line would be a
    /// second command.
    Lines,
    /// `{{…}}` would be taken by Warp as a parameter of the tab config and asked for.
    Braces,
    TooLong,
    /// A control character (other than a tab) would reach the terminal as a key.
    Control,
}

impl Refusal {
    fn text(self, german: bool) -> &'static str {
        match (self, german) {
            (Self::Empty, true) => "Kein Befehl",
            (Self::Empty, false) => "No command",
            (Self::Lines, true) => "Nur einzeilige Befehle",
            (Self::Lines, false) => "Single-line commands only",
            (Self::Braces, true) => "„{{“ ist nicht möglich (Warp hielte es für einen Parameter)",
            (Self::Braces, false) => "\"{{\" is not possible (Warp would take it for a parameter)",
            (Self::TooLong, true) => "Der Befehl ist zu lang (höchstens 4000 Zeichen)",
            (Self::TooLong, false) => "The command is too long (4000 characters at most)",
            (Self::Control, true) => "Der Befehl enthält Steuerzeichen",
            (Self::Control, false) => "The command contains control characters",
        }
    }
}

/// The command as it is handed on, or why not.
pub fn check_command(command: &str) -> Result<&str, Refusal> {
    let c = command.trim();
    if c.is_empty() {
        Err(Refusal::Empty)
    } else if c.contains(['\r', '\n']) {
        Err(Refusal::Lines)
    } else if c.contains("{{") {
        Err(Refusal::Braces)
    } else if c.chars().count() > MAX_COMMAND_CHARS {
        Err(Refusal::TooLong)
    } else if c.chars().any(|ch| ch.is_control() && ch != '\t') {
        Err(Refusal::Control)
    } else {
        Ok(c)
    }
}

/// A TOML basic string.
fn toml_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The id of the result for `command` of `shell`: the command itself decides it (see the module
/// documentation).
pub fn item_id(shell: Shell, command: &str) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    shell.id().hash(&mut h);
    command.hash(&mut h);
    format!("run/{:016x}", h.finish())
}

/// At most `max` characters of `s`, with "…" when cut.
fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// The tab config that runs `command` (checked) in one pane.
pub fn tab_config(shell: Shell, command: &str) -> String {
    let title = shorten(command, 40);
    format!(
        "# Written by Scry to run one command in a new tab; removed after use.\n\
         name = {}\n\
         title = {}\n\
         \n\
         [[panes]]\n\
         id = \"main\"\n\
         type = \"terminal\"\n\
         is_focused = true\n\
         commands = [{}]\n",
        toml_string(&format!("Scry: {title}")),
        toml_string(&title),
        toml_string(&shell.pane_command(command)),
    )
}

/// Why a terminal could not run a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalError {
    /// Warp's folder of tab configs is missing: Warp is not installed (or too old).
    NotInstalled,
    Failed(String),
}

/// Runs a command in a new terminal tab.
pub trait Terminal: Send + Sync + std::fmt::Debug {
    fn run(&self, shell: Shell, command: &str) -> Result<(), TerminalError>;
}

/// Warp, through a tab config and its `warp://` address.
pub struct Warp {
    /// `%APPDATA%\warp\Warp\data\tab_configs` (Warp Preview: `WarpPreview`).
    folder: Option<PathBuf>,
    /// `warp`, or `warppreview` for Warp Preview.
    scheme: &'static str,
    platform: Arc<dyn Platform>,
    counter: AtomicU64,
}

impl std::fmt::Debug for Warp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Warp")
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

impl Warp {
    /// The Warp of the signed-in user: the stable channel, else Warp Preview.
    pub fn new(platform: Arc<dyn Platform>) -> Self {
        let folder = |channel: &str| {
            std::env::var_os("APPDATA").map(|a| {
                PathBuf::from(a)
                    .join("warp")
                    .join(channel)
                    .join("data")
                    .join("tab_configs")
            })
        };
        let stable = folder("Warp");
        let preview = folder("WarpPreview");
        if !stable.as_deref().is_some_and(Path::is_dir)
            && preview.as_deref().is_some_and(Path::is_dir)
        {
            return Self {
                scheme: "warppreview",
                ..Self::with_folder(preview, platform)
            };
        }
        Self::with_folder(stable, platform)
    }

    /// With another folder of tab configs (tests); the address is `warp://`.
    pub fn with_folder(folder: Option<PathBuf>, platform: Arc<dyn Platform>) -> Self {
        Self {
            folder,
            scheme: "warp",
            platform,
            counter: AtomicU64::new(0),
        }
    }

    /// Removes Scry's tab configs older than [`REMOVE_AFTER`] (left over when Scry ended
    /// before it removed them); a file that cannot be removed now is left for the next run.
    fn clean(folder: &Path) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for e in entries.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if !(name.starts_with(PREFIX) && name.ends_with(".toml")) {
                continue;
            }
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age >= REMOVE_AFTER);
            if old && let Err(err) = std::fs::remove_file(e.path()) {
                tracing::debug!(file = %name, error = %err, "Scry tab config not removed");
            }
        }
    }
}

impl Terminal for Warp {
    fn run(&self, shell: Shell, command: &str) -> Result<(), TerminalError> {
        let folder = self
            .folder
            .as_deref()
            .filter(|f| f.is_dir())
            .ok_or(TerminalError::NotInstalled)?;
        Self::clean(folder);
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let stem = format!(
            "{PREFIX}{millis}-{}",
            self.counter.fetch_add(1, Ordering::Relaxed)
        );
        let file = folder.join(format!("{stem}.toml"));
        std::fs::write(&file, tab_config(shell, command))
            .map_err(|e| TerminalError::Failed(e.to_string()))?;
        let opened = self
            .platform
            .open(&format!("{}://tab_config/{stem}", self.scheme))
            .map_err(|e| TerminalError::Failed(e.to_string()));
        // Removed once Warp has read it (at once if Warp could not be asked): it would stay in
        // Warp's "+" menu, the command in plain text and runnable with one click.
        let delay = if opened.is_ok() {
            REMOVE_AFTER
        } else {
            Duration::ZERO
        };
        let removal = std::thread::Builder::new()
            .name("scry-warp-tab-config".to_owned())
            .spawn(move || {
                std::thread::sleep(delay);
                if let Err(e) = std::fs::remove_file(&file) {
                    tracing::debug!(error = %e, "Scry tab config not removed");
                }
            });
        if let Err(e) = removal {
            tracing::debug!(error = %e, "Scry tab config is removed by the next run");
        }
        opened
    }
}

/// `ps` or `cmd`: the typed command, run in Warp.
#[derive(Debug)]
pub struct ShellProvider {
    shell: Shell,
    terminal: Arc<dyn Terminal>,
    german: bool,
}

impl ShellProvider {
    pub fn new(shell: Shell, terminal: Arc<dyn Terminal>, german: bool) -> Self {
        Self {
            shell,
            terminal,
            german,
        }
    }

    fn tr(&self, de: &'static str, en: &'static str) -> &'static str {
        if self.german { de } else { en }
    }
}

#[async_trait]
impl Provider for ShellProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local(self.shell.id(), self.shell.name(self.german))
            .keyword(self.shell.keyword())
            // Only with its keyword: every search is no command.
            .global(false)
            .changes(true)
            .transient()
            .icon(Icon::Builtin("terminal".to_owned()))
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let name = self.shell.name(self.german);
        let typed = query.text.trim();
        if typed.is_empty() {
            return Ok(Vec::new());
        }
        // The subtitle names the shell, not the action: in read-only mode Enter only copies.
        let mut item = match check_command(typed) {
            Ok(command) => Item::new(item_id(self.shell, command), command)
                .icon(Icon::Builtin("terminal".to_owned()))
                .subtitle(format!("{name} · Warp"))
                .action(Action::invoke(
                    "run",
                    self.tr("In Warp ausführen", "Run in Warp"),
                    Risk::Change,
                    json!({ "command": command }),
                ))
                .action(Action::copy(
                    "copy",
                    self.tr("Befehl kopieren", "Copy command"),
                    command,
                )),
            // Shown with the reason (a result without an action would not be shown at all);
            // the text can still be copied.
            Err(refusal) => Item::new(item_id(self.shell, typed), typed)
                .icon(Icon::Builtin("terminal".to_owned()))
                .subtitle(refusal.text(self.german))
                .action(Action::copy(
                    "copy",
                    self.tr("Text kopieren", "Copy text"),
                    typed,
                )),
        };
        item.relevance = Some(1.0);
        Ok(vec![item])
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &Value,
    ) -> Result<ActionOutcome, ProviderError> {
        if command != "run" {
            return Err(ProviderError::invalid(format!(
                "{item_id:?} has no action {command:?}"
            )));
        }
        let typed = args.get("command").and_then(Value::as_str).unwrap_or("");
        let command =
            check_command(typed).map_err(|r| ProviderError::invalid(r.text(self.german)))?;
        // Only the command of the result that was chosen.
        if item_id != self::item_id(self.shell, command) {
            return Err(ProviderError::invalid(format!(
                "{item_id:?} is not the result of this command"
            )));
        }
        let terminal = Arc::clone(&self.terminal);
        let shell = self.shell;
        let owned = command.to_owned();
        let result = tokio::task::spawn_blocking(move || terminal.run(shell, &owned))
            .await
            .map_err(|e| ProviderError::failed(format!("Warp: {e}")))?;
        match result {
            Ok(()) => Ok(ActionOutcome::closed()),
            Err(TerminalError::NotInstalled) => Err(ProviderError::unsupported(self.tr(
                "Warp wurde nicht gefunden (installieren oder einmal starten)",
                "Warp was not found (install it or start it once)",
            ))),
            Err(TerminalError::Failed(e)) => Err(ProviderError::failed(format!(
                "{}: {e}",
                self.tr("Warp startet nicht", "Warp does not start")
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_core::{ActionKind, PlatformCall, RecordingPlatform};

    fn q(keyword: &str, text: &str) -> Query {
        Query {
            raw: format!("{keyword} {text}"),
            text: text.into(),
            keyword: Some(keyword.into()),
            generation: 1,
        }
    }

    #[test]
    fn commands_are_checked() {
        assert_eq!(check_command("  Get-Process  "), Ok("Get-Process"));
        assert_eq!(check_command(" "), Err(Refusal::Empty));
        assert_eq!(check_command("dir\r\ndel x"), Err(Refusal::Lines));
        assert_eq!(check_command("echo {{x}}"), Err(Refusal::Braces));
        assert_eq!(check_command(&"x".repeat(4001)), Err(Refusal::TooLong));
        assert!(check_command(&"x".repeat(4000)).is_ok());
        // A single brace is ordinary PowerShell.
        assert!(check_command("Get-ChildItem | ForEach-Object { $_.Name }").is_ok());
    }

    #[test]
    fn the_tab_config_runs_the_command_and_quotes_it_for_toml() {
        let cfg = tab_config(Shell::PowerShell, r#"Write-Host "a\b" `t"#);
        assert!(
            cfg.contains(r#"commands = ["Write-Host \"a\\b\" `t"]"#),
            "{cfg}"
        );
        assert!(cfg.contains("type = \"terminal\""), "{cfg}");
        let cmd = tab_config(Shell::Cmd, r#"dir "C:\Program Files" & echo it's"#);
        assert!(
            cmd.contains(
                r#"commands = ["cmd.exe /d /s /c 'dir \"C:\\Program Files\" & echo it''s'"]"#
            ),
            "{cmd}"
        );
        // A long command gets a short title; a control character is escaped.
        let long = tab_config(Shell::PowerShell, &format!("{}\u{7}", "y".repeat(60)));
        assert!(
            long.contains("title = \"yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy…\""),
            "{long}"
        );
        assert!(long.contains("\\u0007"), "{long}");
        assert_eq!(toml_string("tab\there"), "\"tab\\there\"");
    }

    #[test]
    fn warp_gets_a_tab_config_and_its_address() {
        let dir = tempfile::tempdir().unwrap();
        // An old tab config of Scry goes, one of the user's and a fresh one of Scry stay.
        let old = dir.path().join("scry-run-1-0.toml");
        std::fs::write(&old, "x").unwrap();
        let past = SystemTime::now() - Duration::from_secs(120);
        std::fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(past)
            .unwrap();
        let mine = dir.path().join("my_tab_config.toml");
        std::fs::write(&mine, "name = \"mine\"").unwrap();
        let mine_old = dir.path().join("my_old.toml");
        std::fs::write(&mine_old, "x").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&mine_old)
            .unwrap()
            .set_modified(past)
            .unwrap();

        let platform = Arc::new(RecordingPlatform::default());
        let warp = Warp::with_folder(Some(dir.path().to_owned()), platform.clone());
        warp.run(Shell::Cmd, "ver").unwrap();
        assert!(!old.exists());
        assert!(mine.exists() && mine_old.exists());
        let written: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(PREFIX))
            .collect();
        assert_eq!(written.len(), 1, "{written:?}");
        let stem = written[0].trim_end_matches(".toml");
        let text = std::fs::read_to_string(dir.path().join(&written[0])).unwrap();
        assert!(text.contains("cmd.exe /d /s /c 'ver'"), "{text}");
        assert_eq!(
            *platform.calls.lock(),
            [PlatformCall::Open(format!("warp://tab_config/{stem}"))]
        );

        let missing = Warp::with_folder(Some(dir.path().join("nope")), platform.clone());
        assert_eq!(
            missing.run(Shell::PowerShell, "x"),
            Err(TerminalError::NotInstalled)
        );
        let none = Warp::with_folder(None, platform);
        assert_eq!(
            none.run(Shell::PowerShell, "x"),
            Err(TerminalError::NotInstalled)
        );
    }

    #[derive(Debug, Default)]
    struct Recorder {
        runs: parking_lot::Mutex<Vec<(Shell, String)>>,
        missing: bool,
    }

    impl Terminal for Recorder {
        fn run(&self, shell: Shell, command: &str) -> Result<(), TerminalError> {
            if self.missing {
                return Err(TerminalError::NotInstalled);
            }
            self.runs.lock().push((shell, command.to_owned()));
            Ok(())
        }
    }

    #[tokio::test]
    async fn the_typed_command_is_offered_and_run() {
        let rec = Arc::new(Recorder::default());
        let p = ShellProvider::new(Shell::PowerShell, rec.clone(), true);
        let info = p.info();
        assert_eq!(
            (
                info.id.as_str(),
                info.keyword.as_deref(),
                info.global,
                info.changes,
                info.transient
            ),
            ("powershell", Some("ps"), false, true, true)
        );
        let items = p.search(&q("ps", "Get-Service w*")).await.unwrap();
        assert_eq!(items.len(), 1);
        let it = &items[0];
        assert_eq!(it.title, "Get-Service w*");
        assert_eq!(it.id, item_id(Shell::PowerShell, "Get-Service w*"));
        assert_eq!(it.subtitle.as_deref(), Some("PowerShell · Warp"));
        assert_eq!(it.actions[0].risk, Risk::Change);
        assert!(
            matches!(&it.actions[1].kind, ActionKind::Copy { text } if text == "Get-Service w*")
        );
        // Another command under this result's id is refused; the ids differ by command.
        let e = p
            .execute(&it.id, "run", &json!({ "command": "Stop-Computer" }))
            .await
            .unwrap_err();
        assert!(e.message.contains("not the result"), "{}", e.message);
        assert_ne!(it.id, item_id(Shell::PowerShell, "Stop-Computer"));
        assert_ne!(it.id, item_id(Shell::Cmd, "Get-Service w*"));
        p.execute(&it.id, "run", &json!({ "command": "Get-Service w*" }))
            .await
            .unwrap();
        assert_eq!(
            *rec.runs.lock(),
            [(Shell::PowerShell, "Get-Service w*".to_owned())]
        );
        // Without the keyword nothing; an empty command nothing.
        let global = Query {
            raw: "Get-Service".into(),
            text: "Get-Service".into(),
            keyword: None,
            generation: 1,
        };
        assert!(p.search(&global).await.unwrap().is_empty());
        assert!(p.search(&q("ps", "  ")).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn refused_commands_offer_no_run_and_are_refused_when_run() {
        let rec = Arc::new(Recorder::default());
        let p = ShellProvider::new(Shell::Cmd, rec.clone(), false);
        let items = p.search(&q("cmd", "echo {{x}}")).await.unwrap();
        // Shown with the reason; only copying is offered.
        let ids: Vec<_> = items[0].actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["copy"]);
        let bell = p.search(&q("cmd", "echo \u{7}")).await.unwrap();
        assert_eq!(
            bell[0].subtitle.as_deref(),
            Some("The command contains control characters")
        );
        assert!(
            items[0]
                .subtitle
                .as_deref()
                .unwrap_or("")
                .contains("parameter")
        );
        let e = p
            .execute("run", "run", &json!({ "command": "a\nb" }))
            .await
            .unwrap_err();
        assert_eq!(e.message, "Single-line commands only");
        assert!(p.execute("x", "run", &json!({})).await.is_err());
        assert!(rec.runs.lock().is_empty());
        let items = p.search(&q("cmd", "dir")).await.unwrap();
        assert_eq!(items[0].subtitle.as_deref(), Some("Command Prompt · Warp"));
    }

    #[tokio::test]
    async fn a_missing_warp_is_said() {
        let rec = Arc::new(Recorder {
            missing: true,
            ..Recorder::default()
        });
        let p = ShellProvider::new(Shell::PowerShell, rec, true);
        let e = p
            .execute(
                &item_id(Shell::PowerShell, "dir"),
                "run",
                &json!({ "command": "dir" }),
            )
            .await
            .unwrap_err();
        assert!(
            e.message.contains("Warp wurde nicht gefunden"),
            "{}",
            e.message
        );
    }
}
