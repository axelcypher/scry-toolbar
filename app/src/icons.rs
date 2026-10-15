//! The `scry-icon` protocol: shell icons of files, programs and apps for the user interface.
//!
//! The web view loads `http://scry-icon.localhost/?s=<pixels>&t=<target>`; `target` is a local
//! path or an Apps folder entry (`shell:AppsFolder\…`). Network paths are refused: asking the
//! shell for the icon of `\\host\share\x.exe` would make Windows connect to that host with the
//! user's credentials.

use std::sync::Arc;

use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::state::AppState;

pub const SCHEME: &str = "scry-icon";
const DEFAULT_SIZE: u32 = 32;
const MAX_TARGET_LEN: usize = 2048;

/// Whether the shell may be asked for the icon of `target`: an absolute path on a drive
/// (`C:\…`) or an entry of the Apps folder.
pub fn allowed_target(target: &str) -> bool {
    if target.len() > MAX_TARGET_LEN || target.contains('\0') {
        return false;
    }
    if target.len() > 17 && target[..17].eq_ignore_ascii_case(r"shell:AppsFolder\") {
        let rest = &target[17..];
        return !rest.contains("..") && (!rest.contains(['\\', '/']) || rest.starts_with('{'));
    }
    let b = target.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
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
    let Some((target, size)) = parse(&request.uri().to_string()) else {
        responder.respond(status(StatusCode::BAD_REQUEST));
        return;
    };
    let state = ctx.app_handle().state::<Arc<AppState>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let response = match state.icons.as_ref().map(|i| i.png(&target, size)) {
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
        ] {
            assert!(allowed_target(ok), "{ok}");
        }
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
