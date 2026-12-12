//! What the user interface needs to look right: the configuration's appearance resolved against
//! the system (theme, accent, language, animations).

use scry_config::{Backdrop, Config, Language, Theme};
use serde::Serialize;

use crate::state::AppState;

/// Appearance and status of the application, sent to the user interface.
#[derive(Debug, Clone, Serialize)]
pub struct UiState {
    /// The SemVer version (`0.2.0`, `0.2.0-rc.1`); the updater compares this one.
    pub version: &'static str,
    /// What people see: `0.2.0 (build 27)`, or `0.2.0` for a local build.
    pub version_label: String,
    /// `de` or `en`.
    pub language: &'static str,
    /// `dark` or `light`.
    pub theme: &'static str,
    /// `#rrggbb`: the colour in use (the configured one, else the default of the theme).
    pub accent: String,
    /// `#rrggbb`: what an unset `appearance.accent` falls back to: white (dark theme) or
    /// near-black (light theme). The name stays for compatibility; Windows' colour is not used.
    pub system_accent: String,
    pub backdrop: Backdrop,
    pub width: u32,
    pub visible_results: u8,
    pub font_scale: f32,
    pub animations: bool,
    pub status_line: bool,
    pub preview: bool,
    pub hotkey: String,
    pub hotkey_error: Option<HotkeyProblem>,
    pub diagnostics: Vec<scry_config::Diagnostic>,
}

/// Why the launcher hotkey is not registered; the user interface words it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HotkeyProblem {
    /// `in-use`, `failed` or `unavailable`.
    pub code: &'static str,
    pub hotkey: String,
    /// Windows' own message, if any.
    pub detail: Option<String>,
}

/// Whether Windows can draw `backdrop` (Mica needs Windows 11, acrylic Windows 10 1809).
pub fn backdrop_supported(backdrop: Backdrop, build: Option<u32>) -> bool {
    let build = build.unwrap_or(0);
    match backdrop {
        Backdrop::None | Backdrop::Blur => true,
        Backdrop::Mica => build >= 22000,
        Backdrop::Acrylic => build >= 17763,
    }
}

/// The backdrop the windows get: the configured one, unless Windows cannot draw it or refused it
/// the last time it was tried. Without the effect a window would be transparent, so it draws an
/// opaque background instead (`none`).
pub fn effective_backdrop(
    configured: Backdrop,
    build: Option<u32>,
    refused: Option<Backdrop>,
) -> Backdrop {
    if !backdrop_supported(configured, build) || refused == Some(configured) {
        Backdrop::None
    } else {
        configured
    }
}

/// What Windows refused, after trying `tried`: a refused effect is remembered (and not tried
/// again until another one was chosen), a successful one clears the memory.
pub fn after_styling(refused: Option<Backdrop>, tried: Backdrop, ok: bool) -> Option<Backdrop> {
    match (tried, ok) {
        (Backdrop::None, _) => refused,
        (_, true) => None,
        (_, false) => Some(tried),
    }
}

/// Accent of the dark theme when none is configured: white, the only accent of the shared
/// Latinum look. A colour of one's own stays possible (`appearance.accent`).
const DEFAULT_ACCENT_DARK: &str = "#f2f2f2";
/// The same for the light theme: near-black, so the accent keeps its contrast.
const DEFAULT_ACCENT_LIGHT: &str = "#1f1f1f";

pub fn ui_state(state: &AppState) -> UiState {
    let config = state.config();
    let system = scry_win::theme::system_appearance();
    let mut ui = resolve(
        &config,
        &system,
        state.hotkey_error.read().clone(),
        state.active_diagnostics(),
    );
    ui.backdrop = effective_backdrop(
        ui.backdrop,
        state.windows_build,
        *state.refused_backdrop.lock(),
    );
    ui
}

pub fn resolve(
    config: &Config,
    system: &scry_win::theme::SystemAppearance,
    hotkey_error: Option<HotkeyProblem>,
    diagnostics: Vec<scry_config::Diagnostic>,
) -> UiState {
    let a = &config.appearance;
    let theme = match a.theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
        Theme::System if system.light => "light",
        Theme::System => "dark",
    };
    let language = match config.general.language {
        Language::De => "de",
        Language::En => "en",
        Language::System => system.language,
    };
    // Monochrome by default; Windows' accent colour no longer applies on its own.
    let system_accent = if theme == "light" {
        DEFAULT_ACCENT_LIGHT
    } else {
        DEFAULT_ACCENT_DARK
    }
    .to_owned();
    let accent = a
        .accent
        .map(|c| format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b))
        .unwrap_or_else(|| system_accent.clone());
    UiState {
        version: scry_common::version::VERSION,
        version_label: scry_common::version::label(),
        language,
        theme,
        accent,
        system_accent,
        backdrop: a.backdrop,
        width: a.width,
        visible_results: a.visible_results,
        font_scale: a.font_scale,
        animations: a.animations && system.animations,
        status_line: a.status_line,
        preview: a.preview,
        hotkey: config.general.hotkey.to_string(),
        hotkey_error,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_win::theme::SystemAppearance;

    fn system(light: bool) -> SystemAppearance {
        SystemAppearance {
            light,
            accent: Some("#0078d4".into()),
            animations: true,
            language: "de",
        }
    }

    #[test]
    fn system_values_fill_in() {
        let ui = resolve(&Config::default(), &system(false), None, Vec::new());
        assert_eq!(ui.theme, "dark");
        assert_eq!(ui.language, "de");
        // Windows' accent colour does not apply: white is the default accent.
        assert_eq!(ui.accent, "#f2f2f2");
        let ui = resolve(&Config::default(), &system(true), None, Vec::new());
        assert_eq!(ui.theme, "light");
        assert_eq!(ui.accent, "#1f1f1f");
    }

    #[test]
    fn the_version_is_semver_and_the_label_adds_the_build_number() {
        let ui = resolve(&Config::default(), &system(false), None, Vec::new());
        assert_eq!(ui.version, env!("CARGO_PKG_VERSION"));
        let expected = match scry_common::version::build() {
            Some(n) => format!("{} (build {n})", ui.version),
            None => ui.version.to_owned(),
        };
        assert_eq!(ui.version_label, expected);
        // The user interface reads both fields under these names.
        let json = serde_json::to_value(&ui).unwrap();
        assert_eq!(json["version"], ui.version);
        assert_eq!(json["version_label"], expected.as_str());
    }

    #[test]
    fn configuration_wins() {
        let mut c = Config::default();
        c.appearance.theme = Theme::Dark;
        c.appearance.accent = Some("#ff0000".parse().unwrap());
        c.general.language = Language::En;
        c.appearance.animations = true;
        let mut s = system(true);
        s.animations = false;
        let problem = HotkeyProblem {
            code: "in-use",
            hotkey: "Alt+Space".into(),
            detail: None,
        };
        let ui = resolve(&c, &s, Some(problem.clone()), Vec::new());
        assert_eq!(
            (ui.theme, ui.language, ui.accent.as_str()),
            ("dark", "en", "#ff0000")
        );
        // The settings window shows the default colour apart from the configured one.
        assert_eq!(ui.system_accent, "#f2f2f2");
        assert!(
            !ui.animations,
            "the system setting can switch animations off"
        );
        assert_eq!(ui.hotkey_error, Some(problem));
    }

    #[test]
    fn backdrops_need_a_recent_windows() {
        assert!(backdrop_supported(Backdrop::Mica, Some(22631)));
        assert!(!backdrop_supported(Backdrop::Mica, Some(19045)));
        assert!(backdrop_supported(Backdrop::Acrylic, Some(19045)));
        assert!(!backdrop_supported(Backdrop::Acrylic, None));
        assert!(backdrop_supported(Backdrop::None, None));
    }

    #[test]
    fn a_refused_backdrop_does_not_disable_the_others() {
        let w11 = Some(22631);
        // Mica was refused: the windows draw an opaque background instead of a transparent one.
        let refused = after_styling(None, Backdrop::Mica, false);
        assert_eq!(refused, Some(Backdrop::Mica));
        assert_eq!(
            effective_backdrop(Backdrop::Mica, w11, refused),
            Backdrop::None
        );
        // Styling with the opaque background keeps the memory.
        assert_eq!(after_styling(refused, Backdrop::None, true), refused);
        // Another backdrop is tried; when Windows accepts it, Mica may be tried again later.
        assert_eq!(
            effective_backdrop(Backdrop::Acrylic, w11, refused),
            Backdrop::Acrylic
        );
        let refused = after_styling(refused, Backdrop::Acrylic, true);
        assert_eq!(refused, None);
        assert_eq!(
            effective_backdrop(Backdrop::Mica, w11, refused),
            Backdrop::Mica
        );
        assert_eq!(
            effective_backdrop(Backdrop::Mica, Some(19045), None),
            Backdrop::None
        );
    }
}
