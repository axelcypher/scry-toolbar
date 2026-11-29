//! Network, home and services (phase 5): Home Assistant, OPNsense, UniFi Network, Synology DSM,
//! HashiCorp Vault (seal state), authentik, Uptime Kuma, Traefik, Gitea and GitHub.

use super::{EntryCheck, Validate};
use crate::secret_ref::SecretRef;
use crate::types::HttpUrl;

/// Whether `s` is a plain identifier: lower-case letters, digits, `_` and `-`.
fn plain_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
}

/// Checks that every entry of a list is a plain identifier (domains, slugs, entry points).
fn plain_ids(check: &mut EntryCheck<'_, '_>, key: &'static str, values: &[String], example: &str) {
    if let Some(bad) = values.iter().find(|v| !plain_id(v)) {
        check.error(
            key,
            format!("{bad:?} is not a valid name here; use lower-case letters, digits, \"_\" or \"-\" (e.g. \"{example}\")"),
        );
    }
}

/// Checks that a user name and a password come together.
fn user_and_password(check: &mut EntryCheck<'_, '_>, user: Option<&str>, password: bool) {
    if user.is_some() != password {
        check.error("username", "username and password belong together");
    }
}

integration! {
    /// A Home Assistant instance.
    pub struct HomeAssistantConfig: "homeassistant" {
        /// Address, e.g. "https://ha.example.internal:8123".
        pub url: HttpUrl,
        /// Long-lived access token (profile → Security → Long-lived access tokens); empty reads
        /// the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/home-assistant/api-scry#TOKEN"))]
        pub token: Option<SecretRef>,
        /// Entity domains to search ("light", "switch", "climate", …); the common ones when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub domains: Vec<String>,
        /// Entities whose state is part of the status (e.g. "binary_sensor.nas_online"), besides
        /// pending updates.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub status_entities: Vec<String>,
    }
}

impl Validate for HomeAssistantConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        plain_ids(check, "domains", &self.domains, "light");
        let entity = |e: &str| {
            e.split_once('.')
                .is_some_and(|(domain, object)| plain_id(domain) && plain_id(object))
        };
        if let Some(bad) = self.status_entities.iter().find(|e| !entity(e)) {
            check.error(
                "status_entities",
                format!("{bad:?} is not an entity id; it looks like \"binary_sensor.nas_online\""),
            );
        }
    }
}

integration! {
    /// An OPNsense firewall.
    pub struct OpnsenseConfig: "opnsense" {
        /// Address of the web interface, e.g. "https://fw.example.internal".
        pub url: HttpUrl,
        /// API key (System → Access → Users → API keys); empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/opnsense/api-scry#API_KEY"))]
        pub api_key: Option<SecretRef>,
        /// API secret belonging to the key; empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/opnsense/api-scry#API_SECRET"))]
        pub api_secret: Option<SecretRef>,
    }
}

impl Validate for OpnsenseConfig {}

fn default_site() -> String {
    "default".to_owned()
}

integration! {
    /// A UniFi Network application on a UniFi OS console (local Integration API).
    pub struct UnifiConfig: "unifi" {
        /// Address of the console, e.g. "https://unifi.example.internal".
        pub url: HttpUrl,
        /// API key (Network → Settings → Control Plane → Integrations); empty reads the standard
        /// entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/unifi-network/api-scry#API_KEY"))]
        pub api_key: Option<SecretRef>,
        /// Site whose devices are shown.
        #[serde(default = "default_site")]
        pub site: String,
    }
}

impl Validate for UnifiConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        if self.site.trim().is_empty() {
            check.error(
                "site",
                "site must not be empty (the first site is \"default\")",
            );
        }
    }
}

integration! {
    /// A Synology NAS (DSM Web API).
    pub struct SynologyConfig: "synology" {
        /// Address of DSM, e.g. "https://nas.example.internal:5001".
        pub url: HttpUrl,
        /// A DSM account without two-factor sign-in (best a dedicated one with read access);
        /// empty reads the standard entry (path with the instance name).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/{name}/api-scry#USERNAME"))]
        pub username: Option<String>,
        /// Its password; empty reads the standard entry (path with the instance name).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/{name}/api-scry#PASSWORD"))]
        pub password: Option<SecretRef>,
    }
}

impl Validate for SynologyConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        if self
            .username
            .as_deref()
            .is_some_and(|u| u.trim().is_empty())
        {
            check.error("username", "username must not be empty");
        }
    }
}

integration! {
    /// A HashiCorp Vault server whose seal state is watched (`sys/health` needs no token).
    pub struct VaultServerConfig: "vault" {
        /// Address, e.g. "https://vault.example.internal:8200".
        pub url: HttpUrl,
    }
}

impl Validate for VaultServerConfig {}

integration! {
    /// An authentik instance.
    pub struct AuthentikConfig: "authentik" {
        /// Address, e.g. "https://auth.example.internal".
        pub url: HttpUrl,
        /// API token (Directory → Tokens and App passwords, intent "API") of a user who may
        /// view applications and outposts; empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/authentik/api-scry#TOKEN"))]
        pub token: Option<SecretRef>,
    }
}

impl Validate for AuthentikConfig {}

integration! {
    /// An Uptime Kuma instance, read through its public status pages.
    pub struct UptimeKumaConfig: "uptime_kuma" {
        /// Address, e.g. "https://status.example.internal".
        pub url: HttpUrl,
        /// Slugs of the status pages whose monitors are shown (the last part of their address).
        pub status_pages: Vec<String>,
    }
}

impl Validate for UptimeKumaConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        if self.status_pages.is_empty() {
            check.error(
                "status_pages",
                "at least one status page is needed (its slug, e.g. \"homelab\")",
            );
        }
        plain_ids(check, "status_pages", &self.status_pages, "homelab");
    }
}

integration! {
    /// A Traefik instance, through its API (`/api/http/routers`).
    pub struct TraefikConfig: "traefik" {
        /// Address of the dashboard and API, e.g. "https://traefik.example.internal".
        pub url: HttpUrl,
        /// User name, if the API is behind basic authentication.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub username: Option<String>,
        /// Password, if the API is behind basic authentication.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub password: Option<SecretRef>,
        /// Entry points whose routers are listed (e.g. "websecure"); all when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub entry_points: Vec<String>,
    }
}

impl Validate for TraefikConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        user_and_password(check, self.username.as_deref(), self.password.is_some());
        if self.entry_points.iter().any(|e| e.trim().is_empty()) {
            check.warn("entry_points", "empty entry point names are ignored");
        }
    }
}

integration! {
    /// A Gitea or Forgejo server.
    pub struct GiteaConfig: "gitea" {
        /// Address, e.g. "https://git.example.internal".
        pub url: HttpUrl,
        /// Access token with read access to repositories (and to Actions for workflow runs);
        /// empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/gitea/api-scry#TOKEN"))]
        pub token: Option<SecretRef>,
        /// Users or organisations whose repositories are listed; all the token sees when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub owners: Vec<String>,
    }
}

impl Validate for GiteaConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        if self.owners.iter().any(|o| o.trim().is_empty()) {
            check.warn("owners", "empty owner names are ignored");
        }
    }
}

integration! {
    /// GitHub, or a GitHub Enterprise Server.
    pub struct GithubConfig: "github" {
        /// API address of a GitHub Enterprise Server ("https://ghe.example.internal/api/v3");
        /// github.com when unset.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub url: Option<HttpUrl>,
        /// Fine-grained or classic token with read access to the repositories (and Actions);
        /// empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/windows/scry/app#GITHUB_TOKEN"))]
        pub token: Option<SecretRef>,
        /// Users or organisations whose repositories are listed; all the token may access
        /// (own, collaborations, organisations) when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub owners: Vec<String>,
    }
}

impl Validate for GithubConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        if self.owners.iter().any(|o| o.trim().is_empty()) {
            check.warn("owners", "empty owner names are ignored");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::load::{Severity, load_str};

    const ALL: &str = r#"
[[integrations.homeassistant]]
name = "home"
url = "https://ha.example.internal:8123"
token = "credman:scry/ha"
domains = ["light", "climate"]
status_entities = ["binary_sensor.nas_online"]

[[integrations.opnsense]]
name = "fw"
url = "https://fw.example.internal"
api_key = "credman:scry/opnsense-key"
api_secret = "credman:scry/opnsense-secret"

[[integrations.unifi]]
name = "net"
url = "https://unifi.example.internal"
api_key = "credman:scry/unifi"

[[integrations.synology]]
name = "nas"
url = "https://nas.example.internal:5001"
username = "scry"
password = "credman:scry/nas"

[[integrations.vault]]
name = "vault"
url = "https://vault.example.internal:8200"

[[integrations.authentik]]
name = "auth"
url = "https://auth.example.internal"
token = "credman:scry/authentik"

[[integrations.uptime_kuma]]
name = "kuma"
url = "https://status.example.internal"
status_pages = ["homelab"]

[[integrations.traefik]]
name = "edge"
url = "https://traefik.example.internal"
entry_points = ["websecure"]

[[integrations.gitea]]
name = "git"
url = "https://git.example.internal"
token = "credman:scry/gitea"

[[integrations.github]]
name = "github"
token = "env:GITHUB_TOKEN"
owners = ["example-org"]
"#;

    #[test]
    fn every_type_loads() {
        let l = load_str(ALL);
        let i = &l.config.integrations;
        assert!(
            l.diagnostics.iter().all(|d| d.severity != Severity::Error),
            "{:#?}",
            l.diagnostics
        );
        assert_eq!(i.homeassistant[0].domains, ["light", "climate"]);
        assert_eq!(i.opnsense.len(), 1);
        assert_eq!(i.unifi[0].site, "default");
        assert_eq!(i.synology[0].username.as_deref(), Some("scry"));
        assert_eq!(i.vault.len(), 1);
        assert_eq!(i.authentik.len(), 1);
        assert_eq!(i.uptime_kuma[0].status_pages, ["homelab"]);
        assert_eq!(i.traefik[0].entry_points, ["websecure"]);
        assert_eq!(i.gitea.len(), 1);
        assert!(i.github[0].url.is_none());
    }

    #[test]
    fn type_specific_rules() {
        let l = load_str(
            "[[integrations.homeassistant]]\nname = \"a\"\nurl = \"https://ha.example.internal\"\ntoken = \"credman:scry/a\"\nstatus_entities = [\"nas_online\"]\n\
             [[integrations.homeassistant]]\nname = \"b\"\nurl = \"https://hb.example.internal\"\ntoken = \"credman:scry/b\"\ndomains = [\"Light\"]\n\
             [[integrations.uptime_kuma]]\nname = \"k\"\nurl = \"https://status.example.internal\"\nstatus_pages = []\n\
             [[integrations.traefik]]\nname = \"t\"\nurl = \"https://traefik.example.internal\"\nusername = \"admin\"\n\
             [[integrations.unifi]]\nname = \"u\"\nurl = \"https://unifi.example.internal\"\napi_key = \"credman:scry/u\"\nsite = \" \"\n\
             [[integrations.synology]]\nname = \"s\"\nurl = \"https://nas.example.internal:5001\"\nusername = \"\"\npassword = \"credman:scry/s\"\n",
        );
        let i = &l.config.integrations;
        assert!(
            i.homeassistant.is_empty()
                && i.uptime_kuma.is_empty()
                && i.traefik.is_empty()
                && i.unifi.is_empty()
                && i.synology.is_empty(),
            "{:#?}",
            l.diagnostics
        );
        let paths: Vec<_> = l
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.path.as_str())
            .collect();
        assert_eq!(
            paths,
            [
                "integrations.homeassistant[0].status_entities",
                "integrations.homeassistant[1].domains",
                "integrations.uptime_kuma[0].status_pages",
                "integrations.traefik[0].username",
                "integrations.unifi[0].site",
                "integrations.synology[0].username"
            ]
        );
    }

    #[test]
    fn plaintext_secrets_are_refused() {
        let l = load_str(
            "[[integrations.github]]\nname = \"gh\"\ntoken = \"ghp_0123456789abcdefghijklmnopqrstuvwxyz\"\n",
        );
        assert!(l.config.integrations.github.is_empty());
        assert!(
            !l.diagnostics[0].message.contains("ghp_0123"),
            "never echoed: {}",
            l.diagnostics[0].message
        );
    }
}
