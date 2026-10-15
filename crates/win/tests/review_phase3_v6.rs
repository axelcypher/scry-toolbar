// Reviewer-Tests Phase 3 (Local sources), Versuch 6 (Nachtrag).
//
// Übernommen aus review-tests/phase-3-attempt-6.rs (Abnahme Phase 3, Versuch 6; Bericht:
// docs/reviews/phase-3-attempt-6.md). Geprüfter Stand: `898d2d6`, Änderung `fd6d123`.
//
// Ein eigenes, absichtlich hängendes IPC-Fenster unter einer eigenen Instanz
// (`files.instance` = `scry-review-p3v6`) zeigt, was eine Abfrage an ein hängendes Everything
// kostet. Das echte Everything wird dabei weder gefragt noch verändert: Die Instanz wird
// zuerst gesucht, und das Fenster ist unsichtbar. Der Live-Test am Ende fragt das echte
// Everything nur mit `--ignored`.
//
// Seit P3v6-N1 teilen Senden und Warten eine Frist; die Obergrenzen „Limit + 1 s“ gelten
// weiter (jetzt mit Abstand).

#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use scry_win::everything::{Everything, EverythingError};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassExW, WINDOW_EX_STYLE, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::w;

const INSTANCE: &str = "scry-review-p3v6";

/// Die Tests mit dem Fenster laufen nacheinander (die Instanz ist prozessweit).
static SERIAL: Mutex<()> = Mutex::new(());

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: Standardbehandlung aller Nachrichten.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Ein unsichtbares Fenster mit der Klasse von Everythings IPC-Fenster für [`INSTANCE`], dessen
/// Thread `hang` lang keine Nachrichten bearbeitet (wie ein hängendes Everything), danach
/// aufräumt.
fn hung_everything(hang: Duration) -> JoinHandle<()> {
    let (ready_tx, ready_rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        // SAFETY: Klasse mit statischer Fensterprozedur registrieren und ein unsichtbares
        // Fenster dieses Threads anlegen; es wird unten auf demselben Thread zerstört.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None).unwrap();
            let class = w!("EVERYTHING_TASKBAR_NOTIFICATION_(scry-review-p3v6)");
            let wc = WNDCLASSEXW {
                cbSize: u32::try_from(std::mem::size_of::<WNDCLASSEXW>()).unwrap(),
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            };
            let _ = RegisterClassExW(&raw const wc);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Everything (Reviewer, hängt)"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .unwrap()
        };
        ready_tx.send(()).unwrap();
        std::thread::sleep(hang);
        // SAFETY: liegengebliebene Nachrichten dieses Threads abarbeiten, dann das eigene
        // Fenster zerstören.
        unsafe {
            let until = Instant::now() + Duration::from_millis(300);
            let mut msg = MSG::default();
            while Instant::now() < until {
                while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&raw const msg);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = DestroyWindow(hwnd);
        }
    });
    ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    handle
}

/// Ohne `SMTO_ABORTIFHUNG` kostet eine Abfrage an ein hängendes Everything ihr Zeitlimit, aber
/// nicht mehr als das Limit plus die Sekunde Spielraum von `query`. Gemessen, nachdem Windows
/// das Fenster für hängend hält (über 5 s ohne Nachrichtenbearbeitung): Mit dem früheren
/// Flag wäre die Abfrage hier sofort gescheitert.
#[test]
fn a_hung_everything_costs_one_time_limit_per_query() {
    let _serial = SERIAL.lock();
    scry_win::everything::set_instance(Some(INSTANCE));
    let fake = hung_everything(Duration::from_secs(9));
    std::thread::sleep(Duration::from_millis(5500));
    let client = Everything::start().unwrap();
    let limit = Duration::from_secs(1);
    for _ in 0..2 {
        let started = Instant::now();
        let result = client.query("explorer", 5, limit);
        let took = started.elapsed();
        assert_eq!(result, Err(EverythingError::Timeout));
        assert!(
            took >= Duration::from_millis(900),
            "{took:?}: das Zeitlimit wird abgewartet"
        );
        assert!(
            took <= limit + Duration::from_millis(1500),
            "{took:?}: höchstens Limit + 1 s"
        );
    }
    fake.join().unwrap();
    scry_win::everything::set_instance(None);
}

/// Tippen gegen ein hängendes Everything: zehn Abfragen im Abstand von 150 ms (wie die
/// Eingabe), jede mit 1 s Limit. Jede kommt nach höchstens Limit + 1 s zurück, und die
/// Warteschlange wächst nicht: Eine Abfrage, deren Aufrufer schon aufgegeben hat, wird nicht
/// mehr gesendet. Die Abfrage danach kostet wieder nur ihr eigenes Limit.
#[test]
fn queries_behind_a_hung_everything_do_not_pile_up() {
    let _serial = SERIAL.lock();
    scry_win::everything::set_instance(Some(INSTANCE));
    let fake = hung_everything(Duration::from_secs(14));
    let client = std::sync::Arc::new(Everything::start().unwrap());
    let limit = Duration::from_secs(1);
    let started = Instant::now();
    let mut typing = Vec::new();
    for i in 0..10 {
        let client = client.clone();
        typing.push(std::thread::spawn(move || {
            let t = Instant::now();
            let r = client.query(&format!("explorer{i}"), 5, limit);
            (r, t.elapsed())
        }));
        std::thread::sleep(Duration::from_millis(150));
    }
    for t in typing {
        let (r, took) = t.join().unwrap();
        assert_eq!(r, Err(EverythingError::Timeout));
        assert!(
            took <= limit + Duration::from_millis(1500),
            "{took:?} für eine Abfrage beim Tippen"
        );
    }
    let burst = started.elapsed();
    assert!(
        burst < Duration::from_secs(6),
        "{burst:?} für zehn Abfragen"
    );
    let t = Instant::now();
    assert_eq!(
        client.query("explorer", 5, limit),
        Err(EverythingError::Timeout)
    );
    assert!(
        t.elapsed() <= limit + Duration::from_millis(1500),
        "{:?} für die Abfrage danach",
        t.elapsed()
    );
    fake.join().unwrap();
    scry_win::everything::set_instance(None);
}

/// Gegen das echte, laufende Everything mit großzügigem Limit: Es antwortet, auch wenn es
/// gerade viele Dateiänderungen einarbeitet. Gibt die Antwortzeit aus.
#[test]
#[ignore = "braucht ein laufendes Everything"]
fn live_everything_answers_with_a_generous_limit() {
    let _serial = SERIAL.lock();
    scry_win::everything::set_instance(None);
    assert!(scry_win::everything::is_running(), "kein Everything");
    let client = Everything::start().unwrap();
    for limit in [2u64, 10, 30] {
        let t = Instant::now();
        let r = client.query("ext:exe explorer", 5, Duration::from_secs(limit));
        println!(
            "Limit {limit} s: {:?} nach {:?}",
            r.as_ref().map(Vec::len),
            t.elapsed()
        );
        if let Ok(found) = r {
            assert!(!found.is_empty());
            return;
        }
    }
    panic!("Everything hat auch mit 30 s nicht geantwortet");
}
