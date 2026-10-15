//! One deadline per Everything query (P3v6-N1): sending the query and waiting for the answer
//! share the query's time limit, so an Everything that takes long to accept the query does not
//! get a second, fresh wait for the answer.
//!
//! The stand-in is an invisible window of an instance of its own (`scry-test-deadline`, chosen
//! with `set_instance`): it runs beside a real Everything, which is not asked.

#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use scry_win::everything::{Everything, EverythingError};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassExW, WINDOW_EX_STYLE, WM_COPYDATA, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::w;

const INSTANCE: &str = "scry-test-deadline";

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA {
        // Takes the query and never answers it.
        return LRESULT(1);
    }
    // SAFETY: default processing of the other messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// A stand-in that handles no message for `busy` (the query waits in the send), then takes
/// every query without answering, until `until` has passed.
fn slow_everything(busy: Duration, until: Duration) -> JoinHandle<()> {
    let (ready_tx, ready_rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        // SAFETY: registers a class with a static window procedure and creates an invisible
        // window of this thread; it is destroyed below on the same thread.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None).unwrap();
            let class = w!("EVERYTHING_TASKBAR_NOTIFICATION_(scry-test-deadline)");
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
                w!("Everything (test, slow)"),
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
        std::thread::sleep(busy);
        // SAFETY: handles this thread's messages (the query is taken), then destroys the own
        // window.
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
    ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    handle
}

#[test]
fn sending_and_waiting_share_one_deadline() {
    scry_win::everything::set_instance(Some(INSTANCE));
    let fake = slow_everything(Duration::from_millis(900), Duration::from_secs(4));
    let client = Everything::start().unwrap();
    let limit = Duration::from_secs(1);
    let started = Instant::now();
    let result = client.query("anything", 5, limit);
    let took = started.elapsed();
    scry_win::everything::set_instance(None);
    assert_eq!(result, Err(EverythingError::Timeout));
    assert!(
        took >= Duration::from_millis(900),
        "{took:?}: the limit is waited for"
    );
    // A fresh wait after the send would end at about 1.9 s.
    assert!(
        took < Duration::from_millis(1500),
        "{took:?}: the answer gets what is left of the limit, not a new one"
    );
    fake.join().unwrap();
}
