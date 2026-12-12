//! Settings of the automatic updates (`[update]`).
//!
//! The update logic itself (which release is offered, download, checks, installation) lives in
//! `scry-update`; see `docs/configuration.md`, `[update]`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Shortest accepted `interval_hours`.
pub const MIN_UPDATE_INTERVAL_HOURS: u32 = 1;
/// Longest accepted `interval_hours` (30 days).
pub const MAX_UPDATE_INTERVAL_HOURS: u32 = 720;

/// Which releases are offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateChannel {
    /// Releases only.
    #[default]
    Stable,
    /// Releases and prereleases (release candidates such as `0.2.0-rc.1`; test builds are never
    /// offered).
    Prerelease,
}

impl std::fmt::Display for UpdateChannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Stable => "stable",
            Self::Prerelease => "prerelease",
        })
    }
}

/// Automatic updates: Scry looks for a new release on GitHub and installs it only after you
/// confirm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Update {
    /// Look for a new version of Scry about a minute after the start and then every
    /// `interval_hours` (an HTTPS request to api.github.com). "Check now" in the settings looks
    /// on request also when this is off.
    pub enabled: bool,
    /// Which releases are offered: `stable` (releases only) or `prerelease` (also release
    /// candidates such as `0.2.0-rc.1`). Test builds are never offered.
    pub channel: UpdateChannel,
    /// Hours between checks (1–720).
    #[schemars(range(min = 1, max = 720))]
    pub interval_hours: u32,
}

impl Default for Update {
    fn default() -> Self {
        Self {
            enabled: true,
            channel: UpdateChannel::Stable,
            interval_hours: 6,
        }
    }
}

impl Update {
    /// The check interval in seconds, clamped to the accepted range.
    pub fn interval_secs(&self) -> u64 {
        u64::from(
            self.interval_hours
                .clamp(MIN_UPDATE_INTERVAL_HOURS, MAX_UPDATE_INTERVAL_HOURS),
        ) * 3600
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interval_is_clamped() {
        let zero = Update {
            interval_hours: 0,
            ..Update::default()
        };
        assert_eq!(zero.interval_secs(), 3600);
        assert_eq!(Update::default().interval_secs(), 6 * 3600);
        let long = Update {
            interval_hours: 10_000,
            ..Update::default()
        };
        assert_eq!(long.interval_secs(), 720 * 3600);
    }
}
