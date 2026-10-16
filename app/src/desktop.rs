//! What the Twitch provider may ask of the desktop for a combined Enter and for Chatterino:
//! open an address and copy through the platform (as the engine would), and bring a program's
//! window to the front.

use std::path::Path;
use std::sync::Arc;

use scry_core::Platform;
use scry_integrations::twitch::{Desktop, Running};

/// The desktop of the running app.
pub struct AppDesktop {
    platform: Arc<dyn Platform>,
}

impl std::fmt::Debug for AppDesktop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppDesktop").finish_non_exhaustive()
    }
}

impl AppDesktop {
    pub fn new(platform: Arc<dyn Platform>) -> Self {
        Self { platform }
    }
}

impl Desktop for AppDesktop {
    fn open(&self, url: &str) -> Result<(), String> {
        // Only web addresses: the provider hands over channel and chat pages on twitch.tv.
        match url::Url::parse(url) {
            Ok(u) if u.scheme() == "https" => {
                self.platform.open(u.as_str()).map_err(|e| e.to_string())
            }
            _ => Err(format!("not an https address: {url}")),
        }
    }

    fn copy(&self, text: &str) -> Result<(), String> {
        self.platform.copy(text).map_err(|e| e.to_string())
    }

    fn bring_to_front(&self, exe: &Path) -> Result<Running, String> {
        #[cfg(windows)]
        {
            // A window that Windows did not bring to the front still means the program runs.
            if matches!(scry_win::toplevel::bring_to_front(exe), Ok(true)) {
                return Ok(Running::Front);
            }
            if scry_win::toplevel::is_running(exe) {
                return Ok(Running::Hidden);
            }
            Ok(Running::No)
        }
        #[cfg(not(windows))]
        {
            let _ = exe;
            Ok(Running::No)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_core::{PlatformCall, RecordingPlatform};

    #[test]
    fn opens_only_https_and_copies_through_the_platform() {
        let platform = Arc::new(RecordingPlatform::default());
        let d = AppDesktop::new(platform.clone());
        d.open("https://www.twitch.tv/somestreamer").unwrap();
        assert!(d.open("file:///C:/Windows/notepad.exe").is_err());
        assert!(d.open("calc.exe").is_err());
        d.copy("somestreamer").unwrap();
        assert_eq!(
            *platform.calls.lock(),
            [
                PlatformCall::Open("https://www.twitch.tv/somestreamer".into()),
                PlatformCall::Copy("somestreamer".into())
            ]
        );
        // A program that does not run.
        assert_eq!(
            d.bring_to_front(Path::new(r"C:\nowhere\scry-no-such-program.exe")),
            Ok(Running::No)
        );
    }
}
