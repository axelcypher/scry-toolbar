//! Reviewer-Tests zu Phase 7, Versuch 1 (Status-IPC, Release).
//!
//! Gehört nach `crates/ipc/tests/review_phase7_v1.rs` (Integrationstest von `scry-ipc`; nutzt
//! nur dessen Abhängigkeiten `tokio`, `tokio-util`, `async-trait` und `windows`). Jeder Test
//! benutzt einen eigenen Pipe-Namen, nie die Pipe einer laufenden Scry-Instanz.
//!
//! Tests mit dem Präfix `befund_` beschreiben das erwartete Verhalten und scheitern auf dem
//! geprüften Stand `cc65b9f`:
//!
//! * `befund_neun_stumme_verbindungen_beenden_den_server` und
//!   `befund_zwoelf_langsame_anfragen_werden_alle_beantwortet` belegen P7-H1: Bei neun
//!   gleichzeitigen Verbindungen scheitert das Anlegen der zehnten Instanz (`max_instances` = 9),
//!   `serve_at` endet mit dem Fehler und die Pipe ist bis zum Neustart von Scry weg.
//! * `befund_niedrige_integritaet_oeffnet_die_pipe_nicht_lesend` und
//!   `befund_niedrige_integritaet_kann_den_server_nicht_beenden` belegen P7-M1: Das Label
//!   `NW` (no-write-up) sperrt nur Schreibzugriffe; ein Prozess niedriger Integrität öffnet die
//!   Pipe lesend und belegt damit Instanzen.
//!
//! Die übrigen Tests bestehen und sichern Verhalten ab, das in Ordnung ist.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::{File, OpenOptions};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use scry_ipc::{ClientError, Handler, Request, Response, request_at, serve_at};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

static N: AtomicUsize = AtomicUsize::new(0);

fn name() -> String {
    format!(
        r"\\.\pipe\scry-review7-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    )
}

struct Pong {
    delay: Duration,
}

#[async_trait::async_trait]
impl Handler for Pong {
    async fn handle(&self, _request: Request) -> Response {
        tokio::time::sleep(self.delay).await;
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

async fn start(delay: Duration) -> Server {
    let name = name();
    let cancel = CancellationToken::new();
    let (n, c) = (name.clone(), cancel.clone());
    let task = tokio::spawn(async move { serve_at(&n, Arc::new(Pong { delay }), c).await });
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

/// Öffnet die Pipe synchron (wie ein beliebiger Prozess es könnte); wartet bei `ERROR_PIPE_BUSY`.
fn open_raw(name: &str, write: bool) -> io::Result<File> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match OpenOptions::new().read(true).write(write).open(name) {
            Err(e) if e.raw_os_error() == Some(231) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            other => return other,
        }
    }
}

/// Neun Clients verbinden sich und schweigen (wie ein hängendes Skript oder ein Angreifer).
/// Erwartet: Der Server läuft weiter und beantwortet danach wieder Anfragen. Ist: Beim neunten
/// Client scheitert `create` der nächsten Instanz mit `ERROR_PIPE_BUSY`, `serve_at` endet.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn befund_neun_stumme_verbindungen_beenden_den_server() {
    let server = start(Duration::ZERO).await;
    let n = server.name.clone();
    let clients = tokio::task::spawn_blocking(move || {
        (0..9)
            .map(|_| open_raw(&n, true))
            .collect::<Vec<io::Result<File>>>()
    })
    .await
    .unwrap();
    let opened = clients.iter().filter(|c| c.is_ok()).count();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let ended = server.task.is_finished();
    drop(clients);
    // Nach dem Schließen muss die Pipe wieder antworten.
    let mut answered = false;
    for _ in 0..40 {
        if request_at(&server.name, &Request::Ping, Duration::from_millis(500))
            .await
            .is_ok()
        {
            answered = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    server.cancel.cancel();
    assert_eq!(opened, 9, "neun Clients sollten die Pipe öffnen können");
    assert!(
        !ended,
        "serve_at endete nach {opened} stummen Verbindungen: {:?}",
        server.task.await.ok()
    );
    assert!(answered, "nach dem Schließen antwortet die Pipe nicht mehr");
}

/// Zwölf gleichzeitige Anfragen an einen Handler, der 2 s braucht (etwa ein `reload`, der eine
/// große Datei liest, oder ein `show`, während der Hauptfaden beschäftigt ist).
/// Erwartet: Alle bekommen eine Antwort (die Doku sagt: mehr als 8 warten auf einen Platz).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn befund_zwoelf_langsame_anfragen_werden_alle_beantwortet() {
    let server = start(Duration::from_secs(2)).await;
    let mut tasks = Vec::new();
    for _ in 0..12 {
        let n = server.name.clone();
        tasks.push(tokio::spawn(async move {
            request_at(&n, &Request::Ping, Duration::from_secs(10)).await
        }));
    }
    let mut failed = Vec::new();
    for t in tasks {
        match t.await.unwrap() {
            Ok(Response::Pong { .. }) => {}
            other => failed.push(format!("{other:?}")),
        }
    }
    let ended = server.task.is_finished();
    server.cancel.cancel();
    assert!(
        failed.is_empty() && !ended,
        "{} von 12 Anfragen ohne Antwort ({failed:?}), Server beendet: {ended}",
        failed.len()
    );
}

/// Ein Client, der sich verbindet und sofort wieder trennt, beendet den Server nicht.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ein_sofort_getrennter_client_stoert_nicht() {
    let server = start(Duration::ZERO).await;
    let n = server.name.clone();
    tokio::task::spawn_blocking(move || {
        for _ in 0..5 {
            drop(open_raw(&n, true).unwrap());
        }
    })
    .await
    .unwrap();
    let r = request_at(&server.name, &Request::Ping, Duration::from_secs(5)).await;
    server.cancel.cancel();
    assert!(matches!(r, Ok(Response::Pong { .. })), "{r:?}");
}

/// Eine Anfrage, die nie mit einem Zeilenende abgeschlossen wird, hält den Server nicht auf:
/// Nach 5 s ist der Platz wieder frei, andere Anfragen laufen in der Zwischenzeit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn eine_halbe_anfrage_blockiert_andere_nicht() {
    use std::io::Write;
    let server = start(Duration::ZERO).await;
    let n = server.name.clone();
    let half = tokio::task::spawn_blocking(move || {
        let mut f = open_raw(&n, true).unwrap();
        f.write_all(b"{\"type\":\"pi").unwrap();
        f
    })
    .await
    .unwrap();
    let r = request_at(&server.name, &Request::Ping, Duration::from_secs(5)).await;
    drop(half);
    server.cancel.cancel();
    assert!(matches!(r, Ok(Response::Pong { .. })), "{r:?}");
}

/// Der Client hält seine Frist auch dann ein, wenn alle Instanzen belegt sind
/// (`ERROR_PIPE_BUSY`-Schleife).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn die_frist_des_clients_gilt_auch_bei_belegter_pipe() {
    let server = start(Duration::from_secs(4)).await;
    // Sechs langsame Anfragen belegen Plätze; eine weitere mit kurzer Frist endet pünktlich.
    let mut slow = Vec::new();
    for _ in 0..6 {
        let n = server.name.clone();
        slow.push(tokio::spawn(async move {
            request_at(&n, &Request::Ping, Duration::from_secs(10)).await
        }));
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let t0 = Instant::now();
    let r = request_at(&server.name, &Request::Ping, Duration::from_millis(400)).await;
    let took = t0.elapsed();
    server.cancel.cancel();
    for s in slow {
        s.abort();
    }
    assert!(matches!(r, Err(ClientError::Timeout)), "{r:?}");
    assert!(took < Duration::from_secs(2), "{took:?}");
}

/// Hilfsfunktionen: ein Faden mit einem Token niedriger Integrität (wie ein Sandbox-Prozess
/// desselben Nutzers, etwa ein Programm mit `icacls /setintegritylevel low`).
mod low {
    use std::ffi::c_void;

    use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows::Win32::Security::{
        DuplicateTokenEx, ImpersonateLoggedOnUser, PSID, RevertToSelf, SID_AND_ATTRIBUTES,
        SecurityImpersonation, SetTokenInformation, TOKEN_ALL_ACCESS, TOKEN_DUPLICATE,
        TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenImpersonation, TokenIntegrityLevel,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::w;

    /// `SE_GROUP_INTEGRITY`.
    const SE_GROUP_INTEGRITY: u32 = 0x20;

    /// Führt `f` auf dem aktuellen Faden mit einem Token niedriger Integrität aus.
    pub fn run<T>(f: impl FnOnce() -> T) -> T {
        let mut process_token = HANDLE::default();
        let mut low = HANDLE::default();
        let mut sid = PSID::default();
        // SAFETY: Testcode; alle Zeiger sind gültige Ausgabezeiger, Handles und SID werden
        // unten genau einmal freigegeben, die Impersonation wird mit RevertToSelf beendet.
        unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_DUPLICATE | TOKEN_QUERY,
                &raw mut process_token,
            )
            .unwrap();
            DuplicateTokenEx(
                process_token,
                TOKEN_ALL_ACCESS,
                None,
                SecurityImpersonation,
                TokenImpersonation,
                &raw mut low,
            )
            .unwrap();
            ConvertStringSidToSidW(w!("S-1-16-4096"), &raw mut sid).unwrap();
            let label = TOKEN_MANDATORY_LABEL {
                Label: SID_AND_ATTRIBUTES {
                    Sid: sid,
                    Attributes: SE_GROUP_INTEGRITY,
                },
            };
            SetTokenInformation(
                low,
                TokenIntegrityLevel,
                (&raw const label).cast::<c_void>(),
                u32::try_from(std::mem::size_of::<TOKEN_MANDATORY_LABEL>()).unwrap(),
            )
            .unwrap();
            ImpersonateLoggedOnUser(low).unwrap();
        }
        let result = f();
        // SAFETY: siehe oben.
        unsafe {
            RevertToSelf().unwrap();
            let _ = CloseHandle(low);
            let _ = CloseHandle(process_token);
            LocalFree(Some(HLOCAL(sid.0)));
        }
        result
    }
}

/// Gegenprobe: Schreibend kommt ein Prozess niedriger Integrität nicht an die Pipe (das Label
/// `NW` wirkt), kann also keine Anfrage senden.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn niedrige_integritaet_kann_nicht_schreiben() {
    let server = start(Duration::ZERO).await;
    let n = server.name.clone();
    let opened = tokio::task::spawn_blocking(move || low::run(|| open_raw(&n, true).is_ok()))
        .await
        .unwrap();
    server.cancel.cancel();
    assert!(!opened, "ein Faden niedriger Integrität öffnet die Pipe schreibend");
}

/// Erwartet (SECURITY.md: „a medium integrity label keeps sandboxed processes out“): Ein
/// Prozess niedriger Integrität öffnet die Pipe gar nicht. Ist: lesend geht es.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn befund_niedrige_integritaet_oeffnet_die_pipe_nicht_lesend() {
    let server = start(Duration::ZERO).await;
    let n = server.name.clone();
    let opened = tokio::task::spawn_blocking(move || {
        low::run(|| OpenOptions::new().read(true).open(&n).map(drop))
    })
    .await
    .unwrap();
    server.cancel.cancel();
    assert!(
        opened.is_err(),
        "ein Faden niedriger Integrität öffnet die Pipe lesend"
    );
}

/// Erwartet: Ein Sandbox-Prozess kann Scrys Pipe nicht stilllegen. Ist: Neun lesende Handles
/// eines Fadens niedriger Integrität beenden `serve_at` (mit P7-H1) oder belegen alle Plätze.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn befund_niedrige_integritaet_kann_den_server_nicht_beenden() {
    let server = start(Duration::ZERO).await;
    let n = server.name.clone();
    let handles = tokio::task::spawn_blocking(move || {
        low::run(|| {
            (0..9)
                .filter_map(|_| open_raw(&n, false).ok())
                .collect::<Vec<File>>()
        })
    })
    .await
    .unwrap();
    let held = handles.len();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let ended = server.task.is_finished();
    let r = request_at(&server.name, &Request::Ping, Duration::from_secs(2)).await;
    drop(handles);
    server.cancel.cancel();
    assert!(
        held == 0 || (!ended && r.is_ok()),
        "{held} lesende Handles niedriger Integrität: Server beendet {ended}, Ping {r:?}"
    );
}
