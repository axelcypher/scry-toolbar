//! The navigation guard: no web view of Scry leaves Scry's own pages.
//!
//! The launcher shows text from outside: AI answers (from programs that read web pages) and
//! previews of notes and files. That text is sanitised and its links are plain text, so nothing
//! in it can navigate. Should anything slip through all the same, the guard cancels every
//! navigation of a web view to another origin: a foreign page can never take the place of the
//! always-on-top launcher. Addresses open only through the actions of results, in the default
//! browser (`Platform::open`).

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime};
use url::Url;

/// Host of the app's own pages on Windows (`http://tauri.localhost/…`); other platforms use
/// `tauri://localhost/…`.
const APP_HOST: &str = "tauri.localhost";

/// Whether a web view may navigate to `url`: the app's own pages, and in a development build
/// (`dev`) the pages of the development server. Pure, so it is tested without a window.
pub fn allowed(url: &Url, dev: Option<&Url>) -> bool {
    let own = match url.scheme() {
        "http" | "https" => url.host_str() == Some(APP_HOST) && url.port().is_none(),
        "tauri" => url.host_str() == Some("localhost"),
        _ => false,
    };
    own || dev.is_some_and(|d| matches!(d.scheme(), "http" | "https") && d.origin() == url.origin())
}

/// The plugin that applies [`allowed`] to every navigation of every web view.
pub fn guard<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("navigation-guard")
        .on_navigation(|webview, url| {
            let dev = if tauri::is_dev() {
                webview.config().build.dev_url.clone()
            } else {
                None
            };
            let ok = allowed(url, dev.as_ref());
            if !ok {
                // Only scheme and host: the address may carry text of an answer.
                tracing::warn!(
                    window = webview.label(),
                    scheme = url.scheme(),
                    host = url.host_str().unwrap_or(""),
                    "navigation away from Scry's pages blocked"
                );
            }
            ok
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn only_the_apps_own_pages() {
        for ok in [
            "http://tauri.localhost/",
            "http://tauri.localhost/index.html",
            "http://tauri.localhost/settings.html?page=ai#x",
            "https://tauri.localhost/index.html",
            "tauri://localhost/index.html",
        ] {
            assert!(allowed(&url(ok), None), "{ok}");
        }
        for bad in [
            "https://tracker.example.internal/phish",
            "http://tauri.localhost.example.internal/",
            "http://tauri.localhost:8080/",
            "http://user@example.internal/",
            "http://scry-icon.localhost/?t=C%3A%5Cx.exe",
            "http://localhost:5173/",
            "javascript:alert(1)",
            "data:text/html,<p>x</p>",
            "file:///C:/Windows/win.ini",
            "about:blank",
            "tauri://example.internal/",
        ] {
            assert!(!allowed(&url(bad), None), "{bad}");
        }
    }

    #[test]
    fn the_development_server_only_in_development() {
        let dev = url("http://localhost:5173");
        assert!(allowed(
            &url("http://localhost:5173/index.html"),
            Some(&dev)
        ));
        assert!(!allowed(&url("http://localhost:5174/"), Some(&dev)));
        assert!(!allowed(&url("https://localhost:5173/"), Some(&dev)));
        assert!(!allowed(&url("http://localhost:5173/"), None));
        // A development address that is no web page allows nothing.
        let odd = url("data:text/html,x");
        assert!(!allowed(&url("data:text/html,x"), Some(&odd)));
    }
}
