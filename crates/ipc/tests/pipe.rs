//! The named pipe end to end, under names of its own (never the pipe of a running Scry).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use scry_ipc::{ClientError, Handler, Request, Response, request_at, serve_at};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::ClientOptions;
use tokio_util::sync::CancellationToken;

static N: AtomicUsize = AtomicUsize::new(0);

fn name() -> String {
    format!(
        r"\\.\pipe\scry-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    )
}

struct Echo {
    delay: Duration,
}

#[async_trait::async_trait]
impl Handler for Echo {
    async fn handle(&self, request: Request) -> Response {
        tokio::time::sleep(self.delay).await;
        match request {
            Request::Ping => Response::Pong {
                version: "test".into(),
                protocol: scry_ipc::PROTOCOL_VERSION,
                build: None,
            },
            Request::Show { query } => Response::Ok { message: query },
            _ => Response::error("unsupported", "not in this test"),
        }
    }
}

fn start(delay: Duration) -> (String, CancellationToken) {
    let name = name();
    let cancel = CancellationToken::new();
    let (n, c) = (name.clone(), cancel.clone());
    tokio::spawn(async move {
        serve_at(&n, Arc::new(Echo { delay }), c).await.unwrap();
    });
    (name, cancel)
}

async fn ready(name: &str) {
    for _ in 0..100 {
        if request_at(name, &Request::Ping, Duration::from_secs(5))
            .await
            .is_ok()
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the server did not start");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn requests_are_answered() {
    let (name, cancel) = start(Duration::ZERO);
    ready(&name).await;
    let r = request_at(
        &name,
        &Request::Show {
            query: Some("px web".into()),
        },
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert_eq!(
        r,
        Response::Ok {
            message: Some("px web".into())
        }
    );
    cancel.cancel();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn many_clients_at_once() {
    let (name, cancel) = start(Duration::from_millis(30));
    ready(&name).await;
    let mut tasks = Vec::new();
    for _ in 0..20 {
        let n = name.clone();
        tasks.push(tokio::spawn(async move {
            request_at(&n, &Request::Ping, Duration::from_secs(10)).await
        }));
    }
    for t in tasks {
        assert!(matches!(t.await.unwrap().unwrap(), Response::Pong { .. }));
    }
    cancel.cancel();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nobody_serving_means_not_running() {
    let e = request_at(&name(), &Request::Ping, Duration::from_secs(5))
        .await
        .unwrap_err();
    assert!(matches!(e, ClientError::NotRunning), "{e:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_taken_name_is_not_shared() {
    let (name, cancel) = start(Duration::ZERO);
    ready(&name).await;
    // A second server under the same name fails instead of taking part of the requests.
    let second = serve_at(
        &name,
        Arc::new(Echo {
            delay: Duration::ZERO,
        }),
        CancellationToken::new(),
    )
    .await;
    assert!(second.is_err());
    cancel.cancel();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_slow_answer_times_out() {
    let (name, cancel) = start(Duration::from_secs(3));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let e = request_at(&name, &Request::Ping, Duration::from_millis(500))
        .await
        .unwrap_err();
    assert!(matches!(e, ClientError::Timeout), "{e:?}");
    cancel.cancel();
}

/// Sends raw bytes and returns the answer line.
async fn raw(name: &str, bytes: &[u8]) -> String {
    let mut pipe = ClientOptions::new().open(name).unwrap();
    pipe.write_all(bytes).await.unwrap();
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = pipe.read(&mut buf).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if out.ends_with(b"\n") {
            break;
        }
    }
    String::from_utf8(out).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bad_and_oversized_requests_get_an_error() {
    let (name, cancel) = start(Duration::ZERO);
    ready(&name).await;
    let answer = raw(&name, b"{\"type\":\"exec\",\"command\":\"calc\"}\n").await;
    assert!(answer.contains("\"code\":\"bad-request\""), "{answer}");
    let mut big = vec![b'x'; scry_ipc::MAX_REQUEST + 10];
    big.push(b'\n');
    let answer = raw(&name, &big).await;
    assert!(answer.contains("\"code\":\"too-large\""), "{answer}");
    // The server still answers afterwards.
    assert!(
        request_at(&name, &Request::Ping, Duration::from_secs(5))
            .await
            .is_ok()
    );
    cancel.cancel();
}

#[test]
fn the_pipe_name_carries_session_and_user() {
    let name = scry_ipc::pipe_name().unwrap();
    assert!(name.starts_with(r"\\.\pipe\scry-"), "{name}");
    assert!(name.contains("-S-1-5-"), "{name}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_flood_of_silent_clients_does_not_end_the_server() {
    let (name, cancel) = start(Duration::ZERO);
    ready(&name).await;
    // More than the server accepts at once; none of them sends anything.
    let mut silent = Vec::new();
    for _ in 0..40 {
        // Like a client: while every instance is taken, wait a moment and try again.
        for _ in 0..100 {
            match ClientOptions::new().open(&name) {
                Ok(p) => {
                    silent.push(p);
                    break;
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(10)).await,
            }
        }
    }
    assert_eq!(silent.len(), 40, "clients connected");
    // The server still answers, at the latest once the silent ones timed out.
    let r = request_at(&name, &Request::Ping, Duration::from_secs(8)).await;
    assert!(matches!(r, Ok(Response::Pong { .. })), "{r:?}");
    drop(silent);
    assert!(
        request_at(&name, &Request::Ping, Duration::from_secs(5))
            .await
            .is_ok()
    );
    cancel.cancel();
}
