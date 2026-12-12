//! A stand-in for `claude.exe`/`codex.exe` in the integration tests of `scry-ai`. Not part of
//! Scry.
//!
//! It reads what to do from `fake.json` in its working folder: for its n-th start (counted by
//! the lines of `calls.jsonl` there) the n-th entry of `runs` (the last one when there are
//! fewer): lines to print with a delay, error output, an exit code, whether to hang, whether to
//! start a child process that writes a heartbeat file. Every start is recorded in `calls.jsonl`
//! with its arguments, working folder and whether stdin was closed.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--child") {
        if let Some(file) = args.get(1) {
            heartbeat(Path::new(file));
        }
        return;
    }
    if args.first().map(String::as_str) == Some("--version") {
        let _ = writeln!(std::io::stdout(), "9.9.9 (test cli)");
        return;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let calls = cwd.join("calls.jsonl");
    let index = std::fs::read_to_string(&calls)
        .map(|t| t.lines().count())
        .unwrap_or(0);
    let record = json!({
        "args": args,
        "cwd": cwd.display().to_string(),
        "stdin": stdin_state(),
    });
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&calls)
    {
        // One write for the whole line: tests read the file while the run goes on and must
        // never see half a record.
        let _ = f.write_all(format!("{record}\n").as_bytes());
    }

    let config: Value = std::fs::read_to_string(cwd.join("fake.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let runs = config["runs"].as_array().cloned().unwrap_or_default();
    let run = runs
        .get(index)
        .or_else(|| runs.last())
        .cloned()
        .unwrap_or(Value::Null);

    if run["child"].as_bool() == Some(true)
        && let Ok(me) = std::env::current_exe()
    {
        let beat = cwd.join("heartbeat.txt");
        let mut cmd = std::process::Command::new(me);
        cmd.arg("--child")
            .arg(&beat)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let _ = cmd.spawn();
    }

    let delay = Duration::from_millis(run["delay_ms"].as_u64().unwrap_or(0));
    let mut out = std::io::stdout().lock();
    if let Some(text) = run["long_line_bytes"].as_u64() {
        let line = "y".repeat(usize::try_from(text).unwrap_or(0));
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
    if let Some(lines) = run["lines"].as_array() {
        for line in lines {
            let text = line
                .as_str()
                .map_or_else(|| line.to_string(), str::to_owned);
            let _ = writeln!(out, "{text}");
            let _ = out.flush();
            std::thread::sleep(delay);
        }
    }
    if let Some(n) = run["flood_bytes"].as_u64() {
        let chunk = "x".repeat(8192);
        let mut written = 0u64;
        while written < n {
            if writeln!(out, "{chunk}").is_err() {
                break;
            }
            written += 8193;
        }
        let _ = out.flush();
    }
    drop(out);
    if let Some(text) = run["stderr"].as_str() {
        let _ = writeln!(std::io::stderr(), "{text}");
    }
    if run["hang"].as_bool() == Some(true) {
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    let code = run["exit_code"].as_i64().unwrap_or(0);
    std::process::exit(i32::try_from(code).unwrap_or(1));
}

/// "eof" when stdin is closed or empty, "open" when reading it would wait, "data" otherwise.
fn stdin_state() -> &'static str {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 16];
        let state = match std::io::stdin().read(&mut buf) {
            Ok(0) | Err(_) => "eof",
            Ok(_) => "data",
        };
        let _ = tx.send(state);
    });
    rx.recv_timeout(Duration::from_millis(800))
        .unwrap_or("open")
}

/// Writes the time into `file` every 50 ms, until the process is ended.
fn heartbeat(file: &Path) {
    let mut n = 0u64;
    loop {
        n += 1;
        let _ = std::fs::write(file, n.to_string());
        std::thread::sleep(Duration::from_millis(50));
    }
}
