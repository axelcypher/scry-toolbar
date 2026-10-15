//! Icons of services that are web images (`[[integrations.services]] icon = "https://…"`).
//!
//! The web views load no image from the network (their CSP allows `img-src` only from Scry and
//! `data:`), so a sanitised AI answer or preview that slipped an image through could not make
//! the launcher fetch it. The icon of a service is fetched by the backend instead and served
//! through the `scry-icon` protocol as `http://scry-icon.localhost/remote?u=<address>`. Only
//! an address that is the icon of an enabled service in the active configuration is fetched;
//! any other is refused. The fetch has no cookies, no referrer and a size limit, and only
//! images (PNG, JPEG, GIF, WebP, ICO, SVG) are served, with a CSP of their own and no type
//! sniffing. Fetched icons are kept in memory; a failed one is tried again after a while.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use scry_config::{Config, HttpUrl, Tls};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};
use url::Url;

use crate::state::AppState;

/// Path of remote icons in the `scry-icon` protocol.
pub const PATH: &str = "/remote";
/// Largest icon served.
pub const MAX_BYTES: usize = 1 << 20;
/// Most icons kept in memory.
const CACHE_MAX: usize = 128;
/// How long a failed icon is not asked for again.
const RETRY_AFTER: Duration = Duration::from_secs(600);
const TIMEOUT: Duration = Duration::from_secs(8);

/// The address a request of the protocol asks for: `…/remote?u=<https address>`.
pub fn parse(uri: &str) -> Option<String> {
    let url = Url::parse(uri).ok()?;
    if url.path() != PATH {
        return None;
    }
    let address = url
        .query_pairs()
        .find(|(k, _)| k == "u")
        .map(|(_, v)| v.into_owned())?;
    let target = Url::parse(&address).ok()?;
    (target.scheme() == "https"
        && target.username().is_empty()
        && target.password().is_none()
        && target.host_str().is_some_and(|h| !h.is_empty()))
    .then_some(address)
}

/// The TLS settings to fetch `address` with, if it is the icon of an enabled service: those of
/// the service when the icon lies on the service's own origin, the defaults otherwise.
pub fn allowed(config: &Config, address: &str) -> Option<Tls> {
    let service = config
        .integrations
        .services
        .iter()
        .find(|s| s.enabled && s.icon.as_deref() == Some(address))?;
    let same_origin =
        Url::parse(address).is_ok_and(|u| u.origin() == service.url.as_url().origin());
    Some(if same_origin {
        service.tls.clone()
    } else {
        Tls::default()
    })
}

/// The image type of `bytes` by their first bytes; anything else is not served.
pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"\x00\x00\x01\x00") {
        Some("image/x-icon")
    } else {
        // SVG: text that starts (after a BOM, white space, an XML declaration or comments) with
        // markup and has an `<svg` element near the beginning.
        let head = &bytes[..bytes.len().min(4096)];
        let text = String::from_utf8_lossy(head);
        let text = text
            .trim_start_matches('\u{feff}')
            .trim_start()
            .to_ascii_lowercase();
        let html = text.starts_with("<!doctype html") || text.starts_with("<html");
        (text.starts_with('<') && !html && text.contains("<svg")).then_some("image/svg+xml")
    }
}

/// A fetched icon, or when fetching it failed.
#[derive(Clone)]
enum Cached {
    Icon(Arc<Vec<u8>>, &'static str),
    Failed(Instant),
}

/// The icons fetched so far (in memory only).
#[derive(Default)]
pub struct RemoteIcons {
    cache: Mutex<HashMap<String, Cached>>,
}

impl std::fmt::Debug for RemoteIcons {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteIcons").finish_non_exhaustive()
    }
}

impl RemoteIcons {
    /// The icon at `address` (fetched with `tls` unless it is kept): bytes and type, or why not.
    pub async fn get(
        &self,
        address: &str,
        tls: Tls,
    ) -> Result<(Arc<Vec<u8>>, &'static str), String> {
        match self.cache.lock().get(address).cloned() {
            Some(Cached::Icon(bytes, kind)) => return Ok((bytes, kind)),
            Some(Cached::Failed(at)) if at.elapsed() < RETRY_AFTER => {
                return Err("the icon could not be fetched a moment ago".to_owned());
            }
            _ => {}
        }
        let fetched = fetch(address, tls).await;
        let mut cache = self.cache.lock();
        if cache.len() >= CACHE_MAX {
            cache.clear();
        }
        match fetched {
            Ok((bytes, kind)) => {
                let bytes = Arc::new(bytes);
                cache.insert(address.to_owned(), Cached::Icon(bytes.clone(), kind));
                Ok((bytes, kind))
            }
            Err(e) => {
                cache.insert(address.to_owned(), Cached::Failed(Instant::now()));
                Err(e)
            }
        }
    }
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    let mut r = Response::new(Vec::new());
    *r.status_mut() = code;
    r
}

/// Answers a request for a web icon of the `scry-icon` protocol: fetched by the backend if the
/// address is a service's icon, refused otherwise.
pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let uri = request.uri().to_string();
    let state = ctx.app_handle().state::<Arc<AppState>>().inner().clone();
    let target = catch_unwind(AssertUnwindSafe(|| {
        let address = parse(&uri)?;
        let tls = allowed(&state.config(), &address)?;
        Some((address, tls))
    }))
    .ok()
    .flatten();
    let Some((address, tls)) = target else {
        responder.respond(status(StatusCode::FORBIDDEN));
        return;
    };
    tauri::async_runtime::spawn(async move {
        let response = match state.remote_icons.get(&address, tls).await {
            Ok((bytes, kind)) => {
                let mut r = Response::new(bytes.as_ref().clone());
                let headers = r.headers_mut();
                headers.insert(header::CONTENT_TYPE, header::HeaderValue::from_static(kind));
                headers.insert(
                    header::CACHE_CONTROL,
                    header::HeaderValue::from_static("max-age=86400"),
                );
                headers.insert(
                    header::X_CONTENT_TYPE_OPTIONS,
                    header::HeaderValue::from_static("nosniff"),
                );
                // Opened as a page of its own (an SVG), it can neither run nor load anything.
                headers.insert(
                    header::CONTENT_SECURITY_POLICY,
                    header::HeaderValue::from_static(
                        "default-src 'none'; style-src 'unsafe-inline'; sandbox",
                    ),
                );
                r
            }
            Err(e) => {
                tracing::debug!(error = %e, "no web icon");
                status(StatusCode::NOT_FOUND)
            }
        };
        responder.respond(response);
    });
}

async fn fetch(address: &str, tls: Tls) -> Result<(Vec<u8>, &'static str), String> {
    let url: HttpUrl = address.parse().map_err(|e| format!("{e}"))?;
    let options = scry_net::HttpOptions {
        timeout: TIMEOUT,
        tls,
        retry: scry_net::RetryPolicy::NONE,
        follow_redirects: true,
        ..scry_net::HttpOptions::default()
    };
    let http = scry_net::Http::new("icon", url.clone(), &options).map_err(|e| e.to_string())?;
    let (bytes, _) = http
        .body(http.request_url(scry_net::Method::GET, url.into_url()))
        .await
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err(format!("the icon is larger than {} KiB", MAX_BYTES >> 10));
    }
    let kind = image_type(&bytes).ok_or_else(|| "the address is not an image".to_owned())?;
    Ok((bytes, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_name_an_https_address() {
        let ok = format!(
            "http://scry-icon.localhost/remote?u={}",
            url::form_urlencoded::byte_serialize(b"https://cdn.example.internal/a.svg?x=1")
                .collect::<String>()
        );
        assert_eq!(
            parse(&ok).as_deref(),
            Some("https://cdn.example.internal/a.svg?x=1")
        );
        for bad in [
            "http://scry-icon.localhost/remote?u=http%3A%2F%2Fexample.internal%2Fa.png",
            "http://scry-icon.localhost/remote?u=file%3A%2F%2F%2FC%3A%2Fx.png",
            "http://scry-icon.localhost/remote?u=https%3A%2F%2Fme%3Apw%40example.internal%2Fa.png",
            "http://scry-icon.localhost/remote",
            "http://scry-icon.localhost/other?u=https%3A%2F%2Fexample.internal%2Fa.png",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_icons_of_enabled_services_are_fetched() {
        let config = scry_config::load_str(
            r#"
[[integrations.services]]
name = "photos"
url = "https://photos.example.internal"
icon = "https://photos.example.internal/favicon.png"
tls = { fingerprint_sha256 = "ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB" }

[[integrations.services]]
name = "wiki"
url = "https://wiki.example.internal"
icon = "https://cdn.example.internal/wiki.svg"

[[integrations.services]]
name = "old"
enabled = false
url = "https://old.example.internal"
icon = "https://cdn.example.internal/old.svg"
"#,
        )
        .config;
        // On the service's own origin: with the service's TLS settings.
        let tls = allowed(&config, "https://photos.example.internal/favicon.png").unwrap();
        assert_eq!(
            tls.fingerprint_sha256.as_deref(),
            Some("ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB")
        );
        let tls = allowed(&config, "https://cdn.example.internal/wiki.svg").unwrap();
        assert_eq!(tls, Tls::default());
        assert!(allowed(&config, "https://cdn.example.internal/old.svg").is_none());
        assert!(allowed(&config, "https://tracker.example.internal/pixel.png").is_none());
    }

    #[test]
    fn only_images_are_served() {
        assert_eq!(image_type(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(image_type(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(image_type(b"GIF89a.."), Some("image/gif"));
        assert_eq!(image_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(
            image_type(b"\x00\x00\x01\x00\x01\x00"),
            Some("image/x-icon")
        );
        assert_eq!(
            image_type(b"\xef\xbb\xbf <?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            Some("image/svg+xml")
        );
        for other in [
            &b"<!doctype html><html><body>login</body></html>"[..],
            b"{\"error\":\"nope\"}",
            b"",
            b"plain <svg> mention",
            b"<html><body><svg/></body></html>",
        ] {
            assert_eq!(image_type(other), None);
        }
    }
}
