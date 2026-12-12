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
/// Bounds of the window height the user interface may ask for (logical pixels). The upper one
/// applies only when the monitor is unknown; otherwise its work area is the limit.
/// The lower one is the search bar alone (48) plus the 1 px border above and below.
const MIN_HEIGHT: f64 = 50.0;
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
    // Its place is the fifth line of the work area; a window taller than fits there moves up,
    // and none is taller than the work area (also after moving to a smaller monitor).
    let (x, place) = scry_win::monitor::place(&monitor, pw, 0);
    let (y, ph) = scry_win::monitor::fit(&monitor, place, ph);
    let _ = w.set_size(LogicalSize::new(width, f64::from(ph) / monitor.scale));
    let _ = w.set_position(PhysicalPosition::new(x, y));
    // Where the launcher belongs while it fits; growing past the work area moves it up (resize).
    *state.launcher_top.lock() = Some(place);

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

/// The height the launcher can have on its monitor (logical pixels): the work area's, without
/// the taskbar. `None` when the window or its monitor is unknown.
pub fn available_height(app: &AppHandle) -> Option<f64> {
    let w = window(app)?;
    let m = hwnd(&w).and_then(scry_win::monitor::of_window)?;
    Some(f64::from(m.work.height()) / m.scale)
}

/// Sets the height the user interface needs (logical pixels). The top edge stays where the
/// launcher was placed while the window fits on its monitor's work area; a taller window moves
/// up as far as needed and is at most as tall as the work area (`scry_win::monitor::fit`).
pub fn resize(app: &AppHandle, height: f64) {
    let Some(w) = window(app) else { return };
    let state = app.state::<Arc<AppState>>();
    let width = f64::from(state.config().appearance.width);
    let height = if height.is_finite() {
        height.max(MIN_HEIGHT)
    } else {
        MIN_HEIGHT
    };
    let Some(m) = hwnd(&w).and_then(scry_win::monitor::of_window) else {
        let _ = w.set_size(LogicalSize::new(width, height.min(MAX_HEIGHT)));
        return;
    };
    #[allow(clippy::cast_possible_truncation)]
    let wanted_height = (height * m.scale).round() as i32;
    let position = w.outer_position().ok();
    let wanted_top = (*state.launcher_top.lock())
        .or(position.map(|p| p.y))
        .unwrap_or(m.work.top);
    let (top, physical) = scry_win::monitor::fit(&m, wanted_top, wanted_height);
    let size = LogicalSize::new(width, f64::from(physical) / m.scale);
    let moved = position.filter(|p| p.y != top);
    // Growing: up first, then taller; shrinking: shorter first, then down. The window never
    // reaches below the work area in between.
    match moved {
        Some(p) if top < p.y => {
            let _ = w.set_position(PhysicalPosition::new(p.x, top));
            let _ = w.set_size(size);
        }
        Some(p) => {
            let _ = w.set_size(size);
            let _ = w.set_position(PhysicalPosition::new(p.x, top));
        }
        None => {
            let _ = w.set_size(size);
        }
    }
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
