//! Global hotkeys (`RegisterHotKey`).
//!
//! A dedicated thread owns the registrations and runs a message loop; `WM_HOTKEY` arrives in its
//! thread queue (no window needed). Registration requests are passed to that thread and answered
//! synchronously, so a hotkey taken by another program is reported to the caller right away.
//!
//! A new combination is registered before the old one is released (under a fresh native id), so
//! a combination that turns out to be taken leaves the previous hotkey working.

use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use scry_config::{Hotkey, Key};
use windows::Win32::Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
    UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY, WM_QUIT,
    WM_USER,
};

const WM_COMMAND_PENDING: u32 = WM_APP + 1;

/// Why a hotkey could not be registered.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HotkeyError {
    #[error("{0} is already used by another program")]
    InUse(String),
    #[error("cannot register {hotkey}: {detail}")]
    Failed { hotkey: String, detail: String },
    #[error("the hotkey thread is not running")]
    Stopped,
}

impl HotkeyError {
    /// Stable code for the user interface: `in-use`, `failed` or `unavailable`.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InUse(_) => "in-use",
            Self::Failed { .. } => "failed",
            Self::Stopped => "unavailable",
        }
    }

    /// Details from Windows, if any.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Self::Failed { detail, .. } => Some(detail),
            _ => None,
        }
    }
}

/// One registration: the caller's id, the id Windows knows and the combination.
#[derive(Debug, Clone, Copy)]
struct Registration {
    id: i32,
    native: i32,
    hotkey: Hotkey,
}

enum Command {
    Register {
        id: i32,
        hotkey: Hotkey,
        reply: mpsc::Sender<Result<(), HotkeyError>>,
    },
    Unregister {
        id: i32,
    },
}

/// Owns the hotkey thread; dropping it unregisters everything.
#[derive(Debug)]
pub struct HotkeyManager {
    thread_id: u32,
    commands: mpsc::Sender<Command>,
    join: Option<JoinHandle<()>>,
}

impl HotkeyManager {
    /// Starts the thread. `on_hotkey` runs on it with the id of the pressed hotkey; keep it short
    /// (post to another thread).
    pub fn start(on_hotkey: impl Fn(i32) + Send + 'static) -> Result<Self, String> {
        let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
        let (ready_tx, ready_rx) = mpsc::channel::<u32>();
        let join = thread::Builder::new()
            .name("scry-hotkey".to_owned())
            .spawn(move || run(&cmd_rx, &ready_tx, &on_hotkey))
            .map_err(|e| format!("cannot start the hotkey thread: {e}"))?;
        let thread_id = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "the hotkey thread did not start".to_owned())?;
        Ok(Self {
            thread_id,
            commands: cmd_tx,
            join: Some(join),
        })
    }

    fn wake(&self) -> Result<(), HotkeyError> {
        // SAFETY: posting a message to a thread id owned by this manager.
        unsafe { PostThreadMessageW(self.thread_id, WM_COMMAND_PENDING, WPARAM(0), LPARAM(0)) }
            .map_err(|_| HotkeyError::Stopped)
    }

    /// Registers `hotkey` under `id`, replacing what `id` had. Registering the combination `id`
    /// already has does nothing; if the new one fails, the old one stays registered.
    pub fn register(&self, id: i32, hotkey: Hotkey) -> Result<(), HotkeyError> {
        let (tx, rx) = mpsc::channel();
        self.commands
            .send(Command::Register {
                id,
                hotkey,
                reply: tx,
            })
            .map_err(|_| HotkeyError::Stopped)?;
        self.wake()?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| HotkeyError::Stopped)?
    }

    pub fn unregister(&self, id: i32) {
        if self.commands.send(Command::Unregister { id }).is_ok() {
            let _ = self.wake();
        }
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        // SAFETY: posting WM_QUIT to our own thread ends its message loop.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn run(commands: &mpsc::Receiver<Command>, ready: &mpsc::Sender<u32>, on_hotkey: &dyn Fn(i32)) {
    let mut msg = MSG::default();
    // SAFETY: PeekMessage creates the thread's message queue before its id is published, so
    // PostThreadMessage cannot fail for lack of a queue.
    unsafe {
        let _ = PeekMessageW(&raw mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
    }
    // SAFETY: plain query of the current thread id.
    let _ = ready.send(unsafe { GetCurrentThreadId() });
    let mut registered: Vec<Registration> = Vec::new();
    let mut next_native: i32 = 1;
    loop {
        // SAFETY: `msg` is a valid MSG buffer; a return value of 0 (WM_QUIT) or -1 ends the loop.
        let r = unsafe { GetMessageW(&raw mut msg, None, 0, 0) };
        if r.0 <= 0 {
            break;
        }
        match msg.message {
            WM_HOTKEY => {
                let native = i32::try_from(msg.wParam.0).unwrap_or(-1);
                if let Some(r) = registered.iter().find(|r| r.native == native) {
                    on_hotkey(r.id);
                }
            }
            WM_COMMAND_PENDING => {
                while let Ok(cmd) = commands.try_recv() {
                    match cmd {
                        Command::Register { id, hotkey, reply } => {
                            let old = registered.iter().position(|r| r.id == id);
                            if old.is_some_and(|i| registered[i].hotkey == hotkey) {
                                let _ = reply.send(Ok(()));
                                continue;
                            }
                            // Valid ids for an application are 0x0000-0xBFFF.
                            let native = next_native;
                            next_native = if next_native >= 0xBFFF {
                                1
                            } else {
                                next_native + 1
                            };
                            let result = register_now(native, hotkey);
                            if result.is_ok() {
                                if let Some(i) = old {
                                    // SAFETY: the old native id was registered on this thread.
                                    let _ = unsafe { UnregisterHotKey(None, registered[i].native) };
                                    registered.remove(i);
                                }
                                registered.push(Registration { id, native, hotkey });
                            }
                            let _ = reply.send(result);
                        }
                        Command::Unregister { id } => {
                            if let Some(i) = registered.iter().position(|r| r.id == id) {
                                // SAFETY: unregistering a native id of this thread.
                                let _ = unsafe { UnregisterHotKey(None, registered[i].native) };
                                registered.remove(i);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    for r in registered {
        // SAFETY: native ids registered on this thread.
        let _ = unsafe { UnregisterHotKey(None, r.native) };
    }
}

fn register_now(id: i32, hotkey: Hotkey) -> Result<(), HotkeyError> {
    let (mods, vk) = to_win32(hotkey);
    // SAFETY: registering for the current thread's queue (no window).
    unsafe { RegisterHotKey(None, id, mods | MOD_NOREPEAT, vk) }.map_err(|e| {
        if e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() {
            HotkeyError::InUse(hotkey.to_string())
        } else {
            HotkeyError::Failed {
                hotkey: hotkey.to_string(),
                detail: e.message(),
            }
        }
    })
}

/// Modifier flags and virtual-key code of a hotkey.
pub fn to_win32(hotkey: Hotkey) -> (HOT_KEY_MODIFIERS, u32) {
    let m = hotkey.modifiers;
    let mut mods = HOT_KEY_MODIFIERS(0);
    if m.ctrl {
        mods |= MOD_CONTROL;
    }
    if m.alt {
        mods |= MOD_ALT;
    }
    if m.shift {
        mods |= MOD_SHIFT;
    }
    if m.win {
        mods |= MOD_WIN;
    }
    (mods, virtual_key(hotkey.key))
}

/// Virtual-key code of a key. OEM keys (`Backquote`, `Minus`, …) follow the keyboard layout.
pub fn virtual_key(key: Key) -> u32 {
    match key {
        Key::Letter(c) => u32::from(c.to_ascii_uppercase()),
        Key::Digit(d) => 0x30 + u32::from(d),
        Key::Function(n) => 0x70 + u32::from(n.saturating_sub(1)),
        Key::Space => 0x20,
        Key::Enter => 0x0D,
        Key::Tab => 0x09,
        Key::Backquote => 0xC0,
        Key::Minus => 0xBD,
        Key::Equal => 0xBB,
        Key::Comma => 0xBC,
        Key::Period => 0xBE,
        Key::Slash => 0xBF,
        Key::Backslash => 0xDC,
        Key::Semicolon => 0xBA,
        Key::Quote => 0xDE,
        Key::BracketLeft => 0xDB,
        Key::BracketRight => 0xDD,
        Key::Insert => 0x2D,
        Key::Delete => 0x2E,
        Key::Home => 0x24,
        Key::End => 0x23,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::Pause => 0x13,
        Key::ScrollLock => 0x91,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_keys() {
        assert_eq!(virtual_key(Key::Letter('k')), 0x4B);
        assert_eq!(virtual_key(Key::Digit(7)), 0x37);
        assert_eq!(virtual_key(Key::Function(1)), 0x70);
        assert_eq!(virtual_key(Key::Function(24)), 0x87);
        let (mods, vk) = to_win32("Ctrl+Shift+Space".parse().unwrap());
        assert_eq!(mods, MOD_CONTROL | MOD_SHIFT);
        assert_eq!(vk, 0x20);
    }

    /// Registers an unusual combination, detects a second registration as "in use" and
    /// unregisters on drop.
    #[test]
    fn register_and_conflict() {
        let hotkey: Hotkey = "Ctrl+Alt+Shift+F23".parse().unwrap();
        let a = HotkeyManager::start(|_| {}).unwrap();
        a.register(1, hotkey).unwrap();
        let b = HotkeyManager::start(|_| {}).unwrap();
        assert_eq!(
            b.register(1, hotkey),
            Err(HotkeyError::InUse("Ctrl+Alt+Shift+F23".into()))
        );
        // Re-registering the same id on the owner works.
        a.register(1, hotkey).unwrap();
        drop(a);
        b.register(1, hotkey).unwrap();
    }

    /// A taken combination leaves the previous one registered; a free one replaces it.
    #[test]
    fn failed_change_keeps_the_old_hotkey() {
        let old: Hotkey = "Ctrl+Alt+Shift+F21".parse().unwrap();
        let taken: Hotkey = "Ctrl+Alt+Shift+F20".parse().unwrap();
        let free: Hotkey = "Ctrl+Alt+Shift+F19".parse().unwrap();
        let scry = HotkeyManager::start(|_| {}).unwrap();
        let other = HotkeyManager::start(|_| {}).unwrap();
        scry.register(1, old).unwrap();
        other.register(1, taken).unwrap();
        let err = scry.register(1, taken).unwrap_err();
        assert_eq!(err.code(), "in-use");
        assert!(
            matches!(other.register(2, old), Err(HotkeyError::InUse(_))),
            "old one kept"
        );
        scry.register(1, free).unwrap();
        // The old combination is free now, the new one is taken.
        other.register(2, old).unwrap();
        assert!(matches!(
            other.register(3, free),
            Err(HotkeyError::InUse(_))
        ));
    }
}
