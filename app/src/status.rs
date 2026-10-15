//! The health of the homelab in the launcher's status line and the tray tooltip.

use std::sync::Arc;

use scry_status::{Health, StatusSnapshot};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

/// Problems listed in the status line at most.
const MAX_PROBLEMS: usize = 5;

/// A problem as the status line shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub source: String,
    pub title: String,
    pub health: Health,
    pub detail: Option<String>,
}

/// What the launcher's status line needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusLine {
    /// No system with status is configured.
    pub empty: bool,
    pub worst: Option<Health>,
    pub ok: usize,
    pub degraded: usize,
    pub down: usize,
    pub unknown: usize,
    /// The worst problems first.
    pub problems: Vec<Problem>,
    /// For the tray tooltip.
    pub text: String,
}

/// The status line of a snapshot.
pub fn line(snap: &StatusSnapshot, german: bool) -> StatusLine {
    let s = snap.summary;
    let mut problems: Vec<Problem> = Vec::new();
    for source in &snap.sources {
        if let Some(e) = &source.error {
            problems.push(Problem {
                source: source.name.clone(),
                title: source.name.clone(),
                health: Health::Down,
                detail: Some(e.clone()),
            });
            continue;
        }
        for c in source
            .checks
            .iter()
            .filter(|c| c.health >= Health::Degraded)
        {
            problems.push(Problem {
                source: source.name.clone(),
                title: c.title.clone(),
                health: c.health,
                detail: c.detail.clone(),
            });
        }
    }
    problems.sort_by(|a, b| b.health.cmp(&a.health).then_with(|| a.title.cmp(&b.title)));
    problems.truncate(MAX_PROBLEMS);
    let n = s.problems();
    let text = match (snap.sources.is_empty(), n, german) {
        (true, _, _) => "Scry".to_owned(),
        // Nothing wrong as far as known, but not everything is known yet.
        (false, 0, true) if s.unknown > 0 => format!("Scry – {} unbekannt", s.unknown),
        (false, 0, false) if s.unknown > 0 => format!("Scry – {} unknown", s.unknown),
        (false, 0, true) => "Scry – alles in Ordnung".to_owned(),
        (false, 0, false) => "Scry – everything is fine".to_owned(),
        (false, 1, true) => "Scry – 1 Störung".to_owned(),
        (false, n, true) => format!("Scry – {n} Störungen"),
        (false, 1, false) => "Scry – 1 problem".to_owned(),
        (false, n, false) => format!("Scry – {n} problems"),
    };
    StatusLine {
        empty: snap.sources.is_empty(),
        worst: s.worst(),
        ok: s.ok,
        degraded: s.degraded,
        down: s.down,
        unknown: s.unknown,
        problems,
        text,
    }
}

/// Sends the status line to the launcher and the tray whenever it changes. The hub publishes
/// after every poll (the time of the last answer changes); the line mostly stays the same.
pub fn forward(app: &AppHandle, state: &Arc<AppState>) {
    let mut rx = state.status.subscribe();
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last: Option<StatusLine> = None;
        while rx.changed().await.is_ok() {
            let snap = rx.borrow_and_update().clone();
            let state = handle.state::<Arc<AppState>>().inner().clone();
            let german = crate::appearance::ui_state(&state).language == "de";
            let line = line(&snap, german);
            if last.as_ref() == Some(&line) {
                continue;
            }
            if let Some(tray) = handle.tray_by_id("main") {
                let _ = tray.set_tooltip(Some(line.text.clone()));
            }
            let _ = handle.emit("status-changed", &line);
            last = Some(line);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_status::{CheckStatus, SourceStatus};

    fn check(title: &str, h: Health) -> CheckStatus {
        CheckStatus {
            id: title.into(),
            title: title.into(),
            health: h,
            detail: Some("why".into()),
            url: None,
            since: 0,
            history: Vec::new(),
        }
    }

    fn snapshot(sources: Vec<SourceStatus>) -> StatusSnapshot {
        // Built through serde-free fields: the hub computes the summary the same way.
        let mut summary = scry_status::Summary::default();
        for s in &sources {
            if s.error.is_some() {
                summary.down += 1;
            }
            for c in s.checks.iter().filter(|_| s.error.is_none()) {
                match c.health {
                    Health::Ok => summary.ok += 1,
                    Health::Unknown => summary.unknown += 1,
                    Health::Degraded => summary.degraded += 1,
                    Health::Down => summary.down += 1,
                }
            }
        }
        StatusSnapshot { sources, summary }
    }

    #[test]
    fn worst_problems_first_and_wording() {
        let snap = snapshot(vec![
            SourceStatus {
                id: "px".into(),
                name: "Proxmox".into(),
                health: Health::Down,
                error: None,
                checks: vec![
                    check("pve1", Health::Ok),
                    check("local-zfs", Health::Degraded),
                    check("pve2", Health::Down),
                ],
                last_success: None,
            },
            SourceStatus {
                id: "ko".into(),
                name: "Komodo".into(),
                health: Health::Down,
                error: Some("unreachable".into()),
                checks: vec![],
                last_success: None,
            },
        ]);
        let l = line(&snap, true);
        assert_eq!(l.worst, Some(Health::Down));
        assert_eq!((l.ok, l.degraded, l.down), (1, 1, 2));
        let titles: Vec<_> = l.problems.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(titles, ["Komodo", "pve2", "local-zfs"]);
        assert_eq!(l.text, "Scry – 3 Störungen");
        assert_eq!(line(&snap, false).text, "Scry – 3 problems");

        let fine = snapshot(vec![SourceStatus {
            id: "px".into(),
            name: "Proxmox".into(),
            health: Health::Ok,
            error: None,
            checks: vec![check("pve1", Health::Ok)],
            last_success: Some(1),
        }]);
        assert_eq!(line(&fine, true).text, "Scry – alles in Ordnung");
        let mut waiting = fine.clone();
        waiting.summary.unknown = 1;
        assert_eq!(line(&waiting, true).text, "Scry – 1 unbekannt");
        assert!(line(&StatusSnapshot::default(), true).empty);
    }
}
