//! Media: Twitch (the followed channels that are live).

use std::path::Path;

use super::{AccessMode, EntryCheck, Validate};
use crate::load::Text;
use crate::types::Tls;

integration! {
    /// Twitch: the channels the signed-in account follows that are live now. Scry signs in with
    /// the device code flow (settings window, "Sign in to Twitch") and keeps the token in the
    /// Credential Manager under `scry/twitch/<name>`; the file holds no credential.
    pub struct TwitchConfig: "twitch" {
        /// Client ID of an application of your own on dev.twitch.tv (client type "Public").
        pub client_id: String,
        /// `streamlink.exe` for "Open in Streamlink"; found on PATH or in its default install
        /// folder when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-path" = "program"))]
        pub streamlink: Option<String>,
    }
}

/// Whether `id` looks like a Twitch client ID (letters and digits; Twitch issues 30).
pub fn valid_client_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

impl Validate for TwitchConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        // Twitch is not polled, changes nothing and has fixed public addresses.
        let unused = [
            ("poll_interval", self.poll_interval.is_some()),
            ("mode", self.mode != AccessMode::Full),
            ("tls", self.tls != Tls::default()),
        ];
        for (key, set) in unused {
            if set {
                check.warn_text(
                    key,
                    Text::coded(
                        "twitch-no-effect",
                        format!("{key} has no effect for Twitch; it is ignored"),
                    )
                    .arg("key", key),
                );
            }
        }
        if !valid_client_id(self.client_id.trim()) {
            check.error_text(
                "client_id",
                Text::coded(
                    "twitch-client-id",
                    "client_id must be the Client ID of a Twitch application (letters and digits, \
                     from dev.twitch.tv)",
                ),
            );
        }
        if let Some(program) = self.streamlink.as_deref().map(str::trim)
            && !program.is_empty()
        {
            let path = Path::new(program);
            let exe = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
            if !path.is_absolute() {
                check.warn_text(
                    "streamlink",
                    Text::coded(
                        "streamlink-path-relative",
                        format!("{program} is not a full path; Streamlink is looked for on PATH"),
                    )
                    .arg("path", program),
                );
            } else if !exe {
                check.warn_text(
                    "streamlink",
                    Text::coded(
                        "streamlink-path-not-exe",
                        format!(
                            "{program} is not a program (.exe); Streamlink is looked for on PATH"
                        ),
                    )
                    .arg("path", program),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::load::{Severity, load_str};

    #[test]
    fn an_entry_needs_a_client_id_and_takes_a_program() {
        let l = load_str(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"abc123def456\"\n\
             streamlink = 'C:\\Program Files\\Streamlink\\bin\\streamlink.exe'\n",
        );
        assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
        let t = &l.config.integrations.twitch[0];
        assert_eq!(t.client_id, "abc123def456");
        assert!(
            t.streamlink
                .as_deref()
                .is_some_and(|s| s.ends_with("streamlink.exe"))
        );

        let missing = load_str("[[integrations.twitch]]\nname = \"me\"\n");
        assert!(missing.config.integrations.twitch.is_empty());
        assert!(
            missing.diagnostics[0].message.contains("`client_id`"),
            "{}",
            missing.diagnostics[0].message
        );
    }

    #[test]
    fn fields_without_effect_are_reported() {
        let l = load_str(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"abc\"\npoll_interval = \"60s\"\n\
             mode = \"read-only\"\ntls = { insecure_skip_verify = true }\n",
        );
        assert_eq!(l.config.integrations.twitch.len(), 1);
        let d: Vec<_> = l
            .diagnostics
            .iter()
            .filter(|d| d.code == Some("twitch-no-effect"))
            .map(|d| d.path.as_str())
            .collect();
        assert_eq!(
            d,
            [
                "integrations.twitch[0].poll_interval",
                "integrations.twitch[0].mode",
                "integrations.twitch[0].tls"
            ]
        );
    }

    #[test]
    fn a_bad_client_id_skips_the_entry_and_a_bad_program_is_a_warning() {
        let l = load_str(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"not a client id\"\n\n\
             [[integrations.twitch]]\nname = \"you\"\nclient_id = \"abc\"\nstreamlink = \"streamlink.cmd\"\n\n\
             [[integrations.twitch]]\nname = \"them\"\nclient_id = \"abc\"\nstreamlink = 'C:\\tools\\streamlink.cmd'\n",
        );
        let names: Vec<_> = l
            .config
            .integrations
            .twitch
            .iter()
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(names, ["you", "them"]);
        let d: Vec<_> = l
            .diagnostics
            .iter()
            .map(|d| (d.severity, d.path.as_str(), d.code))
            .collect();
        assert_eq!(
            d,
            [
                (
                    Severity::Error,
                    "integrations.twitch[0].client_id",
                    Some("twitch-client-id")
                ),
                (
                    Severity::Warning,
                    "integrations.twitch[1].streamlink",
                    Some("streamlink-path-relative")
                ),
                (
                    Severity::Warning,
                    "integrations.twitch[2].streamlink",
                    Some("streamlink-path-not-exe")
                ),
            ]
        );
    }
}
