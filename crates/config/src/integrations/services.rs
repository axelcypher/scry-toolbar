//! Service catalogue: web applications to open from the launcher, with an optional health check.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{EntryCheck, Validate};
use crate::load::Text;
use crate::types::HttpUrl;

/// HTTP health check of a service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct HealthCheck {
    /// Check the service in the status hub.
    pub enabled: bool,
    /// Path requested for the check, relative to `url` (e.g. "/api/health"); "/" when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Status codes that count as healthy; any 2xx or 3xx when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(range(min = 100, max = 599)))]
    pub expect_status: Vec<u16>,
}

impl Default for HealthCheck {
    fn default() -> Self {
        Self {
            enabled: true,
            path: None,
            expect_status: Vec::new(),
        }
    }
}

integration! {
    /// A web application of the homelab (Immich, Nextcloud, Vaultwarden, …).
    pub struct ServiceConfig: "services" {
        /// Address the launcher opens.
        pub url: HttpUrl,
        /// Short description shown under the title.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub description: Option<String>,
        /// Additional search terms ("photos" for Immich).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub aliases: Vec<String>,
        /// Free tags for grouping and filtering ("media", "k3s").
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub tags: Vec<String>,
        /// Icon: the address of an image (`https://…`); without one, a globe.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub icon: Option<String>,
        #[serde(default)]
        pub health: HealthCheck,
    }
}

impl Validate for ServiceConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        // All web applications are one search source: its keyword is set under
        // `[providers.services]`, not per entry.
        if self.keyword.is_some() {
            check.warn_text(
                "keyword",
                Text::coded(
                    "service-keyword",
                    "a web application has no keyword of its own (the source's keyword is set                      under [providers.services]); it is ignored",
                ),
            );
        }
        if let Some(icon) = &self.icon
            && !icon.starts_with("https://")
        {
            check.warn_text(
                "icon",
                Text::coded(
                    "service-icon-url",
                    format!("icon {icon:?} is no https:// image address; the globe is shown"),
                )
                .arg("icon", icon),
            );
        }
        if let Some(path) = &self.health.path
            && !path.starts_with('/')
        {
            check.warn_text(
                "health",
                Text::coded(
                    "health-path-slash",
                    format!("health.path {path:?} should start with '/'"),
                )
                .arg("path", path),
            );
        }
        if self
            .health
            .expect_status
            .iter()
            .any(|s| !(100..=599).contains(s))
        {
            check.error_text(
                "health",
                Text::coded(
                    "health-status-range",
                    "health.expect_status contains a value outside 100–599",
                ),
            );
        }
        if self
            .aliases
            .iter()
            .chain(&self.tags)
            .any(|s| s.trim().is_empty())
        {
            check.warn_text(
                "aliases",
                Text::coded("empty-aliases", "empty aliases or tags are ignored"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::load::{Severity, load_str};

    const ONE: &str = r#"
[[integrations.services]]
name = "photos"
url = "https://photos.example.internal"
aliases = ["immich"]

[[integrations.services]]
name = "cloud"
url = "ftp://cloud.example.internal"

[[integrations.services]]
name = "Photos"
url = "https://other.example.internal"

[[integrations.services]]
name = "vault"
url = "https://vault.example.internal"
keyword = "pw"
health = { path = "/alive", expect_status = [200, 999] }

[[integrations.services]]
name = "git"
url = "https://git.example.internal"
timeout = "500ms"
"#;

    #[test]
    fn entries_are_loaded_and_checked_individually() {
        let l = load_str(ONE);
        let names: Vec<_> = l
            .config
            .integrations
            .services
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names, ["photos", "git"], "{:#?}", l.diagnostics);
        // The warning says "the type's default is used": the invalid value is really gone.
        assert_eq!(l.config.integrations.services[1].timeout, None);

        let d: Vec<_> = l
            .diagnostics
            .iter()
            .map(|d| (d.severity, d.path.as_str(), d.line))
            .collect();
        assert_eq!(
            d,
            [
                (Severity::Error, "integrations.services[1].url", Some(9)),
                (Severity::Error, "integrations.services[2].name", Some(12)),
                (
                    Severity::Warning,
                    "integrations.services[3].keyword",
                    Some(18)
                ),
                (Severity::Error, "integrations.services[3].health", Some(19)),
                (
                    Severity::Warning,
                    "integrations.services[4].timeout",
                    Some(24)
                ),
            ]
        );
        let msgs: Vec<_> = l.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert!(
            msgs[0].contains("only http:// and https://")
                && msgs[0].ends_with("the entry \"cloud\" is skipped"),
            "{}",
            msgs[0]
        );
        assert!(msgs[1].contains("already called \"Photos\""), "{}", msgs[1]);
        assert!(
            msgs[3].ends_with("the entry \"vault\" is skipped"),
            "{}",
            msgs[3]
        );
    }

    #[test]
    fn a_keyword_or_an_icon_without_effect_is_reported() {
        let l = load_str(
            "[[integrations.services]]
name = \"photos\"
url = \"https://photos.example.internal\"
             keyword = \"foto\"
icon = \"immich\"
",
        );
        // A warning, not an error: the entry still works.
        assert_eq!(l.config.integrations.services.len(), 1);
        let d: Vec<_> = l
            .diagnostics
            .iter()
            .map(|d| (d.severity, d.path.as_str(), d.code))
            .collect();
        assert_eq!(
            d,
            [
                (
                    Severity::Warning,
                    "integrations.services[0].keyword",
                    Some("service-keyword")
                ),
                (
                    Severity::Warning,
                    "integrations.services[0].icon",
                    Some("service-icon-url")
                ),
            ]
        );
        let ok = load_str(
            "[[integrations.services]]
name = \"photos\"
url = \"https://photos.example.internal\"
             icon = \"https://photos.example.internal/icon.png\"
",
        );
        assert!(ok.diagnostics.is_empty(), "{:#?}", ok.diagnostics);
    }

    #[test]
    fn missing_required_key_names_it() {
        let l = load_str("[[integrations.services]]\nname = \"x\"\n");
        assert!(l.config.integrations.services.is_empty());
        assert!(
            l.diagnostics[0]
                .message
                .contains("the required key `url` is missing"),
            "{}",
            l.diagnostics[0].message
        );
        assert_eq!(l.diagnostics[0].line, Some(1));
    }

    #[test]
    fn not_an_array_is_reported() {
        let l = load_str("[integrations.services]\nname = \"x\"\n");
        assert!(
            l.diagnostics[0]
                .message
                .contains("[[integrations.services]]")
        );
    }

    #[test]
    fn code_built_lists_are_validated() {
        let mut c = crate::Config::default();
        let l = load_str(ONE);
        c.integrations.services = l.config.integrations.services.clone();
        c.integrations
            .services
            .push(c.integrations.services[0].clone());
        let d = crate::validate_config(&mut c);
        assert_eq!(c.integrations.services.len(), 2);
        assert!(d.iter().any(|d| d.path == "integrations.services[2].name"));
    }
}
