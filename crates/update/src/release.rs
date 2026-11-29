//! The parts of the updates that need no network: version numbers and their order, which
//! release of the GitHub API's list is offered ([`select_release`]), the checksum file
//! ([`expected_sha256`]) and where downloads may come from ([`storage_url`]).

use std::cmp::Ordering;
use std::fmt;

use scry_config::UpdateChannel;
use serde::{Deserialize, Serialize};

/// The GitHub repository the releases come from.
pub const REPOSITORY: &str = "axelcypher/scry-toolbar";
/// The GitHub API address of the releases (newest first).
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/axelcypher/scry-toolbar/releases?per_page=30";
/// The web page of the releases (for manual downloads).
pub const RELEASES_PAGE: &str = "https://github.com/axelcypher/scry-toolbar/releases";
/// The page of a release starts with this.
pub const RELEASE_PAGE_PREFIX: &str = "https://github.com/axelcypher/scry-toolbar/releases/";
/// The browser address of an asset of a release starts with this (`<prefix><tag>/<file>`); it
/// ties the asset to its tag.
pub const DOWNLOAD_PREFIX: &str = "https://github.com/axelcypher/scry-toolbar/releases/download/";
/// The API address of an asset (`<prefix><id>`): assets are downloaded through it, so that a
/// token works for a private repository.
pub const ASSET_API_PREFIX: &str =
    "https://api.github.com/repos/axelcypher/scry-toolbar/releases/assets/";
/// The only host a token is sent to.
pub const API_HOST: &str = "api.github.com";
/// The hosts GitHub redirects asset downloads to; no other redirect is followed.
pub const STORAGE_HOSTS: [&str; 3] = [
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "github-releases.githubusercontent.com",
];
/// The generic credential in the Windows Credential Manager that holds the token for the
/// releases (shared by all Latinum apps; the password is the token). Part of Scry's app list for
/// Castellan, see `scry_config::standard`.
pub const TOKEN_TARGET: &str = scry_config::standard::UPDATE_TOKEN_TARGET;
/// The checksum file of a release.
pub const CHECKSUM_FILE: &str = "SHA256SUMS.txt";
/// Largest answer of the releases API accepted.
pub const MAX_API_SIZE: usize = 4 * 1024 * 1024;
/// Largest checksum file accepted.
pub const MAX_CHECKSUM_SIZE: usize = 64 * 1024;
/// Largest installer accepted.
pub const MAX_INSTALLER_SIZE: usize = 512 * 1024 * 1024;
/// Release notes longer than this are cut (they are shown in a dialog).
pub const MAX_NOTES_LEN: usize = 8 * 1024;

/// A version number `major.minor.patch[-prerelease][+build]` (semantic versioning; build
/// metadata is ignored, a leading `v` is accepted).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// The prerelease identifiers (`rc.1` → `["rc", "1"]`; empty for a release).
    pub pre: Vec<String>,
}

impl Version {
    /// Parses `1.2.3`, `v1.2.3-rc.1` or `1.2.3+build`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let invalid = || format!("'{text}' is not a version number (major.minor.patch)");
        let t = text.trim();
        let t = t.strip_prefix('v').unwrap_or(t);
        let t = t.split_once('+').map_or(t, |(v, _)| v);
        let (core, pre) = t.split_once('-').map_or((t, None), |(c, p)| (c, Some(p)));
        let mut parts = core.split('.');
        let mut number = || -> Result<u64, String> {
            let p = parts.next().ok_or_else(invalid)?;
            if p.is_empty()
                || !p.bytes().all(|b| b.is_ascii_digit())
                || (p.len() > 1 && p.starts_with('0'))
            {
                return Err(invalid());
            }
            p.parse().map_err(|_| invalid())
        };
        let (major, minor, patch) = (number()?, number()?, number()?);
        if parts.next().is_some() {
            return Err(invalid());
        }
        let pre: Vec<String> = match pre {
            None => Vec::new(),
            Some(p) => {
                let ids: Vec<String> = p.split('.').map(str::to_owned).collect();
                if ids.iter().any(|i| {
                    i.is_empty() || !i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                }) {
                    return Err(invalid());
                }
                ids
            }
        };
        Ok(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    /// Whether this is a prerelease (`1.2.3-rc.1`).
    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre.join("."))?;
        }
        Ok(())
    }
}

/// Order of two prerelease identifiers: numbers numerically and below text, text by ASCII.
fn compare_identifier(a: &str, b: &str) -> Ordering {
    match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    }
}

impl Ord for Version {
    /// Semantic versioning precedence: a prerelease is older than its release.
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(&other.pre) {
                        let o = compare_identifier(a, b);
                        if o != Ordering::Equal {
                            return o;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Lower case hex of `bytes` (checksums).
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `url` is a page of Scry's releases on GitHub ([`RELEASES_PAGE`] or below it, without
/// whitespace or quotes): the only pages the updater shows or opens.
pub fn is_release_page(url: &str) -> bool {
    (url == RELEASES_PAGE || url.starts_with(RELEASE_PAGE_PREFIX))
        && !url.chars().any(|c| c.is_whitespace() || c == '"')
}

/// Whether `channel` offers a release that GitHub marks as a prerelease (`flagged`) or not, with
/// the version `version`: the stable channel offers neither a flagged release nor a version with
/// a prerelease label (`-rc.1`).
fn channel_offers(channel: UpdateChannel, flagged: bool, version: &Version) -> bool {
    channel == UpdateChannel::Prerelease || !(flagged || version.is_prerelease())
}

/// The name of the installer of a version (`Scry-0.2.0-windows-x64.msi`).
pub fn installer_name(version: &str) -> String {
    format!("Scry-{version}-windows-x64.msi")
}

/// The browser address of the file `file` of the release tagged `tag`.
pub fn download_url(tag: &str, file: &str) -> String {
    format!("{DOWNLOAD_PREFIX}{tag}/{file}")
}

/// Whether `url` is the API address of an asset of [`REPOSITORY`] (`<prefix><numeric id>`).
pub fn is_asset_api_url(url: &str) -> bool {
    url.strip_prefix(ASSET_API_PREFIX).is_some_and(|id| {
        !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
    })
}

/// The address a download may be redirected to: `https://` on one of [`STORAGE_HOSTS`], without
/// user name, password or another port. Anything else is `None` (not followed).
pub fn storage_url(location: &str) -> Option<url::Url> {
    let url = url::Url::parse(location).ok()?;
    let allowed = url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url
            .host_str()
            .is_some_and(|h| STORAGE_HOSTS.iter().any(|s| h.eq_ignore_ascii_case(s)));
    allowed.then_some(url)
}

/// A release that is newer than the running version.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReleaseInfo {
    /// The version (`0.2.0`).
    pub version: String,
    /// The tag (`v0.2.0`).
    pub tag: String,
    /// The title of the release.
    pub name: String,
    /// The release notes (Markdown, cut to [`MAX_NOTES_LEN`]).
    pub notes: String,
    /// The release's web page.
    pub page: String,
    /// When it was published (ISO 8601, as GitHub reports it).
    pub published_at: Option<String>,
    /// Whether GitHub marks it as a prerelease, or the version has a prerelease label (always
    /// `true` for such a version, see [`ReleaseInfo::is_genuine`]).
    pub prerelease: bool,
    /// The installer's file name.
    pub installer: String,
    /// The API address of the installer ([`ASSET_API_PREFIX`]).
    pub installer_url: String,
    /// Its size in bytes, as GitHub reports it.
    pub installer_size: u64,
    /// The API address of [`CHECKSUM_FILE`].
    pub checksums_url: String,
}

impl ReleaseInfo {
    /// Whether the release names exactly what [`select_release`] accepts: a normalized version,
    /// its tag `v<version>` (no second `v`, no build metadata), `prerelease` set for a version
    /// with a prerelease label, the installer [`installer_name`], two different asset addresses
    /// of the repository's API and a page of the repository. A release read back from the
    /// updater's state file (which every process of the user can write) is used only then.
    pub fn is_genuine(&self) -> bool {
        Version::parse(&self.version)
            .is_ok_and(|v| v.to_string() == self.version && (self.prerelease || !v.is_prerelease()))
            && self.tag == format!("v{}", self.version)
            && self.installer == installer_name(&self.version)
            && is_asset_api_url(&self.installer_url)
            && is_asset_api_url(&self.checksums_url)
            && self.installer_url != self.checksums_url
            && is_release_page(&self.page)
    }

    /// Whether `channel` offers this release to the running version `current`: it is genuine
    /// ([`Self::is_genuine`]), newer than `current`, and in the stable channel neither marked
    /// as a prerelease nor labelled as one. [`select_release`] picks only such a release; the
    /// updater checks the release it remembers with the same test before it offers or installs
    /// it.
    pub fn offered(&self, channel: UpdateChannel, current: &Version) -> bool {
        self.is_genuine()
            && Version::parse(&self.version)
                .is_ok_and(|v| v > *current && channel_offers(channel, self.prerelease, &v))
    }
}

/// A release in the GitHub API's answer (only the fields Scry reads).
#[derive(Debug, Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Debug, Deserialize)]
struct ApiAsset {
    name: String,
    /// The API address (downloads with `Accept: application/octet-stream`).
    #[serde(default)]
    url: String,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    /// `uploaded` once the file is complete.
    #[serde(default)]
    state: Option<String>,
}

/// Cuts `text` to at most `max` bytes at a character boundary.
fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// The newest release of the GitHub API's list (`GET /repos/{repo}/releases`) that the channel
/// offers and that is newer than `current`, or `None`.
///
/// Drafts are skipped; the stable channel skips releases GitHub marks as prereleases and versions
/// with a prerelease label. A release counts only with its tag exactly `v<version>` (a tag such
/// as `vv0.2.1` or `v0.2.1+build.7` is skipped), the installer [`installer_name`] and
/// [`CHECKSUM_FILE`], both uploaded completely to this release (their browser address names the
/// tag) and with an API address of the repository (a release whose files are still being
/// uploaded is offered at the next check). What it returns passes [`ReleaseInfo::offered`].
pub fn select_release(
    json: &[u8],
    channel: UpdateChannel,
    current: &Version,
) -> Result<Option<ReleaseInfo>, String> {
    let releases: Vec<ApiRelease> =
        serde_json::from_slice(json).map_err(|e| format!("unexpected answer from GitHub: {e}"))?;
    let mut best: Option<(Version, ReleaseInfo)> = None;
    for r in releases {
        if r.draft {
            continue;
        }
        let Some(text) = r.tag_name.strip_prefix('v') else {
            continue;
        };
        let Ok(version) = Version::parse(text) else {
            continue;
        };
        // The tag must be exactly `v<version>`: the installer checks the release with that test.
        if r.tag_name != format!("v{version}") || !channel_offers(channel, r.prerelease, &version) {
            continue;
        }
        if version <= *current || best.as_ref().is_some_and(|(b, _)| version <= *b) {
            continue;
        }
        let name = version.to_string();
        let installer = installer_name(&name);
        let asset = |file: &str| {
            let browser = download_url(&r.tag_name, file);
            r.assets.iter().find(|a| {
                a.name == file
                    && a.browser_download_url == browser
                    && is_asset_api_url(&a.url)
                    && a.state.as_deref().is_none_or(|s| s == "uploaded")
            })
        };
        let (Some(msi), Some(sums)) = (asset(&installer), asset(CHECKSUM_FILE)) else {
            continue;
        };
        let info = ReleaseInfo {
            version: name,
            tag: r.tag_name.clone(),
            name: r
                .name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| format!("Scry {version}")),
            notes: cut(r.body.as_deref().unwrap_or("").trim(), MAX_NOTES_LEN),
            page: if is_release_page(&r.html_url) {
                r.html_url.clone()
            } else {
                RELEASES_PAGE.to_owned()
            },
            published_at: r.published_at.clone(),
            prerelease: r.prerelease || version.is_prerelease(),
            installer,
            installer_url: msi.url.clone(),
            installer_size: msi.size,
            checksums_url: sums.url.clone(),
        };
        if !info.offered(channel, current) {
            continue;
        }
        best = Some((version, info));
    }
    Ok(best.map(|(_, info)| info))
}

/// The SHA-256 checksum `SHA256SUMS.txt` lists for `file` (lower case hex), or `None`.
///
/// The format is `sha256sum`'s: `<64 hex digits> <space><space or *><file name>` per line.
pub fn expected_sha256(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, rest) = line.trim().split_once(char::is_whitespace)?;
        let name = rest.trim_start().trim_start_matches('*').trim();
        (name == file && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(t: &str) -> Version {
        match Version::parse(t) {
            Ok(v) => v,
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn versions_parse_and_print() {
        assert_eq!(
            v("1.2.3"),
            Version {
                major: 1,
                minor: 2,
                patch: 3,
                pre: vec![]
            }
        );
        assert_eq!(v("v0.2.0-rc.1").to_string(), "0.2.0-rc.1");
        assert_eq!(v("1.0.0+build.5").to_string(), "1.0.0");
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.x",
            "1.2.3-",
            "1.2.3-a..b",
            "-1.2.3",
            "1.2.3-ä",
        ] {
            assert!(Version::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn versions_follow_semver_precedence() {
        let order = [
            "0.1.0",
            "0.1.1",
            "0.2.0-alpha",
            "0.2.0-alpha.1",
            "0.2.0-alpha.beta",
            "0.2.0-beta",
            "0.2.0-beta.2",
            "0.2.0-beta.11",
            "0.2.0-rc.1",
            "0.2.0",
            "0.10.0",
            "1.0.0",
        ];
        for w in order.windows(2) {
            assert!(v(w[0]) < v(w[1]), "{} < {}", w[0], w[1]);
        }
        assert_eq!(v("1.0.0+a").cmp(&v("1.0.0+b")), Ordering::Equal);
    }

    /// A release as the API lists it; `id` numbers its assets.
    pub(crate) fn release(
        tag: &str,
        prerelease: bool,
        draft: bool,
        assets: bool,
    ) -> serde_json::Value {
        let version = tag.trim_start_matches('v');
        let base = format!("{DOWNLOAD_PREFIX}{tag}/");
        let id = version.bytes().fold(7u64, |a, b| a * 31 + u64::from(b)) % 1_000_000;
        let assets = if assets {
            serde_json::json!([
                {"name": installer_name(version), "url": format!("{ASSET_API_PREFIX}{}", id * 10),
                 "browser_download_url": format!("{base}{}", installer_name(version)), "size": 100,
                 "state": "uploaded"},
                {"name": "SHA256SUMS.txt", "url": format!("{ASSET_API_PREFIX}{}", id * 10 + 1),
                 "browser_download_url": format!("{base}SHA256SUMS.txt"), "size": 2},
            ])
        } else {
            serde_json::json!([])
        };
        serde_json::json!({
            "tag_name": tag, "name": format!("Scry {version}"), "body": "Notes", "draft": draft,
            "prerelease": prerelease,
            "html_url": format!("https://github.com/{REPOSITORY}/releases/tag/{tag}"),
            "published_at": "2026-11-20T10:00:00Z", "assets": assets,
        })
    }

    fn select(list: &[serde_json::Value], channel: UpdateChannel, current: &str) -> Option<String> {
        let json = serde_json::to_vec(list).unwrap_or_default();
        match select_release(&json, channel, &v(current)) {
            Ok(r) => r.map(|r| r.version),
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn the_newest_release_of_the_channel_is_offered() {
        let list = [
            release("v0.3.0-rc.1", true, false, true),
            release("v0.2.1", false, false, true),
            release("v0.2.0", false, false, true),
            release("v0.4.0", false, true, true),   // a draft
            release("v0.3.5", false, false, false), // files missing
            release("nightly", true, false, true),  // not a version tag
            release("v0.3.1-beta", false, false, true), // a prerelease label without the flag
        ];
        assert_eq!(
            select(&list, UpdateChannel::Stable, "0.2.0").as_deref(),
            Some("0.2.1")
        );
        assert_eq!(
            select(&list, UpdateChannel::Prerelease, "0.2.0").as_deref(),
            Some("0.3.1-beta")
        );
        assert_eq!(select(&list, UpdateChannel::Stable, "0.2.1"), None);
        assert_eq!(select(&list, UpdateChannel::Stable, "0.9.0"), None);
        // The release of a prerelease that runs is newer.
        assert_eq!(
            select(
                &[release("v0.3.0", false, false, true)],
                UpdateChannel::Stable,
                "0.3.0-rc.1"
            )
            .as_deref(),
            Some("0.3.0")
        );
    }

    #[test]
    fn foreign_or_incomplete_assets_are_ignored() {
        let mut r = release("v0.2.1", false, false, true);
        r["assets"][0]["browser_download_url"] =
            "https://example.com/Scry-0.2.1-windows-x64.msi".into();
        assert_eq!(select(&[r], UpdateChannel::Stable, "0.2.0"), None);
        let mut r = release("v0.2.1", false, false, true);
        r["assets"][0]["url"] =
            "https://api.github.com/repos/someone/else/releases/assets/1".into();
        assert_eq!(select(&[r], UpdateChannel::Stable, "0.2.0"), None);
        // Still being uploaded.
        let mut r = release("v0.2.1", false, false, true);
        r["assets"][0]["state"] = "starter".into();
        assert_eq!(select(&[r], UpdateChannel::Stable, "0.2.0"), None);
    }

    #[test]
    fn only_genuine_releases_are_trusted() {
        let r = release("v0.2.1", false, false, true);
        let json = serde_json::to_vec(&[r]).unwrap_or_default();
        let Ok(Some(info)) = select_release(&json, UpdateChannel::Stable, &v("0.2.0")) else {
            panic!("offered")
        };
        assert!(info.is_genuine());
        let bad: [fn(&mut ReleaseInfo); 11] = [
            |r| r.installer = "..\\evil.msi".into(),
            |r| r.installer_url = "https://evil.example/Scry-0.2.1-windows-x64.msi".into(),
            |r| r.checksums_url = format!("{ASSET_API_PREFIX}12/../../x"),
            |r| r.checksums_url = r.installer_url.clone(),
            |r| r.tag = "v0.2.2".into(),
            |r| r.version = "0.2.1+x".into(),
            |r| r.page = "file:///C:/Windows/System32/cmd.exe".into(),
            |r| r.page = format!("{RELEASE_PAGE_PREFIX}tag/v0.2.1 \"x"),
            |r| r.installer_url = format!("{DOWNLOAD_PREFIX}v0.2.1/Scry-0.2.1-windows-x64.msi"),
            |r| r.tag = "vv0.2.1".into(),
            |r| r.tag = "v0.2.1+build.7".into(),
        ];
        for change in bad {
            let mut r = info.clone();
            change(&mut r);
            assert!(!r.is_genuine(), "{r:?}");
        }
        // An asset of another tag is not accepted for this release.
        let mut r = release("v0.2.1", false, false, true);
        r["assets"][0]["browser_download_url"] =
            format!("{DOWNLOAD_PREFIX}v0.1.0/Scry-0.2.1-windows-x64.msi").into();
        assert_eq!(select(&[r], UpdateChannel::Stable, "0.2.0"), None);
    }

    /// A tag other than exactly `v<version>` is skipped, even with the files of that version
    /// under it: installing would refuse it.
    #[test]
    fn tags_must_be_v_and_the_version() {
        for tag in ["v0.2.1+build.7", "vv0.2.1", "V0.2.1", "v0.2.1 ", "0.2.1"] {
            let mut r = release("v0.2.1", false, false, true);
            r["tag_name"] = tag.into();
            for asset in 0..2 {
                let url = r["assets"][asset]["browser_download_url"]
                    .as_str()
                    .unwrap_or_default()
                    .replace("/v0.2.1/", &format!("/{tag}/"));
                r["assets"][asset]["browser_download_url"] = url.into();
            }
            assert_eq!(
                select(&[r], UpdateChannel::Prerelease, "0.2.0"),
                None,
                "{tag:?}"
            );
        }
    }

    /// The installer and the state file test a release with [`ReleaseInfo::offered`]; whatever
    /// the selection picks passes it, and a prerelease is never offered in the stable channel,
    /// whatever its flag says.
    #[test]
    fn selection_and_offer_agree() {
        let current = v("0.2.0");
        for (tag, flagged) in [
            ("v0.2.1", false),
            ("v0.3.0-rc.1", true),
            ("v0.3.0-rc.1", false),
        ] {
            let json =
                serde_json::to_vec(&[release(tag, flagged, false, true)]).unwrap_or_default();
            for channel in [UpdateChannel::Stable, UpdateChannel::Prerelease] {
                match select_release(&json, channel, &current) {
                    Ok(Some(info)) => assert!(info.offered(channel, &current), "{tag} {channel:?}"),
                    Ok(None) => {}
                    Err(e) => panic!("{e}"),
                }
            }
        }
        let json =
            serde_json::to_vec(&[release("v0.3.0-rc.1", true, false, true)]).unwrap_or_default();
        let Ok(Some(mut pre)) = select_release(&json, UpdateChannel::Prerelease, &current) else {
            panic!("offered")
        };
        assert!(pre.prerelease && pre.offered(UpdateChannel::Prerelease, &current));
        assert!(!pre.offered(UpdateChannel::Stable, &current));
        assert!(
            !pre.offered(UpdateChannel::Prerelease, &v("0.3.0")),
            "not newer"
        );
        // A state file that calls the prerelease a release: not genuine, never offered.
        pre.prerelease = false;
        assert!(!pre.is_genuine());
        assert!(!pre.offered(UpdateChannel::Stable, &current));
        assert!(!pre.offered(UpdateChannel::Prerelease, &current));
        // A release flagged as a prerelease is offered in the prerelease channel only.
        let json = serde_json::to_vec(&[release("v0.2.1", true, false, true)]).unwrap_or_default();
        let Ok(Some(flagged)) = select_release(&json, UpdateChannel::Prerelease, &current) else {
            panic!("offered")
        };
        assert!(flagged.is_genuine() && !flagged.offered(UpdateChannel::Stable, &current));
    }

    #[test]
    fn only_release_pages_are_shown() {
        assert!(is_release_page(RELEASES_PAGE));
        assert!(is_release_page(
            "https://github.com/axelcypher/scry-toolbar/releases/tag/v0.2.0"
        ));
        assert!(!is_release_page(
            "https://github.com/axelcypher/scry-toolbar/releasesX"
        ));
        assert!(!is_release_page("https://evil.example/"));
        assert!(!is_release_page("file:///C:/Windows/System32/cmd.exe"));
        assert!(!is_release_page(
            "https://github.com/axelcypher/scry-toolbar/releases/tag/v1 \"x"
        ));
        assert!(!is_release_page(
            "https://github.com/axelcypher/scry-toolbar/releases/tag/v1\tx"
        ));
    }

    #[test]
    fn release_details_are_kept() {
        let mut r = release("v0.2.1", false, false, true);
        r["body"] = "x".repeat(MAX_NOTES_LEN + 10).into();
        let json = serde_json::to_vec(&[r]).unwrap_or_default();
        let Ok(Some(info)) = select_release(&json, UpdateChannel::Stable, &v("0.2.0")) else {
            panic!("offered")
        };
        assert_eq!(info.tag, "v0.2.1");
        assert_eq!(info.installer, "Scry-0.2.1-windows-x64.msi");
        assert!(is_asset_api_url(&info.installer_url));
        assert!(is_asset_api_url(&info.checksums_url));
        assert_ne!(info.installer_url, info.checksums_url);
        assert_eq!(info.installer_size, 100);
        assert_eq!(
            info.page,
            "https://github.com/axelcypher/scry-toolbar/releases/tag/v0.2.1"
        );
        assert!(info.notes.len() <= MAX_NOTES_LEN + '…'.len_utf8());
        assert!(
            select_release(
                b"{\"message\":\"API rate limit exceeded\"}",
                UpdateChannel::Stable,
                &v("0.2.0")
            )
            .is_err()
        );
    }

    #[test]
    fn checksums_are_found_by_file_name() {
        let hash = "A".repeat(64);
        let sums = format!(
            "{} *Scry-0.2.1-windows-x64.zip\n{hash}  Scry-0.2.1-windows-x64.msi\nbad Scry-0.2.2.msi\n",
            "b".repeat(64)
        );
        assert_eq!(
            expected_sha256(&sums, "Scry-0.2.1-windows-x64.msi"),
            Some("a".repeat(64))
        );
        assert_eq!(
            expected_sha256(&sums, "Scry-0.2.1-windows-x64.zip"),
            Some("b".repeat(64))
        );
        assert_eq!(expected_sha256(&sums, "Scry-0.2.2.msi"), None);
        assert_eq!(expected_sha256(&sums, "missing.msi"), None);
        // CRLF line ends, as the release script on Windows may write them.
        let crlf = format!("{hash}  Scry-0.2.1-windows-x64.msi\r\n");
        assert_eq!(
            expected_sha256(&crlf, "Scry-0.2.1-windows-x64.msi"),
            Some("a".repeat(64))
        );
    }

    #[test]
    fn redirects_go_only_to_github_storage_over_https() {
        for ok in [
            "https://objects.githubusercontent.com/github-production-release-asset/1?sig=x",
            "https://release-assets.githubusercontent.com/github-production-release-asset/1",
            "https://github-releases.githubusercontent.com/1/2",
        ] {
            assert!(storage_url(ok).is_some(), "{ok}");
        }
        for bad in [
            "http://objects.githubusercontent.com/x",
            "https://objects.githubusercontent.com.evil.example/x",
            "https://evil.example/objects.githubusercontent.com",
            "https://user:pw@objects.githubusercontent.com/x",
            "https://objects.githubusercontent.com:8443/x",
            "https://api.github.com/repos/axelcypher/scry-toolbar/releases/assets/1",
            "/relative",
            "",
        ] {
            assert!(storage_url(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn asset_api_addresses_are_recognised() {
        assert!(is_asset_api_url(&format!("{ASSET_API_PREFIX}123456")));
        assert!(!is_asset_api_url(ASSET_API_PREFIX));
        assert!(!is_asset_api_url(&format!("{ASSET_API_PREFIX}12a")));
        assert!(!is_asset_api_url(&format!("{ASSET_API_PREFIX}1/2")));
        assert!(!is_asset_api_url(
            "https://api.github.com/repos/x/y/releases/assets/1"
        ));
    }
}
