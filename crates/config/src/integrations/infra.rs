//! Infrastructure systems (phase 4): Proxmox VE, Proxmox Backup Server, Komodo, Docker,
//! Glances, Kubernetes and Argo CD.

use super::{EntryCheck, Validate};
use crate::duration::Dur;
use crate::secret_ref::SecretRef;
use crate::types::HttpUrl;

/// Checks an API token id of Proxmox VE or Backup Server: `user@realm!tokenname`.
fn check_token_id(check: &mut EntryCheck<'_, '_>, token_id: &str) {
    let ok = token_id
        .split_once('@')
        .and_then(|(user, rest)| {
            rest.split_once('!')
                .map(|(realm, name)| (user, realm, name))
        })
        .is_some_and(|(user, realm, name)| {
            !user.is_empty() && !realm.is_empty() && !name.is_empty()
        });
    if !ok {
        check.error(
            "token_id",
            format!("{token_id:?} is not a token id; it looks like \"scry@pve!launcher\" (user@realm!token)"),
        );
    }
}

integration! {
    /// A Proxmox VE cluster or single node.
    pub struct ProxmoxConfig: "proxmox" {
        /// Address of the web interface, e.g. "https://pve.example.internal:8006".
        pub url: HttpUrl,
        /// API token id: "user@realm!tokenname" (Datacenter → Permissions → API Tokens); empty
        /// reads it from the standard entry in the Windows Credential Manager.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/proxmox/api-scry#TOKEN_ID"))]
        pub token_id: Option<String>,
        /// Secret of the API token, e.g. "credman:scry/proxmox"; empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/proxmox/api-scry#TOKEN_SECRET"))]
        pub token_secret: Option<SecretRef>,
        /// Also list VM and container templates.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub include_templates: bool,
    }
}

impl Validate for ProxmoxConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        if let Some(id) = &self.token_id {
            check_token_id(check, id);
        }
    }
}

fn default_backup_age() -> Dur {
    Dur::secs(26 * 3600)
}

integration! {
    /// A Proxmox Backup Server.
    pub struct PbsConfig: "pbs" {
        /// Address, e.g. "https://pbs.example.internal:8007".
        pub url: HttpUrl,
        /// API token id: "user@realm!tokenname"; empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/pbs/api-scry#TOKEN_ID"))]
        pub token_id: Option<String>,
        /// Secret of the API token; empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/pbs/api-scry#TOKEN_SECRET"))]
        pub token_secret: Option<SecretRef>,
        /// Datastores to show; all when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub datastores: Vec<String>,
        /// A backup group whose newest snapshot is older than this counts as overdue (1h–30d).
        #[serde(default = "default_backup_age")]
        pub max_backup_age: Dur,
    }
}

impl Validate for PbsConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        if let Some(id) = &self.token_id {
            check_token_id(check, id);
        }
        let secs = self.max_backup_age.get().as_secs();
        if !(3600..=30 * 86_400).contains(&secs) {
            check.error(
                "max_backup_age",
                "max_backup_age must be between 1h and 30d",
            );
        }
    }
}

integration! {
    /// A Komodo core (stacks, deployments, servers, procedures).
    pub struct KomodoConfig: "komodo" {
        /// Address of Komodo, e.g. "https://komodo.example.internal".
        pub url: HttpUrl,
        /// API key (Settings → API keys); empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/komodo/api-scry#API_KEY"))]
        pub api_key: Option<SecretRef>,
        /// API secret belonging to the key; empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/komodo/api-scry#API_SECRET"))]
        pub api_secret: Option<SecretRef>,
    }
}

impl Validate for KomodoConfig {}

integration! {
    /// A Docker host through a read-only socket proxy (Docker Engine API).
    pub struct DockerConfig: "docker" {
        /// Address of the socket proxy, e.g. "http://docker-01.example.internal:2375".
        pub url: HttpUrl,
        /// Address that shows a container's logs, with `{name}`, `{id}` or `{short_id}` (the
        /// first 12 characters of the id), e.g. a Dozzle URL
        /// "https://logs.example.internal/container/{short_id}".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub logs_url: Option<String>,
    }
}

impl Validate for DockerConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        if let Some(t) = &self.logs_url {
            const PLACEHOLDERS: [&str; 3] = ["{name}", "{short_id}", "{id}"];
            let sample = PLACEHOLDERS
                .iter()
                .fold(t.clone(), |s, p| s.replace(p, "x"));
            let ok = url::Url::parse(&sample).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
            if !ok || !PLACEHOLDERS.iter().any(|p| t.contains(p)) {
                check.error(
                    "logs_url",
                    "logs_url needs an http(s) address with {name}, {id} or {short_id}",
                );
            }
        }
        let url = self.url.as_url();
        let loopback = matches!(url.host(), Some(url::Host::Ipv4(ip)) if ip.is_loopback())
            || matches!(url.host(), Some(url::Host::Ipv6(ip)) if ip.is_loopback())
            || url.host_str() == Some("localhost");
        if url.scheme() == "http" && !loopback {
            check.warn(
                "url",
                "the Docker API over http:// is readable by everyone in the network; keep the proxy read-only",
            );
        }
    }
}

fn default_percent() -> u8 {
    90
}

integration! {
    /// A host running Glances in web server mode (`glances -w`, REST API v4).
    pub struct GlancesConfig: "glances" {
        /// Address, e.g. "http://nas.example.internal:61208".
        pub url: HttpUrl,
        /// User name, if Glances runs with a password.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub username: Option<String>,
        /// Password, if Glances runs with one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub password: Option<SecretRef>,
        /// CPU load in percent from which the host counts as degraded (1–100).
        #[serde(default = "default_percent")]
        pub cpu_warn: u8,
        /// Memory use in percent from which the host counts as degraded (1–100).
        #[serde(default = "default_percent")]
        pub memory_warn: u8,
        /// Use of a file system in percent from which the host counts as degraded (1–100).
        #[serde(default = "default_percent")]
        pub disk_warn: u8,
    }
}

impl Validate for GlancesConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        for (key, v) in [
            ("cpu_warn", self.cpu_warn),
            ("memory_warn", self.memory_warn),
            ("disk_warn", self.disk_warn),
        ] {
            if !(1..=100).contains(&v) {
                check.error(key, format!("{key} must be between 1 and 100"));
            }
        }
        if self.password.is_some() != self.username.is_some() {
            check.error("username", "username and password belong together");
        }
    }
}

integration! {
    /// A Kubernetes cluster (k3s, …) through its API server.
    pub struct KubernetesConfig: "kubernetes" {
        /// Address of the API server, e.g. "https://k3s.example.internal:6443".
        pub url: HttpUrl,
        /// Bearer token of a service account; empty reads the standard entry (path with the
        /// instance name).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/{name}/api-scry#TOKEN"))]
        pub token: Option<SecretRef>,
        /// Namespaces to show; all when empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub namespaces: Vec<String>,
    }
}

impl Validate for KubernetesConfig {
    fn validate(&self, check: &mut EntryCheck<'_, '_>) {
        if self.namespaces.iter().any(|n| n.trim().is_empty()) {
            check.warn("namespaces", "empty namespace names are ignored");
        }
    }
}

integration! {
    /// An Argo CD instance.
    pub struct ArgoCdConfig: "argocd" {
        /// Address, e.g. "https://argocd.example.internal".
        pub url: HttpUrl,
        /// API token (account with `apiKey` capability); empty reads the standard entry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-standard" = "apps/server/argocd/api-scry#TOKEN"))]
        pub token: Option<SecretRef>,
    }
}

impl Validate for ArgoCdConfig {}

#[cfg(test)]
mod tests {
    use crate::load::{Severity, load_str};

    const ALL: &str = r#"
[[integrations.proxmox]]
name = "cluster"
url = "https://pve.example.internal:8006"
token_id = "scry@pve!launcher"
token_secret = "credman:scry/proxmox"

[[integrations.proxmox]]
name = "broken"
url = "https://pve2.example.internal:8006"
token_id = "scry-launcher"
token_secret = "credman:scry/proxmox2"

[[integrations.pbs]]
name = "backup"
url = "https://pbs.example.internal:8007"
token_id = "scry@pbs!launcher"
token_secret = "credman:scry/pbs"
datastores = ["main"]

[[integrations.komodo]]
name = "home"
url = "https://komodo.example.internal"
api_key = "credman:scry/komodo-key"
api_secret = "credman:scry/komodo-secret"

[[integrations.docker]]
name = "docker-01"
url = "http://docker-01.example.internal:2375"
logs_url = "https://logs.example.internal/container/{id}"

[[integrations.glances]]
name = "nas"
url = "http://nas.example.internal:61208"
disk_warn = 85

[[integrations.kubernetes]]
name = "k3s"
url = "https://k3s.example.internal:6443"
token = "credman:scry/k3s"
namespaces = ["apps"]
tls = { fingerprint_sha256 = "AA:BB:CC:DD:EE:FF:00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF:00:11:22:33:44:55:66:77:88:99" }

[[integrations.argocd]]
name = "argo"
url = "https://argocd.example.internal"
token = "vault:kv/scry/argocd#token"
"#;

    #[test]
    fn every_type_loads_and_checks_its_entries() {
        let l = load_str(ALL);
        let i = &l.config.integrations;
        assert_eq!(i.proxmox.len(), 1, "{:#?}", l.diagnostics);
        assert_eq!(i.pbs[0].max_backup_age.get().as_secs(), 26 * 3600);
        assert_eq!(i.komodo.len(), 1);
        assert_eq!(i.docker.len(), 1);
        assert_eq!(i.glances[0].disk_warn, 85);
        assert_eq!(i.glances[0].cpu_warn, 90);
        assert_eq!(i.kubernetes[0].namespaces, ["apps"]);
        assert_eq!(i.argocd.len(), 1);
        let errors: Vec<_> = l
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.path.as_str())
            .collect();
        assert_eq!(errors, ["integrations.proxmox[1].token_id"]);
        // The Docker API over plain http to another host is worth a warning.
        assert!(
            l.diagnostics
                .iter()
                .any(|d| d.severity == Severity::Warning && d.path == "integrations.docker[0].url")
        );
    }

    #[test]
    fn type_specific_rules() {
        let l = load_str(
            "[[integrations.glances]]\nname = \"a\"\nurl = \"http://a.example.internal:61208\"\ncpu_warn = 0\n\
             [[integrations.glances]]\nname = \"b\"\nurl = \"http://b.example.internal:61208\"\nusername = \"glances\"\n\
             [[integrations.docker]]\nname = \"d\"\nurl = \"http://127.0.0.1:2375\"\nlogs_url = \"https://logs.example.internal/\"\n\
             [[integrations.pbs]]\nname = \"p\"\nurl = \"https://pbs.example.internal:8007\"\ntoken_id = \"a@pbs!b\"\ntoken_secret = \"credman:scry/p\"\nmax_backup_age = \"10m\"\n",
        );
        let i = &l.config.integrations;
        assert!(
            i.glances.is_empty() && i.docker.is_empty() && i.pbs.is_empty(),
            "{:#?}",
            l.diagnostics
        );
        let paths: Vec<_> = l.diagnostics.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "integrations.glances[0].cpu_warn",
                "integrations.glances[1].username",
                "integrations.docker[0].logs_url",
                "integrations.pbs[0].max_backup_age"
            ]
        );
    }

    #[test]
    fn plaintext_secrets_are_refused() {
        let l = load_str(
            "[[integrations.argocd]]\nname = \"a\"\nurl = \"https://argocd.example.internal\"\ntoken = \"eyJhbGciOiJIUzI1NiJ9.secret\"\n",
        );
        assert!(l.config.integrations.argocd.is_empty());
        assert!(
            !l.diagnostics[0].message.contains("eyJhbGci"),
            "never echoed: {}",
            l.diagnostics[0].message
        );
    }
}
