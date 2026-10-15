//! The `scry-icon` protocol: shell icons of files, programs and apps for the user interface.
//!
//! The web view loads `http://scry-icon.localhost/?s=<pixels>&t=<target>`; `target` is a local
//! path or an Apps folder entry (`shell:AppsFolder\…`). Network paths are refused: asking the
//! shell for the icon of `\\host\share\x.exe` would make Windows connect to that host with the
//! user's credentials. Drives mapped to a network share are refused for the same reason (and
//! because a disconnected one would make the icon thread wait).
//!
//! Web images that services name as their icon are served under the same scheme by
//! `remote_icons` (`http://scry-icon.localhost/remote?u=<address>`); the web views load no image
//! from the network themselves.
//!
//! The handler runs inside a WebView2 callback, where a panic cannot unwind: it is caught and
//! answered with an error status instead.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::state::AppState;

pub const SCHEME: &str = "scry-icon";
const DEFAULT_SIZE: u32 = 32;
const MAX_TARGET_LEN: usize = 2048;
const APPS_FOLDER: &str = r"shell:AppsFolder\";

/// Whether the shell may be asked for the icon of `target`: an absolute path on a drive
/// (`C:\…`) or an entry of the Apps folder. Works on bytes: `target` may hold any characters.
pub fn allowed_target(target: &str) -> bool {
    let b = target.as_bytes();
    if b.len() > MAX_TARGET_LEN || b.contains(&0) {
        return false;
    }
    let prefix = APPS_FOLDER.as_bytes();
    if b.len() > prefix.len() && b[..prefix.len()].eq_ignore_ascii_case(prefix) {
        // The prefix is ASCII, so the rest starts at a character boundary.
        let rest = target.get(prefix.len()..).unwrap_or("");
        return !rest.contains("..") && (!rest.contains(['\\', '/']) || rest.starts_with('{'));
    }
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

/// Whether `target` lies on a drive mapped to a network share.
fn on_network_drive(target: &str) -> bool {
    let b = target.as_bytes();
    b.len() >= 2 && b[1] == b':' && scry_win::icons::is_network_drive(char::from(b[0]))
}

/// Target and size from a request URI.
pub fn parse(uri: &str) -> Option<(String, u32)> {
    let url = url::Url::parse(uri).ok()?;
    let mut target = None;
    let mut size = DEFAULT_SIZE;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "t" => target = Some(v.into_owned()),
            "s" => size = v.parse().unwrap_or(DEFAULT_SIZE),
            _ => {}
        }
    }
    let target = target?;
    allowed_target(&target).then_some((target, size))
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    let mut r = Response::new(Vec::new());
    *r.status_mut() = code;
    r
}

/// Answers a request of the protocol (off the main thread; the icon thread does the work).
pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let uri = request.uri().to_string();
    let parsed = catch_unwind(|| parse(&uri)).unwrap_or_else(|_| {
        tracing::error!("icon request could not be read");
        None
    });
    let Some((target, size)) = parsed.filter(|(t, _)| !on_network_drive(t)) else {
        responder.respond(status(StatusCode::BAD_REQUEST));
        return;
    };
    let state = ctx.app_handle().state::<Arc<AppState>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let rendered = catch_unwind(AssertUnwindSafe(|| {
            state.icons.as_ref().map(|i| i.png(&target, size))
        }))
        .unwrap_or_else(|_| Some(Err("the icon thread failed".to_owned())));
        let response = match rendered {
            Some(Ok(png)) => {
                let mut r = Response::new(png.as_ref().clone());
                r.headers_mut().insert(
                    header::CONTENT_TYPE,
                    header::HeaderValue::from_static("image/png"),
                );
                r.headers_mut().insert(
                    header::CACHE_CONTROL,
                    header::HeaderValue::from_static("max-age=86400"),
                );
                r
            }
            Some(Err(e)) => {
                tracing::debug!(error = %e, "no icon");
                status(StatusCode::NOT_FOUND)
            }
            None => status(StatusCode::SERVICE_UNAVAILABLE),
        };
        responder.respond(response);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_paths_and_app_entries() {
        for ok in [
            r"C:\Program Files\App\app.exe",
            r"d:/Games/x.lnk",
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
            r"shell:appsfolder\Microsoft.Windows.Explorer",
            r"shell:AppsFolder\{6D809377-6AF0-444B-8957-A3773F02200E}\Code\Code.exe",
            // Characters of several bytes around the 17th byte.
            r"C:\Users\Jörg\Bücher\Liste.pdf",
            r"C:\Daten\Äpfel_Öl.txt",
            "C:\\日本語のフォルダ\\ファイル.txt",
        ] {
            assert!(allowed_target(ok), "{ok}");
        }
        assert!(
            !allowed_target("shell:AppsFolderä\\x"),
            "a look-alike prefix"
        );
        for bad in [
            r"\\host.example.internal\share\x.exe",
            r"//host.example.internal/share/x.exe",
            r"\\?\UNC\host\share\x.exe",
            r"\\?\C:\x.exe",
            r"shell:Startup",
            r"shell:AppsFolder\..\..\x",
            "relative\\x.exe",
            "C:",
            "https://example.internal/x.png",
            "",
        ] {
            assert!(!allowed_target(bad), "{bad}");
        }
        assert!(!allowed_target(&format!(
            "C:\\{}",
            "a".repeat(MAX_TARGET_LEN)
        )));
    }

    #[test]
    fn parses_requests() {
        let t = r"C:\Program Files\App\app.exe";
        let uri = format!(
            "http://scry-icon.localhost/?s=48&t={}",
            url::form_urlencoded::byte_serialize(t.as_bytes()).collect::<String>()
        );
        assert_eq!(parse(&uri), Some((t.to_owned(), 48)));
        assert_eq!(
            parse("http://scry-icon.localhost/?t=C%3A%5Cx.exe"),
            Some((r"C:\x.exe".to_owned(), DEFAULT_SIZE))
        );
        assert_eq!(parse("http://scry-icon.localhost/?s=48"), None);
        assert_eq!(
            parse("http://scry-icon.localhost/?t=%5C%5Chost%5Cshare%5Cx.exe"),
            None
        );
    }
}
