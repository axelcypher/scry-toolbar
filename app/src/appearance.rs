//! What the user interface needs to look right: the configuration's appearance resolved against
//! the system (theme, accent, language, animations).

use scry_config::{Backdrop, Config, Language, Theme};
use serde::Serialize;

use crate::state::AppState;

/// Appearance and status of the application, sent to the user interface.
#[derive(Debug, Clone, Serialize)]
pub struct UiState {
    pub version: &'static str,
    /// `de` or `en`.
    pub language: &'static str,
    /// `dark` or `light`.
    pub theme: &'static str,
    /// `#rrggbb`.
    pub accent: String,
    pub backdrop: Backdrop,
    pub width: u32,
    pub visible_results: u8,
    pub font_scale: f32,
    pub animations: bool,
    pub status_line: bool,
    pub preview: bool,
    pub hotkey: String,
    pub hotkey_error: Option<String>,
    pub diagnostics: Vec<scry_config::Diagnostic>,
}

/// The fallback accent when Windows reports none.
const DEFAULT_ACCENT: &str = "#7c5cff";

pub fn ui_state(state: &AppState) -> UiState {
    let config = state.config();
    let system = scry_win::theme::system_appearance();
    resolve(
        &config,
        &system,
        state.hotkey_error.read().clone(),
        state.diagnostics.read().clone(),
    )
}

pub fn resolve(
    config: &Config,
    system: &scry_win::theme::SystemAppearance,
    hotkey_error: Option<String>,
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
    let accent = a
        .accent
        .map(|c| format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b))
        .or_else(|| system.accent.clone())
        .unwrap_or_else(|| DEFAULT_ACCENT.to_owned());
    UiState {
        version: env!("CARGO_PKG_VERSION"),
        language,
        theme,
        accent,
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
        assert_eq!(ui.accent, "#0078d4");
        let ui = resolve(&Config::default(), &system(true), None, Vec::new());
        assert_eq!(ui.theme, "light");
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
        let ui = resolve(&c, &s, Some("in use".into()), Vec::new());
        assert_eq!(
            (ui.theme, ui.language, ui.accent.as_str()),
            ("dark", "en", "#ff0000")
        );
        assert!(
            !ui.animations,
            "the system setting can switch animations off"
        );
        assert_eq!(ui.hotkey_error.as_deref(), Some("in use"));
    }
}
