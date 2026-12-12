//! Reviewer-Tests zu Phase 7, Versuch 2 (Status-IPC).
//!
//! Übernommen aus `review-tests/phase-7-attempt-2.rs` (Abnahme Phase 7, Versuch 2; Bericht:
//! `docs/reviews/phase-7-attempt-2.md`). Der Test, der P7v2-N1 belegte (eine stumme Verbindung
//! hielt ihren Platz bis zu 10 s; vorher mit dem Präfix `befund_`), besteht nach der Behebung und
//! trägt das Präfix nicht mehr. Jeder Test benutzt einen eigenen Pipe-Namen.
//! Geprüfter Stand: `0a15ab5`.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::{File, OpenOptions};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use scry_ipc::{ClientError, Handler, Request, Response, request_at, serve_at};
use tokio::net::windows::named_pipe::ServerOptions;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

static N: AtomicUsize = AtomicUsize::new(0);

fn name() -> String {
    format!(
        r"\\.\pipe\scry-review7b-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    )
}

/// Zählt jede bearbeitete Anfrage und braucht `delay` dafür.
struct Counting {
    delay: Duration,
    calls: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl Handler for Counting {
    async fn handle(&self, request: Request) -> Response {
        self.calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.delay).await;
        match request {
            Request::Show { .. } => Response::Ok { message: None },
            _ => Response::Pong {
                version: "review".into(),
                protocol: scry_ipc::PROTOCOL_VERSION,
                build: None,
            },
        }
    }
}

struct Server {
    name: String,
    cancel: CancellationToken,
    task: JoinHandle<io::Result<()>>,
    calls: Arc<AtomicUsize>,
}

async fn start(delay: Duration) -> Server {
    let name = name();
    let cancel = CancellationToken::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let handler = Arc::new(Counting {
        delay,
        calls: calls.clone(),
    });
    let (n, c) = (name.clone(), cancel.clone());
    let task = tokio::spawn(async move { serve_at(&n, handler, c).await });
    for _ in 0..100 {
        if request_at(&name, &Request::Ping, Duration::from_secs(5))
            .await
            .is_ok()
        {
            calls.store(0, Ordering::SeqCst);
            return Server {
                name,
                cancel,
                task,
                calls,
            };
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("der Server startet nicht");
}

/// Öffnet die Pipe synchron wie ein beliebiger Prozess; `None`, solange alle Instanzen belegt sind.
fn open_raw(name: &str, wait: Duration) -> Option<File> {
    let deadline = Instant::now() + wait;
    loop {
        match OpenOptions::new().read(true).write(true).open(name) {
            Ok(f) => return Some(f),
            Err(e) if e.raw_os_error() == Some(231) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    }
}

/// Ein Prozess desselben Nutzers öffnet so viele Verbindungen, wie die Pipe hergibt, und schließt
/// keine davon (auch nicht die, die der Server über `MAX_OPEN` hinaus sofort schließt).
/// Erwartet: Der Server hält durch; spätestens wenn die angenommenen Verbindungen nach 5 s
/// ablaufen, beantwortet er wieder Anfragen, und `serve_at` endet nicht.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gehaltene_verbindungen_ueber_der_grenze_legen_den_server_nicht_still() {
    let server = start(Duration::ZERO).await;
    let n = server.name.clone();
    let held = tokio::task::spawn_blocking(move || {
        let mut held = Vec::new();
        // Bis zu 200 Versuche; ist eine Sekunde lang keine Instanz frei, ist Schluss.
        while held.len() < 200 {
            match open_raw(&n, Duration::from_secs(1)) {
                Some(f) => held.push(f),
                None => break,
            }
        }
        held
    })
    .await
    .unwrap();
    let opened = held.len();
    let t0 = Instant::now();
    let r = request_at(&server.name, &Request::Ping, Duration::from_secs(15)).await;
    let took = t0.elapsed();
    let ended = server.task.is_finished();
    eprintln!("{opened} gehaltene Verbindungen, Antwort nach {took:?}");
    drop(held);
    server.cancel.cancel();
    assert!(
        matches!(r, Ok(Response::Pong { .. })),
        "nach {opened} gehaltenen Verbindungen: {r:?} nach {took:?}"
    );
    assert!(!ended, "serve_at endete");
    assert!(
        took < Duration::from_secs(12),
        "{opened} gehaltene Verbindungen: Antwort erst nach {took:?}"
    );
}

/// 32 stumme Verbindungen (genau `MAX_OPEN`): 8 bekommen einen Platz, 24 warten darauf. Erwartet:
/// Eine stumme Verbindung belegt den Server höchstens etwa 5 s ab dem Verbinden (eine Frist je
/// Verbindung), dann kommt ein gewöhnlicher Client wieder durch. Ist: Die Frist für die Anfrage
/// beginnt erst mit dem Platz; Wartende, die den Platz kurz vor Ablauf bekommen, halten ihn
/// weitere 5 s. Ein Client wartet so rund 8–10 s, länger als `scryctl` (5 s).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn eine_stumme_verbindung_belegt_den_server_hoechstens_fuenf_sekunden() {
    let server = start(Duration::ZERO).await;
    let n = server.name.clone();
    let held = tokio::task::spawn_blocking(move || {
        (0..32)
            .filter_map(|_| open_raw(&n, Duration::from_secs(2)))
            .collect::<Vec<File>>()
    })
    .await
    .unwrap();
    let opened = held.len();
    let t0 = Instant::now();
    let r = request_at(&server.name, &Request::Ping, Duration::from_secs(15)).await;
    let took = t0.elapsed();
    eprintln!("{opened} stumme Verbindungen, Antwort nach {took:?}");
    drop(held);
    server.cancel.cancel();
    assert_eq!(opened, 32);
    assert!(matches!(r, Ok(Response::Pong { .. })), "{r:?}");
    assert!(
        took < Duration::from_millis(6500),
        "nach {opened} stummen Verbindungen antwortet der Server erst nach {took:?}"
    );
}

/// Der Client wiederholt eine Anfrage nur, wenn der Server sie nicht bearbeitet hat: 30
/// gleichzeitige `show` an einen Handler mit 1 s (8 gleichzeitig, der Rest wartet oder wird
/// geschlossen und versucht es erneut). Erwartet: alle beantwortet, jede genau einmal bearbeitet.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wiederholungen_fuehren_keine_anfrage_doppelt_aus() {
    let server = start(Duration::from_secs(1)).await;
    let mut tasks = Vec::new();
    for i in 0..30 {
        let n = server.name.clone();
        tasks.push(tokio::spawn(async move {
            request_at(
                &n,
                &Request::Show {
                    query: Some(format!("q{i}")),
                },
                Duration::from_secs(20),
            )
            .await
        }));
    }
    let mut answered = 0;
    let mut failed = Vec::new();
    for t in tasks {
        match t.await.unwrap() {
            Ok(Response::Ok { .. }) => answered += 1,
            other => failed.push(format!("{other:?}")),
        }
    }
    let calls = server.calls.load(Ordering::SeqCst);
    server.cancel.cancel();
    assert_eq!(
        calls, answered,
        "bearbeitet {calls}, beantwortet {answered}"
    );
    assert!(failed.is_empty(), "ohne Antwort: {failed:?}");
}

/// Ein Server, der jede Verbindung sofort schließt (wie Scry bei einem abgelehnten Client):
/// Der Client hält seine Frist und dreht sich nicht im Kreis (etwa 50 ms je Versuch).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn die_wiederholung_haelt_die_frist_und_dreht_nicht_durch() {
    let name = name();
    let accepted = Arc::new(AtomicUsize::new(0));
    let (n, a) = (name.clone(), accepted.clone());
    let closer = tokio::spawn(async move {
        let mut server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&n)
            .unwrap();
        loop {
            server.connect().await.unwrap();
            a.fetch_add(1, Ordering::SeqCst);
            server = ServerOptions::new().create(&n).unwrap();
        }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let t0 = Instant::now();
    let r = request_at(&name, &Request::Ping, Duration::from_secs(1)).await;
    let took = t0.elapsed();
    closer.abort();
    let attempts = accepted.load(Ordering::SeqCst);
    eprintln!("{attempts} Verbindungen in {took:?}");
    assert!(matches!(r, Err(ClientError::Timeout)), "{r:?}");
    assert!(took < Duration::from_millis(1500), "{took:?}");
    assert!(
        (2..=40).contains(&attempts),
        "{attempts} Verbindungen in 1 s"
    );
}

/// Eine zu große Anfrage über den regulären Client (etwa `scryctl show` mit einer sehr langen
/// Abfrage). Erwartet: die Antwort `too-large`, wie mit einem rohen Client
/// (`crates/ipc/tests/pipe.rs`), nicht `Timeout` durch die neue Wiederholung im Client.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn eine_zu_grosse_anfrage_ergibt_too_large() {
    let server = start(Duration::ZERO).await;
    let query = "x".repeat(200 * 1024);
    let t0 = Instant::now();
    let r = request_at(
        &server.name,
        &Request::Show { query: Some(query) },
        Duration::from_secs(3),
    )
    .await;
    let took = t0.elapsed();
    let calls = server.calls.load(Ordering::SeqCst);
    eprintln!("{r:?} nach {took:?}");
    server.cancel.cancel();
    assert_eq!(calls, 0, "die zu große Anfrage wurde bearbeitet");
    assert!(
        matches!(&r, Ok(Response::Error { code, .. }) if code == "too-large"),
        "{r:?} nach {took:?}"
    );
}
