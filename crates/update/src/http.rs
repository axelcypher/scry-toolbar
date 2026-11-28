//! The updater's HTTP client: `scry-net` (reqwest, certificates checked against the Windows
//! certificate store) with the rules of the updates on top.
//!
//! * Only `https://` addresses are requested.
//! * Redirects are never followed here; the updater follows the one to GitHub's storage itself
//!   ([`crate::release::storage_url`]).
//! * The token is sent as `Authorization: Bearer …` only to [`API_HOST`], marked sensitive and
//!   registered with `scry-net`, which removes it from every error.
//! * Every request names the API version, the accepted type and `scry/<version>` as user agent;
//!   a request has a deadline ([`REQUEST_DEADLINE`], or the one a download names), and bodies
//!   larger than the request's limit are not read.

use std::time::Duration;

use async_trait::async_trait;
use scry_net::{Http as NetHttp, HttpOptions, Method, RetryPolicy, header};

use crate::release::API_HOST;
use crate::updater::{Http, HttpRequest, HttpResponse, Problem};

/// Deadline of a request other than the installer's download.
pub const REQUEST_DEADLINE: Duration = Duration::from_secs(90);
/// The GitHub API version the requests name.
const API_VERSION: &str = "2022-11-28";

/// The updater's HTTP client.
#[derive(Debug, Clone)]
pub struct GithubHttp {
    net: NetHttp,
    user_agent: String,
    /// The host the token may be sent to ([`API_HOST`]; another one in tests).
    api_host: String,
    /// Plain `http://` is refused (allowed only in tests, against a local server).
    https_only: bool,
}

fn network(e: impl std::fmt::Display) -> Problem {
    Problem::new("network", e.to_string()).arg("detail", e)
}

impl GithubHttp {
    /// A client that identifies itself as `scry/<version>`.
    pub fn new(version: &str) -> Result<Self, Problem> {
        let options = HttpOptions {
            // The installer's download has its own, longer deadline (`download`); every other
            // request is cut off after `REQUEST_DEADLINE`.
            timeout: crate::updater::DOWNLOAD_DEADLINE,
            connect_timeout: Duration::from_secs(15),
            retry: RetryPolicy::NONE,
            follow_redirects: false,
            ..HttpOptions::default()
        };
        let base = "https://api.github.com/"
            .parse()
            .map_err(|e| Problem::new("network", format!("{e}")))?;
        let net = NetHttp::new("GitHub", base, &options).map_err(network)?;
        Ok(Self {
            net,
            user_agent: format!("scry/{version}"),
            api_host: API_HOST.to_owned(),
            https_only: true,
        })
    }

    /// A client for tests against a local server: `api_host` gets the token, `http://` is
    /// allowed.
    #[cfg(test)]
    fn for_tests(api_host: &str) -> Self {
        let mut client = match Self::new("0.0.0-test") {
            Ok(c) => c,
            Err(e) => panic!("{e}"),
        };
        client.api_host = api_host.to_owned();
        client.https_only = false;
        client
    }

    async fn request(
        &self,
        request: &HttpRequest,
        deadline: Duration,
        progress: Option<&(dyn Fn(u64, Option<u64>) + Send + Sync)>,
    ) -> Result<HttpResponse, Problem> {
        let url = url::Url::parse(&request.url)
            .map_err(|e| Problem::new("network", format!("invalid address: {e}")))?;
        if self.https_only && url.scheme() != "https" {
            return Err(Problem::new(
                "network",
                "only https:// addresses are requested",
            ));
        }
        let to_api = url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(&self.api_host));
        let mut builder = self
            .net
            .request_url(Method::GET, url)
            .header(header::ACCEPT, request.accept.header())
            .header("X-GitHub-Api-Version", API_VERSION)
            .header(header::USER_AGENT, &self.user_agent);
        if let Some(etag) = &request.etag {
            builder = builder.header(header::IF_NONE_MATCH, etag);
        }
        if let Some(token) = request.token.as_ref().filter(|_| to_api) {
            builder = self
                .net
                .secret_header(
                    builder,
                    "authorization",
                    &format!("Bearer {}", token.expose()),
                )
                .map_err(network)?;
        }
        let response = match self.net.send(builder).await {
            Ok(r) => r,
            Err(e) => {
                return match e.http_status() {
                    // An answer: the updater decides what the status means.
                    Some(status) => Ok(HttpResponse {
                        status,
                        ..HttpResponse::default()
                    }),
                    None => Err(network(e)),
                };
            }
        };
        let status = response.status().as_u16();
        let text = |name: header::HeaderName| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let etag = text(header::ETAG);
        let location = text(header::LOCATION);
        if status != 200 {
            return Ok(HttpResponse {
                status,
                etag,
                location,
                body: Vec::new(),
            });
        }
        let body = tokio::time::timeout(deadline, read_body(response, request.max_size, progress))
            .await
            .map_err(|_| {
                Problem::new(
                    "network",
                    format!("the download took longer than {} s", deadline.as_secs()),
                )
            })??;
        Ok(HttpResponse {
            status,
            etag,
            location,
            body,
        })
    }
}

fn too_large(max: usize) -> Problem {
    Problem::new(
        "too-large",
        format!("the answer is larger than {} KiB", max / 1024),
    )
    .arg("max", max / 1024)
}

/// Reads a body chunk by chunk, stopping at `max` bytes.
async fn read_body(
    mut response: scry_net::Response,
    max: usize,
    progress: Option<&(dyn Fn(u64, Option<u64>) + Send + Sync)>,
) -> Result<Vec<u8>, Problem> {
    let total = response.content_length();
    if total.is_some_and(|n| n > max as u64) {
        return Err(too_large(max));
    }
    let mut body = Vec::with_capacity(total.map_or(0, |n| n as usize));
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if body.len() + chunk.len() > max {
            return Err(too_large(max));
        }
        body.extend_from_slice(&chunk);
        if let Some(p) = progress {
            p(body.len() as u64, total);
        }
    }
    Ok(body)
}

#[async_trait]
impl Http for GithubHttp {
    async fn get(&self, request: &HttpRequest) -> Result<HttpResponse, Problem> {
        tokio::time::timeout(
            REQUEST_DEADLINE,
            self.request(request, REQUEST_DEADLINE, None),
        )
        .await
        .map_err(|_| {
            Problem::new(
                "network",
                format!("no answer within {} s", REQUEST_DEADLINE.as_secs()),
            )
        })?
    }

    async fn download(
        &self,
        request: &HttpRequest,
        deadline: Duration,
        progress: &(dyn Fn(u64, Option<u64>) + Send + Sync),
    ) -> Result<HttpResponse, Problem> {
        tokio::time::timeout(deadline, self.request(request, deadline, Some(progress)))
            .await
            .map_err(|_| {
                Problem::new(
                    "network",
                    format!("the download took longer than {} s", deadline.as_secs()),
                )
            })?
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Mutex;

    use scry_secrets::SecretString;
    use wiremock::matchers::{header, header_exists, method, path};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    use super::*;
    use crate::updater::Accept;

    fn request(url: String, token: bool) -> HttpRequest {
        HttpRequest {
            url,
            etag: None,
            accept: Accept::Binary,
            token: token.then(|| SecretString::new("github_pat_secret")),
            max_size: 1024,
        }
    }

    fn authorization(r: &Request) -> Option<String> {
        r.headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    }

    #[tokio::test]
    async fn the_token_goes_to_the_api_host_only() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .mount(&server)
            .await;
        let port = server.address().port();
        let client = GithubHttp::for_tests("127.0.0.1");
        let api = client
            .get(&request(format!("http://127.0.0.1:{port}/api"), true))
            .await
            .unwrap();
        assert_eq!((api.status, api.body.as_slice()), (200, b"ok".as_slice()));
        // Another host (the same server under another name) gets no token.
        let storage = client
            .get(&request(format!("http://localhost:{port}/storage"), true))
            .await
            .unwrap();
        assert_eq!(storage.status, 200);
        let seen = server.received_requests().await.unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(
            authorization(&seen[0]).as_deref(),
            Some("Bearer github_pat_secret")
        );
        assert_eq!(authorization(&seen[1]), None);
        for r in &seen {
            let h = |n: &str| {
                r.headers
                    .get(n)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned)
            };
            assert_eq!(h("accept").as_deref(), Some("application/octet-stream"));
            assert_eq!(h("x-github-api-version").as_deref(), Some(API_VERSION));
            assert_eq!(h("user-agent").as_deref(), Some("scry/0.0.0-test"));
        }
    }

    #[tokio::test]
    async fn redirects_are_returned_not_followed() {
        let server = MockServer::start().await;
        Mock::given(path("/asset"))
            .respond_with(
                ResponseTemplate::new(302)
                    .insert_header("location", "https://objects.githubusercontent.com/x"),
            )
            .mount(&server)
            .await;
        let client = GithubHttp::for_tests("127.0.0.1");
        let r = client
            .get(&request(format!("{}/asset", server.uri()), true))
            .await
            .unwrap();
        assert_eq!(r.status, 302);
        assert_eq!(
            r.location.as_deref(),
            Some("https://objects.githubusercontent.com/x")
        );
        assert!(r.body.is_empty());
    }

    #[tokio::test]
    async fn statuses_etags_and_limits() {
        let server = MockServer::start().await;
        Mock::given(path("/list"))
            .and(header("if-none-match", "\"e1\""))
            .respond_with(ResponseTemplate::new(304))
            .mount(&server)
            .await;
        Mock::given(path("/list"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("etag", "\"e1\"")
                    .set_body_string("[]"),
            )
            .mount(&server)
            .await;
        Mock::given(path("/missing"))
            .respond_with(ResponseTemplate::new(404).set_body_string("{\"message\":\"Not Found\"}"))
            .mount(&server)
            .await;
        Mock::given(path("/big"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0u8; 4096]))
            .mount(&server)
            .await;
        let client = GithubHttp::for_tests("127.0.0.1");
        let mut list = request(format!("{}/list", server.uri()), false);
        list.accept = Accept::Json;
        let first = client.get(&list).await.unwrap();
        assert_eq!((first.status, first.etag.as_deref()), (200, Some("\"e1\"")));
        list.etag = first.etag;
        assert_eq!(client.get(&list).await.unwrap().status, 304);
        let missing = client
            .get(&request(format!("{}/missing", server.uri()), false))
            .await
            .unwrap();
        assert_eq!(missing.status, 404);
        let big = client
            .get(&request(format!("{}/big", server.uri()), false))
            .await;
        assert_eq!(big.unwrap_err().code, "too-large");
        // The progress is reported while a download is read.
        let seen = Mutex::new(Vec::new());
        let mut download = request(format!("{}/list", server.uri()), false);
        download.max_size = 10;
        let r = client
            .download(&download, Duration::from_secs(5), &|done, total| {
                seen.lock().unwrap().push((done, total));
            })
            .await
            .unwrap();
        assert_eq!(r.body, b"[]");
        assert_eq!(seen.lock().unwrap().last(), Some(&(2, Some(2))));
    }

    #[tokio::test]
    async fn only_https_is_requested_and_errors_carry_no_token() {
        let client = GithubHttp::new("1.0.0").unwrap();
        let e = client
            .get(&request("http://api.github.com/x".into(), true))
            .await
            .unwrap_err();
        assert!(e.message.contains("https"), "{e:?}");
        // A server that is not there: the error names no token.
        let local = GithubHttp::for_tests("127.0.0.1");
        let e = local
            .get(&request("http://127.0.0.1:9/x".into(), true))
            .await
            .unwrap_err();
        assert_eq!(e.code, "network");
        assert!(!format!("{e:?}").contains("github_pat_secret"));
    }

    #[tokio::test]
    async fn a_token_with_line_breaks_is_refused() {
        let server = MockServer::start().await;
        Mock::given(header_exists("authorization"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let client = GithubHttp::for_tests("127.0.0.1");
        let mut r = request(format!("{}/x", server.uri()), false);
        r.token = Some(SecretString::new("bad\ntoken"));
        let e = client.get(&r).await.unwrap_err();
        assert!(!e.message.contains("bad\ntoken"), "{e:?}");
    }
}
