//! The launcher window: showing on the right monitor, focus, hiding, size and backdrop.

use std::sync::Arc;
use std::time::{Duration, Instant};

use scry_config::{Backdrop, FullscreenPolicy};
use serde::Serialize;
use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};

use crate::state::AppState;

pub const LABEL: &str = "launcher";
/// After this long hidden, the launcher opens with an empty query.
const KEEP_QUERY_FOR: Duration = Duration::from_secs(60);
/// Focus changes this soon after showing are not the user leaving the launcher.
pub const SETTLE_TIME: Duration = Duration::from_millis(400);
/// Bounds of the window height the user interface may ask for (logical pixels).
const MIN_HEIGHT: f64 = 56.0;
const MAX_HEIGHT: f64 = 900.0;

/// Why the launcher is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowReason {
    Hotkey,
    /// Tray icon, second start, command line: always shown, even over a fullscreen app.
    Explicit,
}

/// Payload of the `launcher-shown` event.
#[derive(Debug, Clone, Serialize)]
struct Shown {
    /// Start with an empty query (hidden for a while).
    reset: bool,
    /// Text to put into the search box (second start with `scry <query>`).
    query: Option<String>,
}

pub fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

fn hwnd(w: &WebviewWindow) -> Option<isize> {
    w.hwnd().ok().map(|h| h.0 as isize)
}

/// Shows the launcher, or hides it if it is in front already. Runs on the main thread.
pub fn toggle(app: &AppHandle) {
    let Some(w) = window(app) else { return };
    if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
        hide(app);
    } else {
        show(app, ShowReason::Hotkey, None);
    }
}

/// Shows the launcher on the configured monitor and gives it the focus. Runs on the main thread.
pub fn show(app: &AppHandle, reason: ShowReason, query: Option<String>) {
    let Some(w) = window(app) else { return };
    let state = app.state::<Arc<AppState>>();
    let config = state.config();
    let own = hwnd(&w);

    let fullscreen = scry_win::focus::fullscreen_monitor(own);
    let policy = config.general.fullscreen;
    if reason == ShowReason::Hotkey && fullscreen.is_some() && policy == FullscreenPolicy::Ignore {
        tracing::debug!("hotkey ignored: a fullscreen application is in front");
        return;
    }
    let avoid = if policy == FullscreenPolicy::OtherMonitor && reason == ShowReason::Hotkey {
        fullscreen
    } else {
        None
    };
    let Some(monitor) = scry_win::monitor::choose(config.general.position, avoid) else {
        return;
    };
    if avoid.is_some() && avoid == Some(monitor.handle) {
        tracing::debug!("hotkey ignored: no monitor without a fullscreen application");
        return;
    }

    // Size in physical pixels of the target monitor, so the window is centred correctly before
    // Windows rescales it for the monitor's DPI.
    let height_logical = w
        .inner_size()
        .ok()
        .zip(w.scale_factor().ok())
        .map_or(MIN_HEIGHT, |(s, f)| f64::from(s.height) / f);
    let width = f64::from(config.appearance.width);
    #[allow(clippy::cast_possible_truncation)]
    let (pw, ph) = (
        (width * monitor.scale).round() as i32,
        (height_logical * monitor.scale).round() as i32,
    );
    let (x, y) = scry_win::monitor::place(&monitor, pw, ph);
    let _ = w.set_size(LogicalSize::new(width, height_logical));
    let _ = w.set_position(PhysicalPosition::new(x, y));

    let reset = should_reset(state.last_hidden.lock().map(|t| t.elapsed()));
    tracing::debug!(
        ?reason,
        x,
        y,
        monitor = monitor.handle,
        "showing the launcher"
    );
    state
        .launcher_focused
        .store(false, std::sync::atomic::Ordering::SeqCst);
    *state.shown_at.lock() = Some(Instant::now());
    let _ = w.show();
    let _ = w.set_focus();
    // The status line shows fresh values when the launcher opens.
    state.status.refresh();
    if let Some(h) = own {
        let active = scry_win::focus::activate(h);
        tracing::debug!(active, "foreground activation");
    }
    let _ = w.emit(
        "launcher-shown",
        Shown {
            reset: reset || query.is_some(),
            query,
        },
    );
}

/// The launcher opens empty when it was hidden long enough ago (or never shown).
pub fn should_reset(hidden_for: Option<Duration>) -> bool {
    hidden_for.is_none_or(|d| d > KEEP_QUERY_FOR)
}

/// Whether losing the focus hides the launcher: the setting is on, the launcher had the focus,
/// and the change is not the transient focus loss right after showing.
pub fn hides_on_blur(hide_on_blur: bool, had_focus: bool, shown_for: Option<Duration>) -> bool {
    hide_on_blur && had_focus && shown_for.is_none_or(|d| d >= SETTLE_TIME)
}

/// Hides the launcher and cancels the running search.
pub fn hide(app: &AppHandle) {
    let Some(w) = window(app) else { return };
    if !w.is_visible().unwrap_or(false) {
        return;
    }
    let _ = w.hide();
    tracing::debug!("launcher hidden");
    let state = app.state::<Arc<AppState>>();
    state.engine.cancel();
    *state.last_hidden.lock() = Some(Instant::now());
    let _ = w.emit("launcher-hidden", ());
}

/// Sets the height the user interface needs (logical pixels), keeping the top edge in place.
pub fn resize(app: &AppHandle, height: f64) {
    let Some(w) = window(app) else { return };
    let state = app.state::<Arc<AppState>>();
    let width = f64::from(state.config().appearance.width);
    let height = if height.is_finite() {
        height.clamp(MIN_HEIGHT, MAX_HEIGHT)
    } else {
        MIN_HEIGHT
    };
    let _ = w.set_size(LogicalSize::new(width, height));
}

/// Applies backdrop, theme and corner style to a window. If Windows refuses the backdrop, the
/// state remembers it and the user interface switches to an opaque background; an effect that
/// works clears that memory again.
pub fn style(state: &AppState, w: &WebviewWindow, backdrop: Backdrop, dark: bool) {
    let accepted = apply_style(w, backdrop, dark);
    remember_backdrop(state, backdrop, accepted);
}

/// Records whether Windows accepted `backdrop`. For several windows styled together, `accepted`
/// is true only if every window took it: one refusal is enough for the opaque background.
pub fn remember_backdrop(state: &AppState, backdrop: Backdrop, accepted: bool) {
    let mut refused = state.refused_backdrop.lock();
    *refused = crate::appearance::after_styling(*refused, backdrop, accepted);
}

/// Applies backdrop, theme and corner style to a window; returns whether Windows accepted the
/// backdrop.
pub fn apply_style(w: &WebviewWindow, backdrop: Backdrop, dark: bool) -> bool {
    let effect = match backdrop {
        Backdrop::None => None,
        Backdrop::Mica => Some(Effect::Mica),
        Backdrop::Acrylic => Some(Effect::Acrylic),
        Backdrop::Blur => Some(Effect::Blur),
    };
    let effects = effect.map(|e| {
        EffectsBuilder::new()
            .effect(e)
            .state(EffectState::Active)
            .build()
    });
    let result = w.set_effects(effects);
    if let Err(e) = &result {
        tracing::debug!(error = %e, ?backdrop, "window effects not available");
    }
    let _ = w.set_theme(Some(if dark {
        tauri::Theme::Dark
    } else {
        tauri::Theme::Light
    }));
    if let Some(h) = hwnd(w) {
        scry_win::window::round_corners(h);
    }
    result.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_query_for_a_minute() {
        assert!(should_reset(None));
        assert!(!should_reset(Some(Duration::from_secs(5))));
        assert!(should_reset(Some(KEEP_QUERY_FOR + Duration::from_secs(1))));
    }

    #[test]
    fn blur_rules() {
        let settled = Some(SETTLE_TIME + Duration::from_millis(10));
        assert!(hides_on_blur(true, true, settled));
        assert!(!hides_on_blur(false, true, settled), "setting off");
        assert!(!hides_on_blur(true, false, settled), "never had the focus");
        assert!(
            !hides_on_blur(true, true, Some(Duration::from_millis(50))),
            "transient focus change right after showing"
        );
        assert!(hides_on_blur(true, true, None));
    }
}
