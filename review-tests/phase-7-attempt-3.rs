//! Reviewer-Tests zu Phase 7, Versuch 3 (Nachtrag zu `fbba107`).
//!
//! Gehört nach `crates/ipc/tests/review_phase7_v3.rs` (nur die Abhängigkeiten von `scry-ipc`,
//! dazu `windows` aus dessen Zielabhängigkeiten). Jeder Test benutzt einen eigenen Pipe-Namen
//! `scry-review7c-…`, nie die Pipe einer laufenden Scry-Instanz. Geprüfter Stand: `21186dd`.
//!
//! Tests mit dem Präfix `befund_` belegen einen offenen Befund und schlagen auf dem geprüften
//! Stand erwartungsgemäß fehl. Die übrigen sichern die Frist je Verbindung ab und zeigen den
//! Mechanismus hinter dem `befund_`-Test.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::os::windows::io::AsRawHandle;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use scry_ipc::{ClientError, Handler, Request, Response, request_at, serve_at, write_frame};
use tokio::net::windows::named_pipe::ServerOptions;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::TOKEN_QUERY;
use windows::Win32::System::Pipes::GetNamedPipeClientProcessId;
use windows::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

static N: AtomicUsize = AtomicUsize::new(0);

fn name() -> String {
    format!(
        r"\\.\pipe\scry-review7c-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    )
}

struct Pong;

#[async_trait::async_trait]
impl Handler for Pong {
    async fn handle(&self, _request: Request) -> Response {
        Response::Pong {
            version: "review".into(),
            protocol: scry_ipc::PROTOCOL_VERSION,
        }
    }
}

struct Server {
    name: String,
    cancel: CancellationToken,
    task: JoinHandle<io::Result<()>>,
}

async fn start() -> Server {
    let name = name();
    let cancel = CancellationToken::new();
    let (n, c) = (name.clone(), cancel.clone());
    let task = tokio::spawn(async move { serve_at(&n, Arc::new(Pong), c).await });
    for _ in 0..100 {
        if request_at(&name, &Request::Ping, Duration::from_secs(5))
            .await
            .is_ok()
        {
            return Server { name, cancel, task };
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("der Server startet nicht");
}

/// Öffnet die Pipe synchron wie ein beliebiger Prozess desselben Nutzers.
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

/// Liest bis zum Zeilenende oder bis der Server schließt.
fn read_line(f: &mut File) -> io::Result<Vec<u8>> {
    use std::io::Read as _;
    let mut out = Vec::new();
    let mut buf = [0u8; 512];
    loop {
        match f.read(&mut buf) {
            Ok(0) => return Ok(out),
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                if out.contains(&b'\n') {
                    return Ok(out);
                }
            }
            Err(e) if out.is_empty() => return Err(e),
            Err(_) => return Ok(out),
        }
    }
}

// --- Frist je Verbindung (P7v2-N1) -------------------------------------------------------------

/// Die Frist beginnt mit dem Verbinden, nicht mit dem Platz: Ein Client, der nach 4 s sendet,
/// bekommt noch eine Antwort; einer, der erst nach 6 s sendet, nicht mehr, und der Server schließt
/// ihn etwa 5 s nach dem Verbinden (bestanden).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn die_frist_gilt_ab_dem_verbinden() {
    let server = start().await;
    let n = server.name.clone();
    let (late, too_late) = tokio::task::spawn_blocking(move || {
        let run = |wait: Duration| {
            let mut f = open_raw(&n, Duration::from_secs(2)).unwrap();
            let t0 = Instant::now();
            std::thread::sleep(wait);
            let wrote = f.write_all(b"{\"type\":\"ping\"}\n");
            let line = read_line(&mut f);
            (
                wrote.is_ok(),
                line.map(|l| String::from_utf8_lossy(&l).into_owned()),
                t0.elapsed(),
            )
        };
        (run(Duration::from_secs(4)), run(Duration::from_secs(6)))
    })
    .await
    .unwrap();
    server.cancel.cancel();
    eprintln!("nach 4 s: {late:?}; nach 6 s: {too_late:?}");
    assert!(late.0, "Schreiben nach 4 s");
    assert!(
        late.1.as_deref().is_ok_and(|l| l.contains("pong")),
        "nach 4 s gesendet: {late:?}"
    );
    assert!(
        !too_late.1.as_deref().is_ok_and(|l| l.contains("pong")),
        "nach 6 s gesendet und trotzdem beantwortet: {too_late:?}"
    );
}

/// Wie `scryctl` (5 s Frist): 32 stumme Verbindungen kurz vor dem Aufruf. Der Aufruf bekommt
/// innerhalb seiner Frist eine Antwort (bestanden), aber knapp: gemessen 4.91–4.94 s. Die stummen
/// Verbindungen belegen ihren Platz so lange, wie `scryctl` wartet (`REQUEST_TIMEOUT` = 5 s =
/// Frist von `scryctl`); der Rest ist nur die Zeit, die das Öffnen der Flut brauchte (Rest von
/// P7v2-N1, siehe P7v3-N2).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scryctl_kommt_nach_einer_stummen_flut_knapp_innerhalb_seiner_frist_durch() {
    let server = start().await;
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
    let r = request_at(&server.name, &Request::Ping, Duration::from_secs(5)).await;
    let took = t0.elapsed();
    eprintln!("{opened} stumme Verbindungen, Ergebnis nach {took:?}: {r:?}");
    drop(held);
    server.cancel.cancel();
    assert_eq!(opened, 32);
    assert!(
        matches!(r, Ok(Response::Pong { .. })),
        "scryctl (5 s) nach {opened} stummen Verbindungen: {r:?} nach {took:?}"
    );
}

// --- Abweisung mit Fehler (P7v2-M1) ------------------------------------------------------------

/// Bildet den Weg aus `pipe.rs` nach, den `serve_at` bei einem abgewiesenen Client geht (der
/// echte Weg ist in einem Test nicht erreichbar: Nur ein anderer Nutzer oder ein Prozess unter
/// mittlerer Integrität wird abgewiesen, und beide kommen an DACL und Label nicht vorbei):
/// verbinden, nächste Instanz anlegen, den Client wie `verify_client` prüfen (Prozess-ID, Prozess,
/// Token), `Response::error("refused", …)` schreiben und sofort schließen.
async fn refusing_server(name: String, cancel: CancellationToken) -> io::Result<()> {
    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .in_buffer_size(16 * 1024)
        .out_buffer_size(64 * 1024)
        .create(&name)?;
    loop {
        let connected = tokio::select! {
            () = cancel.cancelled() => return Ok(()),
            c = server.connect() => c,
        };
        let next = ServerOptions::new()
            .reject_remote_clients(true)
            .in_buffer_size(16 * 1024)
            .out_buffer_size(64 * 1024)
            .create(&name)?;
        let mut client = std::mem::replace(&mut server, next);
        if connected.is_err() {
            continue;
        }
        tokio::spawn(async move {
            like_verify_client(HANDLE(client.as_raw_handle()));
            let _ = write_frame(
                &mut client,
                &Response::error("refused", "client 1234 runs as another user"),
            )
            .await;
            // `return` in `serve_at`: der Client wird hier geschlossen.
        });
    }
}

/// Dieselben Aufrufe wie `security::verify_client` (die Dauer zählt für das Rennen).
fn like_verify_client(pipe: HANDLE) {
    let mut pid = 0u32;
    // SAFETY: `pipe` ist ein gültiger, verbundener Server-Handle; `pid` ein gültiger Zeiger.
    let _ = unsafe { GetNamedPipeClientProcessId(pipe, &raw mut pid) };
    // SAFETY: einfacher Aufruf; der Handle wird unten geschlossen.
    if let Ok(process) = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        let mut token = HANDLE::default();
        // SAFETY: `process` ist gültig, `token` ein gültiger Zeiger; beide werden geschlossen.
        unsafe {
            if OpenProcessToken(process, TOKEN_QUERY, &raw mut token).is_ok() {
                let _ = CloseHandle(token);
            }
            let _ = CloseHandle(process);
        }
    }
}

/// Erwartet (Zusage von `fbba107`, CHANGELOG „a refused client gets an error instead of a silent
/// close“): `request_at` bekommt die Abweisung als `Response::Error` mit `refused`, sofort.
/// Ist: Der Server schreibt und schließt, ohne die Anfrage zu lesen oder auf den Client zu
/// warten. Schließt er, bevor der Client seine Anfrage geschrieben hat, scheitert das Schreiben
/// des Clients (`ERROR_NO_DATA`, `BrokenPipe`); der Client nimmt das für „kein Platz“, versucht es
/// wieder und meldet nach seiner Frist `Timeout` – genau der stumme Fall, den `fbba107` beheben
/// wollte. `answer` wartet aus diesem Grund nach der Antwort auf den Client.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn befund_ein_abgewiesener_client_bekommt_die_abweisung_zu_sehen() {
    let name = name();
    let cancel = CancellationToken::new();
    let task = tokio::spawn(refusing_server(name.clone(), cancel.clone()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut outcomes = Vec::new();
    for _ in 0..20 {
        let t0 = Instant::now();
        let r = request_at(&name, &Request::Ping, Duration::from_secs(1)).await;
        outcomes.push((r, t0.elapsed()));
    }
    cancel.cancel();
    let _ = task.await;
    let refused = outcomes
        .iter()
        .filter(|(r, _)| matches!(r, Ok(Response::Error { code, .. }) if code == "refused"))
        .count();
    let timeouts = outcomes
        .iter()
        .filter(|(r, _)| matches!(r, Err(ClientError::Timeout)))
        .count();
    eprintln!(
        "20 Aufrufe: {refused} mit `refused`, {timeouts} mit Timeout; {:?}",
        outcomes.iter().map(|(_, t)| *t).collect::<Vec<_>>()
    );
    assert_eq!(
        refused, 20,
        "nur {refused} von 20 Aufrufen sahen die Abweisung, {timeouts} endeten mit Timeout"
    );
}

/// Der Mechanismus dazu, ohne Rennen: Der Server schreibt die Abweisung und schließt; der Client
/// schreibt seine Anfrage erst danach. Gemessen wird, ob das Schreiben scheitert und ob die
/// Abweisung trotzdem noch lesbar ist (gibt nur aus, prüft nichts Festes außer dem Ablauf).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nach_dem_schliessen_des_servers_scheitert_das_schreiben_des_clients() {
    let name = name();
    let cancel = CancellationToken::new();
    let task = tokio::spawn(refusing_server(name.clone(), cancel.clone()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let n = name.clone();
    let (wrote, read) = tokio::task::spawn_blocking(move || {
        let mut f = open_raw(&n, Duration::from_secs(2)).unwrap();
        // Der Server hat längst geschrieben und geschlossen.
        std::thread::sleep(Duration::from_millis(300));
        let wrote = f.write_all(b"{\"type\":\"ping\"}\n");
        let read = read_line(&mut f).map(|l| String::from_utf8_lossy(&l).into_owned());
        (wrote, read)
    })
    .await
    .unwrap();
    cancel.cancel();
    let _ = task.await;
    eprintln!("Schreiben nach dem Schließen: {wrote:?}; Lesen: {read:?}");
    // Der Client in `pipe.rs` liest nach einem gescheiterten Schreiben nicht mehr (Attempt::Closed).
    assert!(
        wrote.is_err() || read.as_deref().is_ok_and(|l| l.contains("refused")),
        "weder Fehler beim Schreiben noch lesbare Abweisung: {wrote:?} {read:?}"
    );
}

/// Ein gewöhnlicher Client desselben Nutzers wird nach `fbba107` weiter bedient, und
/// `serve_at` läuft nach Abweisungen und Fehlern weiter (bestanden; Gegenprobe zum
/// geänderten `verify_client`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ein_gewoehnlicher_client_wird_weiter_bedient() {
    let server = start().await;
    for _ in 0..5 {
        let r = request_at(&server.name, &Request::Ping, Duration::from_secs(5)).await;
        assert!(matches!(r, Ok(Response::Pong { .. })), "{r:?}");
    }
    assert!(!server.task.is_finished());
    server.cancel.cancel();
}
