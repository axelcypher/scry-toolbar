//! `scryctl`: the command line of Scry.
//!
//! Most commands talk to the running `scry.exe` over its per-user named pipe (`scry-ipc`);
//! `secrets` and `config check` work without it. Exit codes: 0 done, 1 failed, 2 wrong usage,
//! 3 Scry is not running. A status bar (the Tessera bar's `custom` widget) runs
//! `scryctl status --bar` and hides the widget while Scry does not run.

use std::io::{self, IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use scry_ipc::{ClientError, Request, Response, StatusReport};
use scry_secrets::{CredentialStore, SecretString};
use zeroize::Zeroizing;

mod prompt;

const USAGE: &str = "\
scryctl – the command line of Scry

Usage:
  scryctl show [QUERY…]          show the launcher, with QUERY typed in
  scryctl settings [SECTION]     open the settings (e.g. integrations, secrets)
  scryctl reload                 read the configuration file again
  scryctl status [--json|--bar]  health of the homelab (--bar: one short line)
  scryctl ping                   is Scry running?
  scryctl secrets list           Scry's entries in the Windows Credential Manager
  scryctl secrets set NAME       store a value (typed hidden, or piped on stdin)
  scryctl secrets delete NAME    delete an entry
  scryctl config check [FILE]    check scry.toml (default: the one Scry reads)
  scryctl help | --version

NAME starts with \"scry/\", e.g. scry/proxmox; refer to it as \"credman:scry/proxmox\".
Exit codes: 0 done, 1 failed, 2 wrong usage, 3 Scry is not running.
";

/// How the status is printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusFormat {
    Text,
    Json,
    Bar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    Ping,
    Show(Option<String>),
    Settings(Option<String>),
    Reload,
    Status(StatusFormat),
    SecretsList,
    SecretsSet(String),
    SecretsDelete(String),
    ConfigCheck(Option<PathBuf>),
}

fn parse(args: &[String]) -> Result<Command, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let rest = |from: usize| {
        let words = args.get(from..).unwrap_or_default().join(" ");
        (!words.trim().is_empty()).then(|| words.trim().to_owned())
    };
    match args.as_slice() {
        [] | ["help" | "-h" | "--help", ..] => Ok(Command::Help),
        ["--version" | "-V" | "version"] => Ok(Command::Version),
        ["ping"] => Ok(Command::Ping),
        ["show", ..] => Ok(Command::Show(rest(1))),
        ["settings"] => Ok(Command::Settings(None)),
        ["settings", section] => Ok(Command::Settings(Some((*section).to_owned()))),
        ["reload"] => Ok(Command::Reload),
        ["status"] => Ok(Command::Status(StatusFormat::Text)),
        ["status", "--json"] => Ok(Command::Status(StatusFormat::Json)),
        ["status", "--bar"] => Ok(Command::Status(StatusFormat::Bar)),
        ["secrets", "list"] => Ok(Command::SecretsList),
        ["secrets", "set", name] => Ok(Command::SecretsSet((*name).to_owned())),
        ["secrets", "delete", name] => Ok(Command::SecretsDelete((*name).to_owned())),
        ["config", "check"] => Ok(Command::ConfigCheck(None)),
        ["config", "check", file] => Ok(Command::ConfigCheck(Some(PathBuf::from(file)))),
        [first, ..] => Err(format!("unknown command or arguments: {first} …")),
    }
}

/// The result of a command: its exit code and what it printed.
struct Outcome {
    code: u8,
    out: String,
    err: String,
}

impl Outcome {
    fn ok(out: impl Into<String>) -> Self {
        Self {
            code: 0,
            out: out.into(),
            err: String::new(),
        }
    }
    fn fail(code: u8, err: impl Into<String>) -> Self {
        Self {
            code,
            out: String::new(),
            err: err.into(),
        }
    }
}

/// Talks to the running Scry. `SCRY_IPC_PIPE` overrides the pipe (for tests).
async fn ask(request: Request) -> Result<Response, Outcome> {
    let timeout = Duration::from_secs(5);
    let result = match std::env::var("SCRY_IPC_PIPE")
        .ok()
        .filter(|p| !p.is_empty())
    {
        Some(pipe) => ipc_at(&pipe, &request, timeout).await,
        None => ipc(&request, timeout).await,
    };
    match result {
        Ok(Response::Error { code, message }) => {
            Err(Outcome::fail(1, format!("{message} ({code})")))
        }
        Ok(r) => Ok(r),
        Err(ClientError::NotRunning) => Err(Outcome::fail(3, "Scry is not running")),
        Err(e) => Err(Outcome::fail(1, e.to_string())),
    }
}

#[cfg(windows)]
async fn ipc(request: &Request, timeout: Duration) -> Result<Response, ClientError> {
    scry_ipc::request(request, timeout).await
}

#[cfg(windows)]
async fn ipc_at(pipe: &str, request: &Request, timeout: Duration) -> Result<Response, ClientError> {
    scry_ipc::request_at(pipe, request, timeout).await
}

#[cfg(not(windows))]
async fn ipc(_: &Request, _: Duration) -> Result<Response, ClientError> {
    Err(ClientError::NotRunning)
}

#[cfg(not(windows))]
async fn ipc_at(_: &str, _: &Request, _: Duration) -> Result<Response, ClientError> {
    Err(ClientError::NotRunning)
}

/// `scryctl --version`: `scryctl X.Y.Z (build N)`, or `scryctl X.Y.Z` for a local build.
fn version_text() -> String {
    format!("scryctl {}\n", scry_common::version::label())
}

/// The answer of a running Scry to `ping`, with its build number when it has one.
fn ping_text(version: &str, protocol: u32, build: Option<u32>) -> String {
    let label = scry_common::version::version_label(&printable(version), build);
    format!("Scry {label} is running (protocol {protocol})\n")
}

/// Text from the homelab for a terminal: control characters (and so escape sequences) removed.
fn printable(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

fn status_text(report: &StatusReport, format: StatusFormat) -> String {
    match format {
        StatusFormat::Bar => format!("{}\n", printable(&report.short)),
        StatusFormat::Json => match serde_json::to_string_pretty(report) {
            Ok(json) => format!("{json}\n"),
            Err(e) => format!("{{\"error\":\"{e}\"}}\n"),
        },
        StatusFormat::Text => {
            let mut out = format!("{}\n", printable(&report.text));
            for p in &report.problems {
                let mark = match p.health {
                    scry_ipc::Health::Down => "✗",
                    scry_ipc::Health::Degraded => "!",
                    _ => "?",
                };
                out.push_str(&format!(
                    "  {mark} {} › {}",
                    printable(&p.source),
                    printable(&p.title)
                ));
                if let Some(d) = &p.detail {
                    out.push_str(&format!(": {}", printable(d)));
                }
                out.push('\n');
            }
            out
        }
    }
}

async fn run(command: Command, store: &dyn CredentialStore) -> Outcome {
    let done = |r: Result<Response, Outcome>| match r {
        Ok(Response::Ok { message }) => {
            Outcome::ok(message.map(|m| format!("{m}\n")).unwrap_or_default())
        }
        Ok(other) => Outcome::fail(1, format!("unexpected answer: {other:?}")),
        Err(o) => o,
    };
    match command {
        Command::Help => Outcome::ok(USAGE),
        Command::Version => Outcome::ok(version_text()),
        Command::Ping => match ask(Request::Ping).await {
            Ok(Response::Pong {
                version,
                protocol,
                build,
            }) => Outcome::ok(ping_text(&version, protocol, build)),
            Ok(other) => Outcome::fail(1, format!("unexpected answer: {other:?}")),
            Err(o) => o,
        },
        Command::Show(query) => done(ask(Request::Show { query }).await),
        Command::Settings(section) => done(ask(Request::Settings { section }).await),
        Command::Reload => done(ask(Request::Reload).await),
        Command::Status(format) => match ask(Request::Status).await {
            Ok(Response::Status(report)) => Outcome::ok(status_text(&report, format)),
            Ok(other) => Outcome::fail(1, format!("unexpected answer: {other:?}")),
            Err(o) => o,
        },
        Command::SecretsList => match store.list(scry_secrets::SCRY_PREFIX) {
            Ok(list) => Outcome::ok(
                list.iter()
                    .map(|c| format!("{}\n", c.target))
                    .collect::<String>(),
            ),
            Err(e) => Outcome::fail(1, e.to_string()),
        },
        Command::SecretsSet(name) => {
            let Some(target) = scry_secrets::scry_target(&name) else {
                return Outcome::fail(
                    2,
                    format!("NAME must start with {}", scry_secrets::SCRY_PREFIX),
                );
            };
            let value = match read_value(target) {
                Ok(v) => v,
                Err(e) => return Outcome::fail(1, e),
            };
            if value.is_empty() {
                return Outcome::fail(1, "no value given; nothing stored");
            }
            match store.write(target, &value, Some("Scry")) {
                Ok(()) => {
                    // A running Scry forgets what it read from Vault with the old value (as
                    // after storing in the settings window); without Scry nothing is to do.
                    let _ = ask(Request::SecretsChanged).await;
                    Outcome::ok(format!(
                        "stored {target}; refer to it as \"credman:{target}\"\n"
                    ))
                }
                Err(e) => Outcome::fail(1, e.to_string()),
            }
        }
        Command::SecretsDelete(name) => {
            let Some(target) = scry_secrets::scry_target(&name) else {
                return Outcome::fail(
                    2,
                    format!("NAME must start with {}", scry_secrets::SCRY_PREFIX),
                );
            };
            match store.delete(target) {
                Ok(true) => Outcome::ok(format!("deleted {target}\n")),
                Ok(false) => Outcome::fail(1, format!("{target} does not exist")),
                Err(e) => Outcome::fail(1, e.to_string()),
            }
        }
        Command::ConfigCheck(file) => config_check(file),
    }
}

/// The value to store: piped on stdin (one line, its line end dropped), or typed hidden.
fn read_value(target: &str) -> Result<SecretString, String> {
    if io::stdin().is_terminal() {
        prompt::hidden(&format!("Value for {target}: ")).map_err(|e| e.to_string())
    } else {
        // The first line only (a second line or a comment is not stored with it); the buffer is
        // wiped.
        // Room for all of it at once: a growing buffer would leave copies behind.
        let mut text = Zeroizing::new(String::with_capacity(64 * 1024 + 4));
        io::stdin()
            .take(64 * 1024)
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        let first = text.lines().next().unwrap_or_default();
        Ok(SecretString::new(first.trim_end_matches('\r')))
    }
}

fn config_check(file: Option<PathBuf>) -> Outcome {
    let path = match file {
        Some(p) => p,
        None => match scry_common::Paths::from_env() {
            Ok(paths) => paths.config_file(),
            Err(e) => return Outcome::fail(1, e.to_string()),
        },
    };
    let loaded = match scry_config::load_file(&path) {
        Ok(l) => l,
        Err(e) => return Outcome::fail(1, e.to_string()),
    };
    let mut out = String::new();
    for d in &loaded.diagnostics {
        out.push_str(&format!("{d}\n"));
    }
    let errors = loaded.errors().count();
    let warnings = loaded.diagnostics.len() - errors;
    out.push_str(&format!(
        "{}: {errors} error(s), {warnings} warning(s)\n",
        path.display()
    ));
    Outcome {
        code: u8::from(errors > 0 || loaded.fatal),
        out,
        err: String::new(),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match parse(&args) {
        Err(e) => Outcome::fail(2, format!("{e}\n\n{USAGE}")),
        Ok(command) => {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(e) => return report(Outcome::fail(1, e.to_string())),
            };
            let store = scry_secrets::platform_store();
            runtime.block_on(run(command, store.as_ref()))
        }
    };
    report(outcome)
}

fn report(outcome: Outcome) -> ExitCode {
    let _ = io::stdout().lock().write_all(outcome.out.as_bytes());
    if !outcome.err.is_empty() {
        let mut err = io::stderr().lock();
        let _ = writeln!(err, "scryctl: {}", outcome.err.trim_end());
    }
    ExitCode::from(outcome.code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::MemoryStore;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn commands_parse() {
        assert_eq!(parse(&args("")), Ok(Command::Help));
        assert_eq!(
            parse(&args("show px web")),
            Ok(Command::Show(Some("px web".into())))
        );
        assert_eq!(parse(&args("show")), Ok(Command::Show(None)));
        assert_eq!(
            parse(&args("status --bar")),
            Ok(Command::Status(StatusFormat::Bar))
        );
        assert_eq!(
            parse(&args("settings integrations")),
            Ok(Command::Settings(Some("integrations".into())))
        );
        assert_eq!(
            parse(&args("secrets set scry/px")),
            Ok(Command::SecretsSet("scry/px".into()))
        );
        assert_eq!(
            parse(&args("config check C:/x.toml")),
            Ok(Command::ConfigCheck(Some("C:/x.toml".into())))
        );
        assert!(parse(&args("status --yaml")).is_err());
        assert!(parse(&args("secrets set")).is_err());
        assert!(parse(&args("frobnicate")).is_err());
    }

    fn report(short: &str) -> StatusReport {
        StatusReport {
            empty: false,
            worst: Some(scry_ipc::Health::Down),
            ok: 3,
            degraded: 0,
            down: 1,
            unknown: 0,
            problems: vec![scry_ipc::Problem {
                source: "pve".into(),
                title: "node pve1".into(),
                health: scry_ipc::Health::Down,
                detail: Some("unreachable".into()),
            }],
            text: "Scry – 1 problem".into(),
            short: short.into(),
        }
    }

    #[test]
    fn versions_show_the_build_number_of_test_builds_and_releases() {
        let own = version_text();
        assert!(own.starts_with("scryctl "), "{own:?}");
        assert_eq!(own, format!("scryctl {}\n", scry_common::version::label()));
        assert_eq!(
            ping_text("0.2.0", 1, Some(27)),
            "Scry 0.2.0 (build 27) is running (protocol 1)\n"
        );
        // A local build (or an older Scry) sends no build number.
        assert_eq!(
            ping_text("0.2.0", 1, None),
            "Scry 0.2.0 is running (protocol 1)\n"
        );
        assert_eq!(
            ping_text("0.2.0\u{1b}[2J", 1, None),
            "Scry 0.2.0[2J is running (protocol 1)\n"
        );
    }

    #[test]
    fn text_from_the_homelab_reaches_the_terminal_without_control_characters() {
        let mut r = report("1 problem\u{1b}[2J");
        r.problems[0].detail = Some("down\u{1b}]0;title\u{7}\r\nnext".into());
        assert_eq!(status_text(&r, StatusFormat::Bar), "1 problem[2J\n");
        let text = status_text(&r, StatusFormat::Text);
        assert!(
            !text.chars().any(|c| c.is_control() && c != '\n'),
            "{text:?}"
        );
        assert!(text.ends_with(": down]0;titlenext\n"), "{text:?}");
    }

    #[test]
    fn the_status_prints_for_people_bars_and_programs() {
        let r = report("1 problem");
        assert_eq!(status_text(&r, StatusFormat::Bar), "1 problem\n");
        assert_eq!(
            status_text(&r, StatusFormat::Text),
            "Scry – 1 problem\n  ✗ pve › node pve1: unreachable\n"
        );
        let json: serde_json::Value =
            serde_json::from_str(&status_text(&r, StatusFormat::Json)).unwrap();
        assert_eq!(json["down"], 1);
        assert_eq!(json["problems"][0]["health"], "down");
    }

    #[tokio::test]
    async fn secrets_are_only_scrys_own() {
        let store = MemoryStore::new();
        store
            .write("scry/px", &SecretString::new("v"), None)
            .unwrap();
        store
            .write("other/x", &SecretString::new("v"), None)
            .unwrap();
        let out = run(Command::SecretsList, &store).await;
        assert_eq!(out.out, "scry/px\n");
        let out = run(Command::SecretsDelete("other/x".into()), &store).await;
        assert_eq!(out.code, 2);
        assert!(store.read("other/x").unwrap().is_some());
        let out = run(Command::SecretsDelete("scry/px".into()), &store).await;
        assert_eq!(out.code, 0);
        assert!(store.read("scry/px").unwrap().is_none());
        assert_eq!(run(Command::SecretsSet("px".into()), &store).await.code, 2);
    }

    #[test]
    fn config_check_reports_errors_with_its_exit_code() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.toml");
        std::fs::write(&good, "[general]\nautostart = false\n").unwrap();
        let o = config_check(Some(good));
        assert_eq!(o.code, 0, "{}", o.out);
        assert!(o.out.ends_with(": 0 error(s), 0 warning(s)\n"), "{}", o.out);
        let bad = dir.path().join("bad.toml");
        std::fs::write(
            &bad,
            "[[integrations.homeassistant]]\nname = \"ha\"\nurl = \"https://ha.example.internal\"\ntoken = \"env:scry/ha\"\n",
        )
        .unwrap();
        let o = config_check(Some(bad));
        assert_eq!(o.code, 1);
        assert!(
            o.out.contains("integrations.homeassistant[0].token"),
            "{}",
            o.out
        );
    }
}
