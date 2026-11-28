//! Automatic updates of Scry, after Tessera's updater and the shared concept of the Latinum
//! apps.
//!
//! * [`release`]: versions, which release of GitHub's list is offered, the checksum file and
//!   where downloads may come from (no network).
//! * [`schedule`]: when the next check is due.
//! * [`updater`]: the update task ([`Updater`], [`spawn`], [`Handle`]) over small traits, tested
//!   without a network.
//! * [`http`]: the HTTP client (`scry-net`); [`token`]: the token from the Credential Manager;
//!   `win`: whether this copy was installed with the MSI, and `msiexec` (Windows only).
//!
//! See `docs/configuration.md` (`[update]`) and `docs/installation.md` (*Automatic updates*).

pub mod http;
pub mod release;
pub mod schedule;
pub mod token;
pub mod updater;
#[cfg(windows)]
pub mod win;

pub use http::GithubHttp;
pub use release::{ReleaseInfo, TOKEN_TARGET, Version};
pub use schedule::SystemClock;
pub use token::CredentialToken;
pub use updater::{
    Handle, Paths, Problem, Services, System, UpdateActivity, UpdateNotice, UpdateStatus, Updater,
    spawn,
};

/// The system of this platform: the MSI and `msiexec` on Windows; elsewhere (development only)
/// nothing is installable.
pub fn platform_system() -> std::sync::Arc<dyn System> {
    #[cfg(windows)]
    {
        std::sync::Arc::new(win::WinSystem)
    }
    #[cfg(not(windows))]
    {
        std::sync::Arc::new(Unsupported)
    }
}

/// Updates are only installed on Windows.
#[cfg(not(windows))]
#[derive(Debug)]
struct Unsupported;

#[cfg(not(windows))]
impl System for Unsupported {
    fn installable(&self) -> bool {
        false
    }
    fn install(&self, _: &std::path::Path, _: &std::path::Path, _: &str) -> Result<i32, Problem> {
        Err(Problem::new(
            "unsupported",
            "updates are only installed on Windows",
        ))
    }
}
