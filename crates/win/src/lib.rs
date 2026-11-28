//! Windows platform layer of Scry.
//!
//! Everything here talks to Win32 directly; the rest of Scry stays platform-neutral. On other
//! platforms (development builds) the crate only offers [`cmdline`], which is pure logic.

pub mod cmdline;

#[cfg(windows)]
pub mod apps;
#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod dialog;
#[cfg(windows)]
pub mod everything;
#[cfg(windows)]
pub mod focus;
#[cfg(windows)]
pub mod hotkey;
#[cfg(windows)]
pub mod icons;
#[cfg(windows)]
pub mod job;
#[cfg(windows)]
pub mod monitor;
#[cfg(windows)]
pub mod platform;
#[cfg(windows)]
pub mod power;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
pub mod shell;
#[cfg(windows)]
pub mod theme;
#[cfg(windows)]
pub mod toast;
#[cfg(windows)]
pub mod toplevel;
#[cfg(windows)]
pub mod unelevated;
#[cfg(windows)]
pub mod window;

#[cfg(windows)]
pub use platform::WinPlatform;
