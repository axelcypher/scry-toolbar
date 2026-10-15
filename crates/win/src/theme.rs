//! System appearance: light/dark mode, accent colour, animation setting, display language.

use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_without_failing() {
        let a = system_appearance();
        assert!(a.language == "de" || a.language == "en");
        if let Some(c) = a.accent {
            assert!(c.starts_with('#') && c.len() == 7, "{c}");
        }
    }
}
