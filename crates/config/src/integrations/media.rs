//! Media: Twitch (the followed channels that are live).

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{AccessMode, EntryCheck, Validate};
use crate::load::Text;
use crate::types::Tls;

/// What opens a live channel (Enter, and each other way to open it that is set).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TwitchPlayer {
    /// The channel's page in the browser.
    #[default]
    Browser,
    /// Streamlink, in its player (the browser when Streamlink is not found).
    Streamlink,
    /// Cavea, started with `--kanal <channel>`; a running Cavea takes the channel over (the
    /// browser when Cavea is not found). Cavea shows the chat itself.
    Cavea,
}

/// The chat opened together with a channel (and by the action "Open chat").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TwitchChat {
    /// None with Enter; "Open chat" opens Twitch's chat window in the browser.
    #[default]
    None,
    /// Twitch's chat window in the browser.
    Browser,
    /// Chatterino: started with the channel; when it runs already, brought to the front with
    /// the channel name on the clipboard (it takes no channel from outside while it runs).
    Chatterino,
}

integration! {
    /// Twitch: the channels the signed-in account follows that are live now. Scry signs in with
    /// the device code flow (settings window, "Sign in to Twitch") and keeps the token in the
    /// Credential Manager under `scry/twitch/<name>`; the file holds no credential.
    pub struct TwitchConfig: "twitch" {
        /// Client ID of an application of your own on dev.twitch.tv (client type "Public"); not a
        /// secret. Empty: read from the Credential Manager entry of the standard path (Castellan
        /// fills it from Vault).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub client_id: Option<String>,
        /// What Enter (and Alt+1–9) opens: the browser, Streamlink or Cavea.
        #[serde(default, skip_serializing_if = "crate::integrations::media::is_default")]
        #[schemars(extend("default" = "browser"))]
        pub open_with: TwitchPlayer,
        /// What Ctrl+Enter opens; unset: the second action of the list.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub ctrl_enter: Option<TwitchPlayer>,
        /// What Shift+Enter opens; unset: the third action of the list.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub shift_enter: Option<TwitchPlayer>,
        /// What a click on the result opens; unset: the same as Enter.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub click: Option<TwitchPlayer>,
        /// What a middle click on the result opens; unset: nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub middle_click: Option<TwitchPlayer>,
        /// The chat opened together with the channel (not with Cavea, which shows it itself).
        #[serde(default, skip_serializing_if = "crate::integrations::media::is_default")]
        #[schemars(extend("default" = "none"))]
        pub chat: TwitchChat,
        /// `streamlink.exe`; found on PATH or in its default install folder when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-path" = "program"))]
        pub streamlink: Option<String>,
        /// `Cavea.exe`; found on PATH or in its default install folder when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-path" = "program"))]
        pub cavea: Option<String>,
        /// `chatterino.exe`; found on PATH or in its default install folder when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-path" = "program"))]
        pub chatterino: Option<String>,
    }
}

pub(crate) fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Warns about a program path that is not a full path to an `.exe` (it is then looked for).
fn check_program(check: &mut EntryCheck<'_, '_>, key: &'static str, program: Option<&str>) {
    let Some(program) = program.map(str::trim).filter(|p| !p.is_empty()) else {
        return;
    };
    let (relative, not_exe, name) = match key {
        "chatterino" => (
            "chatterino-path-relative",
            "chatterino-path-not-exe",
            "Chatterino",
        ),
        "cavea" => ("cavea-path-relative", "cavea-path-not-exe", "Cavea"),
        _ => (
            "streamlink-path-relative",
            "streamlink-path-not-exe",
            "Streamlink",
        ),
    };
    let path = Path::new(program);
    let exe = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !path.is_absolute() {
        check.warn_text(
            key,
            Text::coded(
                relative,
                format!("{program} is not a full path; {name} is looked for on PATH"),
            )
            .arg("path", program),
        );
    } else if !exe {
        check.warn_text(
            key,
            Text::coded(
                not_exe,
                format!("{program} is not a program (.exe); {name} is looked for on PATH"),
            )
            .arg("path", program),
        );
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
        // Blank like unset: the standard entry is read.
        if self
            .client_id
            .as_deref()
            .map(str::trim)
            .is_some_and(|id| !id.is_empty() && !valid_client_id(id))
        {
            check.error_text(
                "client_id",
                Text::coded(
                    "twitch-client-id",
                    "client_id must be the Client ID of a Twitch application (letters and digits, \
                     from dev.twitch.tv)",
                ),
            );
        }
        check_program(check, "streamlink", self.streamlink.as_deref());
        check_program(check, "cavea", self.cavea.as_deref());
        check_program(check, "chatterino", self.chatterino.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use crate::load::{Severity, load_str};

    #[test]
    fn an_entry_needs_a_client_id_and_takes_a_program() {
        let streamlink = crate::test_abs(r"Program Files\Streamlink\bin\streamlink.exe");
        let l = load_str(&format!(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"abc123def456\"\n\
             streamlink = '{streamlink}'\n",
        ));
        assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
        let t = &l.config.integrations.twitch[0];
        assert_eq!(t.client_id.as_deref(), Some("abc123def456"));
        assert!(
            t.streamlink
                .as_deref()
                .is_some_and(|s| s.ends_with("streamlink.exe"))
        );

        // Without a Client ID the entry reads it from the standard entry of the Credential
        // Manager (Castellan fills it from Vault).
        let missing = load_str("[[integrations.twitch]]\nname = \"me\"\n");
        assert!(missing.diagnostics.is_empty(), "{:#?}", missing.diagnostics);
        assert_eq!(missing.config.integrations.twitch[0].client_id, None);

        // A blank Client ID written by hand counts as unset: the entry stays, without a note.
        for blank in ["", "  "] {
            let l = load_str(&format!(
                "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"{blank}\"\n"
            ));
            assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
            assert_eq!(l.config.integrations.twitch.len(), 1);
        }
    }

    #[test]
    fn every_way_to_open_takes_a_player_of_its_own() {
        let cavea = crate::test_abs(r"Program Files\Cavea\Cavea.exe");
        let l = load_str(&format!(
            "[[integrations.twitch]]\nname = \"me\"\nopen_with = \"cavea\"\nctrl_enter = \"browser\"\n\
             shift_enter = \"streamlink\"\nclick = \"cavea\"\nmiddle_click = \"browser\"\ncavea = '{cavea}'\n",
        ));
        assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
        let t = &l.config.integrations.twitch[0];
        assert_eq!(t.open_with, super::TwitchPlayer::Cavea);
        assert_eq!(
            (t.ctrl_enter, t.shift_enter, t.click, t.middle_click),
            (
                Some(super::TwitchPlayer::Browser),
                Some(super::TwitchPlayer::Streamlink),
                Some(super::TwitchPlayer::Cavea),
                Some(super::TwitchPlayer::Browser)
            )
        );
        // Unset ways keep their defaults and are not written.
        let d = load_str("[[integrations.twitch]]\nname = \"me\"\n");
        let t = &d.config.integrations.twitch[0];
        assert_eq!(
            (t.ctrl_enter, t.shift_enter, t.click, t.middle_click),
            (None, None, None, None)
        );
        let toml = toml::to_string(t).unwrap();
        assert!(
            !toml.contains("click") && !toml.contains("enter") && !toml.contains("client_id"),
            "{toml}"
        );
        let rel = load_str("[[integrations.twitch]]\nname = \"me\"\ncavea = \"Cavea.exe\"\n");
        let codes: Vec<_> = rel.diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(codes, [Some("cavea-path-relative")]);
    }

    #[test]
    fn enter_and_the_chat_are_chosen() {
        let l = load_str(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"abc\"\nopen_with = \"streamlink\"\n\
             chat = \"chatterino\"\nchatterino = \"chatterino.cmd\"\n",
        );
        let t = &l.config.integrations.twitch[0];
        assert_eq!(t.open_with, super::TwitchPlayer::Streamlink);
        assert_eq!(t.chat, super::TwitchChat::Chatterino);
        let codes: Vec<_> = l.diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(codes, [Some("chatterino-path-relative")]);
        // The defaults: the browser, no chat, nothing written.
        let d = load_str("[[integrations.twitch]]\nname = \"me\"\nclient_id = \"abc\"\n");
        let t = &d.config.integrations.twitch[0];
        assert_eq!(
            (t.open_with, t.chat),
            (super::TwitchPlayer::Browser, super::TwitchChat::None)
        );
        let toml = toml::to_string(t).unwrap();
        assert!(
            !toml.contains("open_with") && !toml.contains("chat"),
            "{toml}"
        );
        let bad = load_str(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"abc\"\nchat = \"irc\"\n",
        );
        assert!(
            bad.config.integrations.twitch.is_empty(),
            "{:#?}",
            bad.diagnostics
        );
    }

    /// The defaults written into the schema by hand (`skip_serializing_if` hides them from
    /// schemars) are the model's.
    #[test]
    fn the_schema_names_the_defaults() {
        let schema = serde_json::to_value(crate::json_schema()).unwrap();
        let props = &schema["$defs"]["TwitchConfig"]["properties"];
        assert_eq!(
            props["open_with"]["default"],
            serde_json::to_value(super::TwitchPlayer::default()).unwrap()
        );
        assert_eq!(
            props["chat"]["default"],
            serde_json::to_value(super::TwitchChat::default()).unwrap()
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
        let script = crate::test_abs(r"tools\streamlink.cmd");
        let l = load_str(&format!(
            "[[integrations.twitch]]\nname = \"me\"\nclient_id = \"not a client id\"\n\n\
             [[integrations.twitch]]\nname = \"you\"\nclient_id = \"abc\"\nstreamlink = \"streamlink.cmd\"\n\n\
             [[integrations.twitch]]\nname = \"them\"\nclient_id = \"abc\"\nstreamlink = '{script}'\n",
        ));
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
