//! System appearance: light/dark mode, accent colour, animation setting, display language, and
//! a watcher that reports changes.
//!
//! Windows announces such changes with broadcast messages (`WM_SETTINGCHANGE` with
//! "ImmersiveColorSet", `WM_DWMCOLORIZATIONCOLORCHANGED`, `WM_THEMECHANGED`), which only top-level
//! windows receive. [`watch`] creates an invisible one on its own thread, waits until the burst of
//! messages is over and reports the appearance if it differs from the last one.

use std::cell::RefCell;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer, MSG,
    PostThreadMessageW, RegisterClassExW, SPI_GETCLIENTAREAANIMATION,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer, SystemParametersInfoW, TranslateMessage,
    WINDOW_EX_STYLE, WM_DWMCOLORIZATIONCOLORCHANGED, WM_QUIT, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE,
    WM_THEMECHANGED, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::w;

use crate::registry;

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const DWM: &str = r"Software\Microsoft\Windows\DWM";

/// What the user interface needs to follow the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemAppearance {
    /// Apps use the light theme.
    pub light: bool,
    /// Accent colour as `#rrggbb`.
    pub accent: Option<String>,
    /// "Animation effects" is on.
    pub animations: bool,
    /// `de` for a German display language, else `en`.
    pub language: &'static str,
}

/// Reads the current appearance; missing values fall back to Windows' defaults.
pub fn system_appearance() -> SystemAppearance {
    let light = registry::read_dword(PERSONALIZE, "AppsUseLightTheme")
        .ok()
        .flatten()
        .is_none_or(|v| v != 0);
    // AccentColor is stored as 0xAABBGGRR.
    let accent = registry::read_dword(DWM, "AccentColor")
        .ok()
        .flatten()
        .map(|abgr| {
            let r = abgr & 0xFF;
            let g = (abgr >> 8) & 0xFF;
            let b = (abgr >> 16) & 0xFF;
            format!("#{r:02x}{g:02x}{b:02x}")
        });
    let mut animations = windows::core::BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the given pointer.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animations).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    // SAFETY: plain query.
    let lang = unsafe { GetUserDefaultUILanguage() };
    // The primary language id is the low 10 bits; 0x07 is German.
    let language = if lang & 0x3FF == 0x07 { "de" } else { "en" };
    SystemAppearance {
        light,
        accent,
        animations: !ok || animations.as_bool(),
        language,
    }
}

/// Pause after the last change message before the appearance is read again.
const SETTLE_MS: u32 = 300;
const TIMER_ID: usize = 1;

thread_local! {
    static WATCH: RefCell<Option<WatchState>> = const { RefCell::new(None) };
}

struct WatchState {
    last: SystemAppearance,
    on_change: Box<dyn Fn(SystemAppearance)>,
}

/// Reports appearance changes until dropped.
#[derive(Debug)]
pub struct AppearanceWatcher {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl Drop for AppearanceWatcher {
    fn drop(&mut self) {
        // SAFETY: posting WM_QUIT to the watcher's own thread ends its message loop.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Whether a broadcast message may mean a changed appearance.
fn is_appearance_message(msg: u32) -> bool {
    matches!(
        msg,
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED | WM_THEMECHANGED | WM_SYSCOLORCHANGE
    )
}

unsafe extern "system" fn watch_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if is_appearance_message(msg) {
        // Restart the settle timer; the read happens when the messages stop.
        // SAFETY: a timer on our own window.
        unsafe { SetTimer(Some(hwnd), TIMER_ID, SETTLE_MS, None) };
        return LRESULT(0);
    }
    if msg == WM_TIMER && wparam.0 == TIMER_ID {
        // SAFETY: the timer was set on this window.
        let _ = unsafe { KillTimer(Some(hwnd), TIMER_ID) };
        let now = system_appearance();
        WATCH.with(|w| {
            if let Some(state) = w.borrow_mut().as_mut()
                && state.last != now
            {
                state.last = now.clone();
                (state.on_change)(now);
            }
        });
        return LRESULT(0);
    }
    // SAFETY: default processing of everything else.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Calls `on_change` (on the watcher's thread) whenever theme, accent, animation setting or
/// display language change.
pub fn watch(
    on_change: impl Fn(SystemAppearance) + Send + 'static,
) -> Result<AppearanceWatcher, String> {
    let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
    let join = thread::Builder::new()
        .name("scry-appearance".to_owned())
        .spawn(move || {
            // SAFETY: class registration with a static window procedure and an invisible,
            // never-activated top-level window owned by this thread.
            let hwnd = unsafe {
                let instance = match GetModuleHandleW(None) {
                    Ok(i) => i,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e.message()));
                        return;
                    }
                };
                let class = w!("ScryAppearanceWatcher");
                let wc = WNDCLASSEXW {
                    cbSize: u32::try_from(std::mem::size_of::<WNDCLASSEXW>()).unwrap_or(0),
                    lpfnWndProc: Some(watch_proc),
                    hInstance: instance.into(),
                    lpszClassName: class,
                    ..Default::default()
                };
                // Fails harmlessly when a second watcher registers the class again.
                let _ = RegisterClassExW(&raw const wc);
                CreateWindowExW(
                    WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
                    class,
                    w!("Scry appearance"),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    Some(instance.into()),
                    None,
                )
            };
            let hwnd = match hwnd {
                Ok(h) => h,
                Err(e) => {
                    let _ = ready_tx.send(Err(e.message()));
                    return;
                }
            };
            WATCH.with(|w| {
                *w.borrow_mut() = Some(WatchState {
                    last: system_appearance(),
                    on_change: Box::new(on_change),
                });
            });
            // SAFETY: plain query.
            let _ = ready_tx.send(Ok(unsafe { GetCurrentThreadId() }));
            let mut msg = MSG::default();
            // SAFETY: standard message loop on this thread; ends with WM_QUIT.
            unsafe {
                while GetMessageW(&raw mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&raw const msg);
                    DispatchMessageW(&raw const msg);
                }
                let _ = DestroyWindow(hwnd);
            }
            WATCH.with(|w| w.borrow_mut().take());
        })
        .map_err(|e| e.to_string())?;
    let thread_id = ready_rx
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| "the appearance watcher did not start".to_owned())??;
    Ok(AppearanceWatcher {
        thread_id,
        join: Some(join),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_starts_and_stops() {
        let w = watch(|_| {}).unwrap();
        drop(w);
        assert!(is_appearance_message(WM_SETTINGCHANGE));
        assert!(!is_appearance_message(WM_TIMER));
    }

    #[test]
    fn reads_without_failing() {
        let a = system_appearance();
        assert!(a.language == "de" || a.language == "en");
        if let Some(c) = a.accent {
            assert!(c.starts_with('#') && c.len() == 7, "{c}");
        }
    }
}
