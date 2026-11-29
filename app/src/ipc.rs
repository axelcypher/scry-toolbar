//! The IPC server: `scryctl` (and through it the Tessera bar) asks the running Scry over the
//! per-user named pipe of `scry-ipc`.

use std::sync::Arc;

use scry_ipc::{Handler, Request, Response, StatusReport};
use tauri::{AppHandle, Manager};
use tokio_util::sync::CancellationToken;

use crate::commands_app::{self, AppCommand};
use crate::launcher::{self, ShowReason};
use crate::reload::{self, Outcome, Source};
use crate::state::AppState;
use crate::status::StatusLine;

/// Starts the server; it ends with `cancel` (when Scry exits). A failure (another Scry of this
/// user serves the pipe, or a foreign process took its name) is logged: Scry works without it.
pub fn start(app: &AppHandle, cancel: CancellationToken) {
    let handler = Arc::new(AppHandler { app: app.clone() });
    tauri::async_runtime::spawn(async move {
        if let Err(e) = scry_ipc::serve(handler, cancel).await {
            tracing::error!(error = %e, "IPC unavailable: scryctl and the Tessera bar cannot reach Scry");
        }
    });
}

struct AppHandler {
    app: AppHandle,
}

#[async_trait::async_trait]
impl Handler for AppHandler {
    async fn handle(&self, request: Request) -> Response {
        let state = self.app.state::<Arc<AppState>>().inner().clone();
        let german = crate::appearance::ui_state(&state).language == "de";
        // The kind only: a query given to `show` may be a question to an AI tool.
        tracing::debug!(request = request.kind(), "IPC request");
        match request {
            Request::Ping => Response::Pong {
                version: scry_common::version::VERSION.to_owned(),
                protocol: scry_ipc::PROTOCOL_VERSION,
                build: scry_common::version::build(),
            },
            Request::Status => Response::Status(report(
                &crate::status::line(&state.status.snapshot(), german),
                german,
            )),
            Request::Show { query } => {
                let handle = self.app.clone();
                match self.app.run_on_main_thread(move || {
                    launcher::show(&handle, ShowReason::Explicit, query);
                }) {
                    Ok(()) => Response::Ok { message: None },
                    Err(e) => Response::error("failed", e.to_string()),
                }
            }
            Request::Settings { section } => {
                match commands_app::run_app_command(&self.app, AppCommand::Settings(section)) {
                    Ok(_) => Response::Ok { message: None },
                    Err(e) => Response::error("failed", e),
                }
            }
            Request::SecretsChanged => {
                if let Some(vault) = state.secrets().vault() {
                    vault.clear().await;
                }
                Response::Ok { message: None }
            }
            Request::Reload => {
                let app = self.app.clone();
                let state = state.clone();
                let outcome = tauri::async_runtime::spawn_blocking(move || {
                    reload::reload_from_disk(&app, &state, Source::Command)
                })
                .await;
                let language = if german { "de" } else { "en" };
                match outcome {
                    Ok(o @ (Outcome::Applied(_) | Outcome::Unchanged)) => Response::Ok {
                        message: Some(commands_app::reload_message(language, &o)),
                    },
                    Ok(o) => {
                        Response::error("reload-failed", commands_app::reload_message(language, &o))
                    }
                    Err(e) => Response::error("failed", e.to_string()),
                }
            }
        }
    }
}

fn health(h: scry_status::Health) -> scry_ipc::Health {
    match h {
        scry_status::Health::Ok => scry_ipc::Health::Ok,
        scry_status::Health::Unknown => scry_ipc::Health::Unknown,
        scry_status::Health::Degraded => scry_ipc::Health::Degraded,
        scry_status::Health::Down => scry_ipc::Health::Down,
    }
}

/// The status line as the protocol sends it, with the short form for a status bar.
pub fn report(line: &StatusLine, german: bool) -> StatusReport {
    let problems = line.degraded + line.down;
    let short = match (line.empty, problems, line.unknown, german) {
        (true, _, _, true) => "keine Systeme".to_owned(),
        (true, _, _, false) => "no systems".to_owned(),
        (false, 0, 0, _) => "OK".to_owned(),
        (false, 0, n, true) => format!("{n} unbekannt"),
        (false, 0, n, false) => format!("{n} unknown"),
        (false, 1, _, true) => "1 Störung".to_owned(),
        (false, n, _, true) => format!("{n} Störungen"),
        (false, 1, _, false) => "1 problem".to_owned(),
        (false, n, _, false) => format!("{n} problems"),
    };
    StatusReport {
        empty: line.empty,
        worst: line.worst.map(health),
        ok: line.ok,
        degraded: line.degraded,
        down: line.down,
        unknown: line.unknown,
        problems: line
            .problems
            .iter()
            .map(|p| scry_ipc::Problem {
                source: p.source.clone(),
                title: p.title.clone(),
                health: health(p.health),
                detail: p.detail.clone(),
            })
            .collect(),
        text: line.text.clone(),
        short,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Problem;

    fn line(ok: usize, degraded: usize, down: usize, unknown: usize) -> StatusLine {
        StatusLine {
            empty: ok + degraded + down + unknown == 0,
            worst: None,
            ok,
            degraded,
            down,
            unknown,
            problems: vec![Problem {
                source: "pve".into(),
                title: "node pve1".into(),
                health: scry_status::Health::Down,
                detail: Some("unreachable".into()),
            }],
            text: "Scry – x".into(),
        }
    }

    #[test]
    fn the_short_form_fits_a_status_bar() {
        assert_eq!(report(&line(3, 0, 0, 0), true).short, "OK");
        assert_eq!(report(&line(3, 1, 1, 2), true).short, "2 Störungen");
        assert_eq!(report(&line(3, 0, 1, 0), false).short, "1 problem");
        assert_eq!(report(&line(3, 0, 0, 2), true).short, "2 unbekannt");
        assert_eq!(report(&line(0, 0, 0, 0), false).short, "no systems");
        let r = report(&line(1, 0, 1, 0), false);
        assert_eq!(r.problems[0].health, scry_ipc::Health::Down);
        assert_eq!(r.problems[0].detail.as_deref(), Some("unreachable"));
    }
}
