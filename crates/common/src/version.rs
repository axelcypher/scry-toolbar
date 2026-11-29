//! The version Scry shows to people: `X.Y.Z (build N)` for a build with a build number (test
//! builds and releases from the workflows), only `X.Y.Z` for a local build. The updater compares
//! the SemVer version alone and never sees the build number (docs/releasing.md).

/// The SemVer version of this build (`[workspace.package] version`, e.g. `0.2.0` or
/// `0.2.0-rc.1`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The build number embedded at build time from `SCRY_BUILD_NUMBER` (the workflows set it to
/// `git rev-list --count` of the commit built); `None` for a local build.
pub fn build() -> Option<u32> {
    build_number(option_env!("SCRY_BUILD_NUMBER"))
}

/// `X.Y.Z (build N)` for this build, or `X.Y.Z` for a local one.
pub fn label() -> String {
    version_label(VERSION, build())
}

/// Reads a build number: 1 to 65535 (the fourth field of a Windows file version). Unset, empty,
/// `0` or anything else counts as no number (a local build).
pub fn build_number(raw: Option<&str>) -> Option<u32> {
    raw.map(str::trim)
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| (1..=65535).contains(n))
}

/// `version (build N)`, exactly so (lower-case "build", also in German texts), or `version`
/// alone without a build number.
pub fn version_label(version: &str, build: Option<u32>) -> String {
    match build {
        Some(n) => format!("{version} (build {n})"),
        None => version.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_carries_the_build_number() {
        assert_eq!(version_label("0.6.0", Some(27)), "0.6.0 (build 27)");
        assert_eq!(
            version_label("0.6.0-rc.1", Some(712)),
            "0.6.0-rc.1 (build 712)"
        );
    }

    #[test]
    fn a_local_build_shows_the_version_only() {
        assert_eq!(version_label("0.6.0", None), "0.6.0");
        for raw in [
            None,
            Some(""),
            Some("0"),
            Some(" "),
            Some("x"),
            Some("-3"),
            Some("65536"),
        ] {
            assert_eq!(build_number(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn build_numbers_fit_a_windows_file_version() {
        assert_eq!(build_number(Some("1")), Some(1));
        assert_eq!(build_number(Some(" 42\n")), Some(42));
        assert_eq!(build_number(Some("65535")), Some(65535));
    }

    #[test]
    fn this_build_matches_the_environment_it_was_built_in() {
        // `cargo test` without SCRY_BUILD_NUMBER is a local build; with it, the label carries it.
        assert!(label().starts_with(VERSION));
        match build() {
            Some(n) => assert_eq!(label(), format!("{VERSION} (build {n})")),
            None => assert_eq!(label(), VERSION),
        }
    }
}
