//! The `scryctl` binary against a stand-in server under a pipe of its own (`SCRY_IPC_PIPE`), so
//! a running Scry of the user is never asked.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use scry_ipc::{Handler, Request, Response, StatusReport};
use tokio_util::sync::CancellationToken;

const SCRYCTL: &str = env!("CARGO_BIN_EXE_scryctl");
static N: AtomicUsize = AtomicUsize::new(0);

struct StandIn {
    seen: Mutex<Vec<Request>>,
}

#[async_trait::async_trait]
impl Handler for StandIn {
    async fn handle(&self, request: Request) -> Response {
        self.seen.lock().push(request.clone());
        match request {
            Request::Status => Response::Status(StatusReport {
                empty: false,
                worst: Some(scry_ipc::Health::Degraded),
                ok: 4,
                degraded: 1,
                down: 0,
                unknown: 0,
                problems: Vec::new(),
                text: "Scry – 1 Störung".into(),
                short: "1 Störung".into(),
            }),
            Request::Reload => Response::error("reload-failed", "the file is not valid TOML"),
            _ => Response::Ok { message: None },
        }
    }
}

fn scryctl(pipe: &str, args: &[&str]) -> Output {
    Command::new(SCRYCTL)
        .args(args)
        .env("SCRY_IPC_PIPE", pipe)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn talks_to_the_running_scry() {
    let pipe = format!(
        r"\\.\pipe\scryctl-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    );
    let stand_in = Arc::new(StandIn {
        seen: Mutex::new(Vec::new()),
    });
    let cancel = CancellationToken::new();
    let (p, h, c) = (pipe.clone(), stand_in.clone(), cancel.clone());
    tokio::spawn(async move { scry_ipc::serve_at(&p, h, c).await.unwrap() });
    tokio::time::sleep(Duration::from_millis(200)).await;

    let p = pipe.clone();
    let (bar, show, reload) = tokio::task::spawn_blocking(move || {
        (
            scryctl(&p, &["status", "--bar"]),
            scryctl(&p, &["show", "px", "web"]),
            scryctl(&p, &["reload"]),
        )
    })
    .await
    .unwrap();
    assert_eq!(bar.status.code(), Some(0), "{}", text(&bar.stderr));
    assert_eq!(text(&bar.stdout), "1 Störung\n");
    assert_eq!(show.status.code(), Some(0), "{}", text(&show.stderr));
    assert_eq!(reload.status.code(), Some(1));
    assert!(
        text(&reload.stderr).contains("not valid TOML"),
        "{}",
        text(&reload.stderr)
    );
    assert!(stand_in.seen.lock().contains(&Request::Show {
        query: Some("px web".into())
    }));
    cancel.cancel();
}

#[test]
fn without_scry_the_bar_widget_hides() {
    let out = scryctl(r"\\.\pipe\scryctl-test-nobody", &["status", "--bar"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(out.stdout.is_empty());
    assert!(text(&out.stderr).contains("not running"));
}

#[test]
fn wrong_usage_says_how() {
    let out = scryctl(r"\\.\pipe\scryctl-test-nobody", &["frobnicate"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("Usage:"));
    let out = scryctl(r"\\.\pipe\scryctl-test-nobody", &["--version"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&out.stdout).starts_with("scryctl "));
}
