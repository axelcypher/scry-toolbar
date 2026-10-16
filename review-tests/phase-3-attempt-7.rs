//! Reviewer-Tests zu Phase 3, Versuch 7 (Nachtrag zu `d068804`: Obergrenze der
//! Everything-Frist).
//!
//! Gehört nach `crates/win/tests/review_phase3_v7.rs` (nur Abhängigkeiten von `scry-win`).
//! Geprüfter Stand: `21186dd`. Bericht: docs/reviews/phase-3-attempt-7.md.
//!
//! Der Test benutzt eine eigene Everything-Instanz (`scry-review-p3v7`, über `set_instance`) mit
//! einem Stand-in, das nie antwortet; das echte Everything wird nicht gefragt, solange das
//! Stand-in läuft (ohne Fenster der eigenen Instanz fiele die Suche auf die Standardinstanz
//! zurück, `window_classes`). Ein schneller Test ohne Stand-in ist deshalb nicht möglich, ohne
//! das echte Everything zu fragen.

#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use scry_win::everything::{Everything, EverythingError, set_instance};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassExW, WINDOW_EX_STYLE, WM_COPYDATA, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::w;

const INSTANCE: &str = "scry-review-p3v7";

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA {
        // Nimmt die Abfrage an und beantwortet sie nie.
        return LRESULT(1);
    }
    // SAFETY: Standardbehandlung der übrigen Nachrichten.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Ein Stand-in, das jede Abfrage annimmt und nie antwortet, bis `until` vorbei ist.
fn silent_everything(until: Duration) -> JoinHandle<()> {
    let (ready_tx, ready_rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        // SAFETY: registriert eine Klasse mit statischer Fensterprozedur und legt ein
        // unsichtbares Fenster dieses Threads an; es wird unten im selben Thread zerstört.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None).unwrap();
            let class = w!("EVERYTHING_TASKBAR_NOTIFICATION_(scry-review-p3v7)");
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
                w!("Everything (review, silent)"),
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
        let started = Instant::now();
        ready_tx.send(()).unwrap();
        // SAFETY: bearbeitet die Nachrichten dieses Threads und zerstört das eigene Fenster.
        unsafe {
            let mut msg = MSG::default();
            while started.elapsed() < until {
                while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&raw const msg);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = DestroyWindow(hwnd);
        }
    });
    ready_rx.recv().unwrap();
    handle
}

/// `Duration::MAX` als Frist gibt keine Panik mehr (vorher `Instant::now() + timeout`), und die
/// Obergrenze wirkt auch beim Warten: Ein Everything, das nie antwortet, hält eine Abfrage mit
/// `Duration::MAX` höchstens eine Minute (plus Übergabe) auf. Dauert gut 60 s, deshalb nur mit
/// `--ignored` (im Review einmal gelaufen, bestanden: `Timeout` nach 60.00 s).
#[test]
#[ignore = "dauert 60 s"]
fn an_unbounded_query_ends_after_a_minute() {
    set_instance(Some(INSTANCE));
    let stand_in = silent_everything(Duration::from_secs(75));
    let everything = Everything::start().unwrap();
    let t0 = Instant::now();
    let r = everything.query("review", 5, Duration::MAX);
    let took = t0.elapsed();
    set_instance(None);
    eprintln!("{r:?} nach {took:?}");
    stand_in.join().unwrap();
    assert!(matches!(r, Err(EverythingError::Timeout)), "{r:?}");
    assert!(
        took >= Duration::from_secs(59) && took < Duration::from_secs(62),
        "{took:?}"
    );
}
