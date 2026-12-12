//! Homelab integrations of Scry.
//!
//! Each module connects one kind of system. An instance (`[[integrations.<type>]]`) becomes a
//! search provider (results and actions, id `<type>.<name>`) and, where the system reports
//! health, a status source of the hub. [`build`] turns the configuration into both lists; an
//! instance that cannot be set up (bad address, unreadable TLS file) is reported as a
//! [`SetupFailure`] and skipped. [`check_connection`] asks one saved instance once, for the
//! "check connection" button of the settings window.
//!
//! | Type | Module | Keyword |
//! |---|---|---|
//! | `services` | [`services`] | `web` |
//! | `proxmox` | [`proxmox`] | `px` |
//! | `pbs` | [`pbs`] | `pbs` |
//! | `komodo` | [`komodo`] | `ko` |
//! | `docker` | [`docker`] | `dk` |
//! | `glances` | [`glances`] | `gl` |
//! | `kubernetes` | [`kubernetes`] | `k8s` |
//! | `argocd` | [`argocd`] | `argo` |
//! | `homeassistant` | [`homeassistant`] | `ha` |
//! | `opnsense` | [`opnsense`] | `fw` |
//! | `unifi` | [`unifi`] | `unifi` |
//! | `synology` | [`synology`] | `nas` |
//! | `vault` | [`vault`] | `vault` |
//! | `authentik` | [`authentik`] | `auth` |
//! | `uptime_kuma` | [`uptime_kuma`] | `kuma` |
//! | `traefik` | [`traefik`] | `traefik` |
//! | `gitea` | [`gitea`] | `git` |
//! | `github` | [`github`] | `ghub` |
//! | `twitch` | [`twitch`] | `tw` |
//!
//! [`forge`] holds what Gitea and GitHub share. Twitch is a search provider only: it reports
//! nothing to the status hub.

pub mod argocd;
pub mod authentik;
pub mod common;
pub mod docker;
pub mod forge;
pub mod gitea;
pub mod github;
pub mod glances;
pub mod homeassistant;
pub mod komodo;
pub mod kubernetes;
pub mod opnsense;
pub mod pbs;
pub mod proxmox;
pub mod services;
pub mod synology;
pub mod traefik;
pub mod twitch;
pub mod unifi;
pub mod uptime_kuma;
pub mod vault;

use std::collections::BTreeMap;
use std::sync::Arc;

use scry_config::{Diagnostic, Integrations, Severity};
use scry_core::{Provider, ProviderError};
use scry_status::{Check, Health, Hub, StatusSource};
use serde::Serialize;

pub use common::Ctx;

/// An instance that could not be set up (an invalid CA file, an address that cannot take a
/// path): it has no provider and no status source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupFailure {
    /// Type key in the configuration (`proxmox`).
    pub kind: &'static str,
    /// Display name of the type ("Proxmox VE").
    pub label: &'static str,
    /// Name of the instance.
    pub name: String,
    pub error: ProviderError,
}

impl SetupFailure {
    /// The provider id the instance would have had (`proxmox.lab`).
    pub fn id(&self) -> String {
        format!("{}.{}", self.kind, self.name)
    }

    /// The failure as a diagnostic of the configuration (code `integration-setup`), so the
    /// settings window and the launcher show it with the others. Its arguments name the type
    /// (`kind`, `system`), the instance (`name`, `entry`) and the reason (`detail`).
    pub fn diagnostic(&self) -> Diagnostic {
        let mut args = BTreeMap::new();
        args.insert("kind", self.kind.to_owned());
        args.insert("system", self.label.to_owned());
        args.insert("name", self.name.clone());
        args.insert("entry", self.name.clone());
        args.insert("detail", self.error.message.clone());
        Diagnostic {
            severity: Severity::Error,
            path: format!("integrations.{}", self.kind),
            line: None,
            message: format!(
                "{} \"{}\" cannot be set up: {}; the entry \"{}\" is skipped",
                self.label, self.name, self.error.message, self.name
            ),
            code: Some("integration-setup"),
            effects: vec!["entry-skipped"],
            args,
        }
    }
}

/// Warnings for the `vault:` references Scry read from Vault itself because their Credential
/// Manager entry was missing (deprecated, see [`scry_secrets::Secrets::legacy_reads`]).
pub fn legacy_vault_diagnostics(secrets: &scry_secrets::Secrets) -> Vec<Diagnostic> {
    secrets
        .legacy_reads()
        .into_iter()
        .map(|read| {
            let mut args = BTreeMap::new();
            args.insert("reference", read.reference.clone());
            let (code, message) = match &read.target {
                Some(target) => {
                    args.insert("target", target.clone());
                    (
                        "vault-legacy-read",
                        format!(
                            "{} is read directly from Vault because the entry \"{target}\" is \
                             missing from the Windows Credential Manager; this is deprecated: let \
                             Castellan create the entry or store it under Settings › Credentials",
                            read.reference
                        ),
                    )
                }
                None => (
                    "vault-legacy-read-unnamed",
                    format!(
                        "{} is read directly from Vault (deprecated): the reference cannot be named \
                         in the Windows Credential Manager; use a path of letters, digits, '_', \
                         '.' and '-'",
                        read.reference
                    ),
                ),
            };
            Diagnostic {
                severity: Severity::Warning,
                path: "vault".to_owned(),
                line: None,
                message,
                code: Some(code),
                effects: Vec::new(),
                args,
            }
        })
        .collect()
}

/// A warning when the app list for Castellan is over its limits (at most 128 entries and
/// 64 KB) and entries are left out: the last ones in ordinal order, never the update token (see
/// [`scry_secrets::app_list`]). Castellan does not fill those entries.
pub fn app_list_diagnostics(config: &scry_config::Config) -> Vec<Diagnostic> {
    let list = scry_secrets::app_list::AppList::from_config(config, false);
    let left_out = list.left_out();
    if left_out.is_empty() {
        return Vec::new();
    }
    let mut args = BTreeMap::new();
    args.insert("count", left_out.len().to_string());
    args.insert("entries", left_out.join(", "));
    vec![Diagnostic {
        severity: Severity::Warning,
        path: "integrations".to_owned(),
        line: None,
        message: format!(
            "the app list for Castellan holds at most 128 entries and 64 KB; {} entries are left \
             out (the last ones in ordinal order, the update token always stays) and Castellan does \
             not create them: {}",
            left_out.len(),
            left_out.join(", ")
        ),
        code: Some("app-list-truncated"),
        effects: Vec::new(),
        args,
    }]
}

/// The providers and status sources of a configuration.
#[derive(Default)]
pub struct Built {
    pub providers: Vec<Arc<dyn Provider>>,
    pub sources: Vec<Arc<dyn StatusSource>>,
    /// Instances that could not be set up.
    pub failed: Vec<SetupFailure>,
}

impl std::fmt::Debug for Built {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Built")
            .field("providers", &self.providers.len())
            .field("sources", &self.sources.len())
            .field("failed", &self.failed)
            .finish()
    }
}

/// The names of the integration types as the settings window shows them.
fn system_label(kind: &str) -> &'static str {
    match kind {
        "services" => "Web",
        "proxmox" => "Proxmox VE",
        "pbs" => "Proxmox Backup Server",
        "komodo" => "Komodo",
        "docker" => "Docker",
        "glances" => "Glances",
        "kubernetes" => "Kubernetes",
        "argocd" => "Argo CD",
        "homeassistant" => "Home Assistant",
        "opnsense" => "OPNsense",
        "unifi" => "UniFi Network",
        "synology" => "Synology DSM",
        "vault" => "HashiCorp Vault",
        "authentik" => "authentik",
        "uptime_kuma" => "Uptime Kuma",
        "traefik" => "Traefik",
        "gitea" => "Gitea / Forgejo",
        "github" => "GitHub",
        "twitch" => "Twitch",
        _ => "Integration",
    }
}

fn failure(kind: &'static str, name: &str, error: ProviderError) -> SetupFailure {
    SetupFailure {
        kind,
        label: system_label(kind),
        name: name.to_owned(),
        error,
    }
}

/// Sets up the enabled instances of one type: `$system::new(cfg, ctx)` gives the status source,
/// `$provider(system)` the search provider.
macro_rules! instances {
    ($out:ident, $ctx:ident, $list:expr, $module:ident, $system:ident, $provider:ident) => {
        for cfg in $list.iter().filter(|c| c.enabled) {
            match $module::$system::new(cfg.clone(), $ctx.clone()) {
                Ok(system) => {
                    $out.providers
                        .push(Arc::new($module::$provider(system.clone())));
                    $out.sources.push(system);
                }
                Err(e) => $out.failed.push(failure($module::KIND.key, &cfg.name, e)),
            }
        }
    };
}

/// Sets up every enabled instance of `config`. `hub` lets results show the health their
/// checks reported.
pub fn build(config: &Integrations, ctx: &Ctx, hub: Option<Arc<Hub>>) -> Built {
    build_with(config, ctx, hub, None)
}

/// [`build`] with the desktop that Twitch's combined Enter and Chatterino use.
pub fn build_with(
    config: &Integrations,
    ctx: &Ctx,
    hub: Option<Arc<Hub>>,
    desktop: Option<Arc<dyn twitch::Desktop>>,
) -> Built {
    let mut out = Built::default();
    if !config.services.is_empty() {
        out.providers.push(Arc::new(services::Services::new(
            config.services.clone(),
            ctx.clone(),
            hub,
        )));
        for s in &config.services {
            match services::ServiceHealth::new(s, ctx.clone()) {
                Ok(Some(h)) => out.sources.push(Arc::new(h)),
                Ok(None) => {}
                Err(e) => out.failed.push(failure(services::KIND.key, &s.name, e)),
            }
        }
    }
    instances!(out, ctx, config.proxmox, proxmox, Proxmox, ProxmoxProvider);
    instances!(out, ctx, config.pbs, pbs, Pbs, PbsProvider);
    instances!(out, ctx, config.komodo, komodo, Komodo, KomodoProvider);
    instances!(out, ctx, config.docker, docker, Docker, DockerProvider);
    instances!(out, ctx, config.glances, glances, Glances, GlancesProvider);
    instances!(
        out,
        ctx,
        config.kubernetes,
        kubernetes,
        Kubernetes,
        KubernetesProvider
    );
    instances!(out, ctx, config.argocd, argocd, ArgoCd, ArgoCdProvider);
    // Network, home and services.
    instances!(
        out,
        ctx,
        config.homeassistant,
        homeassistant,
        HomeAssistant,
        HomeAssistantProvider
    );
    instances!(
        out,
        ctx,
        config.opnsense,
        opnsense,
        Opnsense,
        OpnsenseProvider
    );
    instances!(out, ctx, config.unifi, unifi, Unifi, UnifiProvider);
    instances!(
        out,
        ctx,
        config.synology,
        synology,
        Synology,
        SynologyProvider
    );
    instances!(out, ctx, config.vault, vault, VaultServer, VaultProvider);
    instances!(
        out,
        ctx,
        config.authentik,
        authentik,
        Authentik,
        AuthentikProvider
    );
    instances!(
        out,
        ctx,
        config.uptime_kuma,
        uptime_kuma,
        UptimeKuma,
        UptimeKumaProvider
    );
    // Traefik's routers complement the bookmarks: a router with a bookmark's host is not a
    // result of its own.
    let bookmarks: Vec<url::Url> = config
        .services
        .iter()
        .filter(|s| s.enabled)
        .map(|s| s.url.as_url().clone())
        .collect();
    for cfg in config.traefik.iter().filter(|c| c.enabled) {
        match traefik::Traefik::with_bookmarks(cfg.clone(), ctx.clone(), &bookmarks) {
            Ok(system) => {
                out.providers
                    .push(Arc::new(traefik::TraefikProvider(system.clone())));
                out.sources.push(system);
            }
            Err(e) => out.failed.push(failure(traefik::KIND.key, &cfg.name, e)),
        }
    }
    instances!(out, ctx, config.gitea, gitea, Gitea, GiteaProvider);
    instances!(out, ctx, config.github, github, Github, GithubProvider);
    // Twitch: a provider without a status source.
    for cfg in config.twitch.iter().filter(|c| c.enabled) {
        match twitch::Twitch::new(cfg.clone(), ctx.clone()) {
            Ok(system) => {
                if let Some(d) = &desktop {
                    system.set_desktop(d.clone());
                }
                out.providers.push(Arc::new(twitch::TwitchProvider(system)));
            }
            Err(e) => out.failed.push(failure(twitch::KIND.key, &cfg.name, e)),
        }
    }
    for f in &out.failed {
        tracing::warn!(id = %f.id(), reason = %f.error, "integration not available");
    }
    out
}

/// Why a connection check found nothing to report.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConnectionError {
    /// The saved configuration has no such instance (it is not saved yet, or was renamed).
    #[error("the saved configuration has no {kind} entry named \"{name}\"")]
    UnknownInstance { kind: String, name: String },
    /// The instance cannot be set up (see [`SetupFailure`]).
    #[error("{0}")]
    Setup(ProviderError),
    /// The system did not answer as expected.
    #[error("{0}")]
    Query(ProviderError),
}

/// A check of the system that is not ok.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConnectionProblem {
    pub title: String,
    pub health: Health,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// What a connection check found: the system answered, with this many checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConnectionReport {
    pub checks: usize,
    /// The worst health of the checks (`ok` without any).
    pub worst: Health,
    /// The checks that are not ok, worst first, at most [`MAX_PROBLEMS`].
    pub problems: Vec<ConnectionProblem>,
}

/// Most problems a connection check names.
pub const MAX_PROBLEMS: usize = 5;

impl ConnectionReport {
    fn from_checks(checks: &[Check]) -> Self {
        let mut bad: Vec<&Check> = checks.iter().filter(|c| c.health != Health::Ok).collect();
        bad.sort_by_key(|c| std::cmp::Reverse(c.health));
        Self {
            checks: checks.len(),
            worst: checks.iter().fold(Health::Ok, |w, c| w.worst(c.health)),
            problems: bad
                .into_iter()
                .take(MAX_PROBLEMS)
                .map(|c| ConnectionProblem {
                    title: c.title.clone(),
                    health: c.health,
                    detail: c.detail.clone(),
                })
                .collect(),
        }
    }
}

/// Sets up the saved instance `name` of type `kind` on its own (disabled ones too) and asks it
/// once, as its status poll does. A service is asked at its health check address, also when its
/// check is switched off.
pub async fn check_connection(
    config: &Integrations,
    ctx: &Ctx,
    kind: &str,
    name: &str,
) -> Result<ConnectionReport, ConnectionError> {
    let unknown = || ConnectionError::UnknownInstance {
        kind: kind.to_owned(),
        name: name.to_owned(),
    };
    macro_rules! poll {
        ($list:expr, $module:ident, $system:ident) => {{
            let cfg = $list.iter().find(|c| c.name == name).ok_or_else(unknown)?;
            let system =
                $module::$system::new(cfg.clone(), ctx.clone()).map_err(ConnectionError::Setup)?;
            system.poll().await.map_err(ConnectionError::Query)?
        }};
    }
    let checks = match kind {
        "services" => {
            let mut entry = config
                .services
                .iter()
                .find(|c| c.name == name)
                .ok_or_else(unknown)?
                .clone();
            entry.enabled = true;
            entry.health.enabled = true;
            let health = services::ServiceHealth::new(&entry, ctx.clone())
                .map_err(ConnectionError::Setup)?
                .ok_or_else(unknown)?;
            health.poll().await.map_err(ConnectionError::Query)?
        }
        "proxmox" => poll!(config.proxmox, proxmox, Proxmox),
        "pbs" => poll!(config.pbs, pbs, Pbs),
        "komodo" => poll!(config.komodo, komodo, Komodo),
        "docker" => poll!(config.docker, docker, Docker),
        "glances" => poll!(config.glances, glances, Glances),
        "kubernetes" => poll!(config.kubernetes, kubernetes, Kubernetes),
        "argocd" => poll!(config.argocd, argocd, ArgoCd),
        "homeassistant" => poll!(config.homeassistant, homeassistant, HomeAssistant),
        "opnsense" => poll!(config.opnsense, opnsense, Opnsense),
        "unifi" => poll!(config.unifi, unifi, Unifi),
        "synology" => poll!(config.synology, synology, Synology),
        "vault" => poll!(config.vault, vault, VaultServer),
        "authentik" => poll!(config.authentik, authentik, Authentik),
        "uptime_kuma" => poll!(config.uptime_kuma, uptime_kuma, UptimeKuma),
        "traefik" => poll!(config.traefik, traefik, Traefik),
        "gitea" => poll!(config.gitea, gitea, Gitea),
        "github" => poll!(config.github, github, Github),
        // Twitch has no status: its check asks who is signed in and reads the list once.
        "twitch" => {
            let cfg = config
                .twitch
                .iter()
                .find(|c| c.name == name)
                .ok_or_else(unknown)?;
            let system =
                twitch::Twitch::new(cfg.clone(), ctx.clone()).map_err(ConnectionError::Setup)?;
            system.check().await.map_err(ConnectionError::Query)?
        }
        _ => return Err(unknown()),
    };
    Ok(ConnectionReport::from_checks(&checks))
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn legacy_vault_reads_become_warnings() {
        use wiremock::matchers::path;
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(path("/v1/kv/data/scry/argo"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"data": {"token": "t"}}
            })))
            .mount(&server)
            .await;
        let text = format!("[vault]\nurl = \"{}\"\ntoken = \"env:VT\"\n", server.uri());
        let vault = scry_config::load_str(&text).config.vault;
        let env: scry_secrets::EnvLookup = Arc::new(|n| (n == "VT").then(|| "x".to_owned()));
        let secrets = scry_secrets::Secrets::with_env(
            Arc::new(scry_secrets::MemoryStore::default()),
            vault.as_ref(),
            env,
        );
        assert!(legacy_vault_diagnostics(&secrets).is_empty());
        let r: scry_config::SecretRef = "vault:kv/scry/argo#token".parse().unwrap();
        secrets
            .resolve_field("argocd", "a", "token", Some(&r))
            .await
            .unwrap();
        let d = legacy_vault_diagnostics(&secrets);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].code, Some("vault-legacy-read"));
        assert_eq!(d[0].args["target"], "kv/scry/argo/token");
        assert_eq!(d[0].severity, Severity::Warning);
        assert!(!d[0].message.contains("\"t\""), "{}", d[0].message);
    }

    use super::*;
    use scry_secrets::{MemoryStore, Secrets};

    /// P1v3-N2: entries left out by the limits of the app list are named in a warning.
    #[test]
    fn a_clipped_app_list_is_a_warning() {
        assert!(app_list_diagnostics(&scry_config::Config::default()).is_empty());
        let mut text = String::new();
        for i in 0..129 {
            text.push_str(&format!(
                "[[integrations.kubernetes]]\nname = \"k{i:03}\"\nurl = \"https://k{i}.example.internal\"\n\n"
            ));
        }
        let config = scry_config::load_str(&text).config;
        let d = app_list_diagnostics(&config);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].severity, Severity::Warning);
        assert_eq!(d[0].code, Some("app-list-truncated"));
        assert_eq!(d[0].args["count"], "2");
        assert_eq!(
            d[0].args["entries"],
            "apps/server/k127/api-scry/TOKEN, apps/server/k128/api-scry/TOKEN"
        );
    }

    #[test]
    fn every_built_type_has_a_label_and_a_connection_check() {
        // Types without a module yet (later parts of a phase) are not built at all.
        let built = [
            "services",
            "proxmox",
            "pbs",
            "komodo",
            "docker",
            "glances",
            "kubernetes",
            "argocd",
            "homeassistant",
            "opnsense",
            "unifi",
            "synology",
            "vault",
            "authentik",
            "uptime_kuma",
            "traefik",
            "gitea",
            "github",
            "twitch",
        ];
        for kind in built {
            assert_ne!(system_label(kind), "Integration", "{kind}");
        }
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        for kind in built {
            // No such entry: every known type answers "unknown instance" for the name, not for
            // the type, so the check reaches the type's branch.
            let err = rt
                .block_on(check_connection(&Integrations::default(), &ctx, kind, "x"))
                .unwrap_err();
            assert!(
                matches!(&err, ConnectionError::UnknownInstance { kind: k, .. } if k == kind),
                "{kind}: {err:?}"
            );
        }
    }

    #[test]
    fn every_type_is_built_from_the_configuration() {
        let toml = r#"
[[integrations.services]]
name = "photos"
url = "https://photos.example.internal"
[[integrations.proxmox]]
name = "cluster"
url = "https://pve.example.internal:8006"
token_id = "scry@pve!launcher"
token_secret = "credman:scry/px"
[[integrations.pbs]]
name = "backup"
url = "https://pbs.example.internal:8007"
token_id = "scry@pbs!launcher"
token_secret = "credman:scry/pbs"
[[integrations.komodo]]
name = "home"
url = "https://komodo.example.internal"
api_key = "credman:scry/ko-key"
api_secret = "credman:scry/ko-secret"
[[integrations.docker]]
name = "docker-01"
url = "http://127.0.0.1:2375"
[[integrations.glances]]
name = "nas"
url = "http://127.0.0.1:61208"
[[integrations.glances]]
name = "off"
url = "http://127.0.0.1:61209"
enabled = false
[[integrations.kubernetes]]
name = "k3s"
url = "https://k3s.example.internal:6443"
token = "credman:scry/k8s"
namespaces = ["apps"]
[[integrations.argocd]]
name = "gitops"
url = "https://argocd.example.internal"
token = "credman:scry/argo"
[[integrations.homeassistant]]
name = "home"
url = "https://ha.example.internal:8123"
token = "credman:scry/ha"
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
name = "sso"
url = "https://auth.example.internal"
token = "credman:scry/authentik"
[[integrations.uptime_kuma]]
name = "kuma"
url = "https://status.example.internal"
status_pages = ["homelab"]
[[integrations.traefik]]
name = "edge"
url = "https://traefik.example.internal"
[[integrations.gitea]]
name = "git"
url = "https://git.example.internal"
token = "credman:scry/gitea"
[[integrations.github]]
name = "github"
token = "credman:scry/github"
[[integrations.twitch]]
name = "me"
client_id = "abc123"
"#;
        let l = scry_config::load_str(toml);
        assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let built = build(&l.config.integrations, &ctx, None);
        let ids: Vec<String> = built.providers.iter().map(|p| p.info().id).collect();
        assert_eq!(
            ids,
            [
                "services",
                "proxmox.cluster",
                "pbs.backup",
                "komodo.home",
                "docker.docker-01",
                "glances.nas",
                "kubernetes.k3s",
                "argocd.gitops",
                "homeassistant.home",
                "opnsense.fw",
                "unifi.net",
                "synology.nas",
                "vault.vault",
                "authentik.sso",
                "uptime_kuma.kuma",
                "traefik.edge",
                "gitea.git",
                "github.github",
                "twitch.me"
            ]
        );
        let sources: Vec<String> = built.sources.iter().map(|s| s.id()).collect();
        assert_eq!(
            sources,
            [
                "services.photos",
                "proxmox.cluster",
                "pbs.backup",
                "komodo.home",
                "docker.docker-01",
                "glances.nas",
                "kubernetes.k3s",
                "argocd.gitops",
                "homeassistant.home",
                "opnsense.fw",
                "unifi.net",
                "synology.nas",
                "vault.vault",
                "authentik.sso",
                "uptime_kuma.kuma",
                "traefik.edge",
                "gitea.git",
                "github.github"
            ]
        );
        assert!(built.failed.is_empty());
    }

    fn ctx() -> Ctx {
        Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        }
    }

    #[test]
    fn an_instance_that_cannot_be_set_up_is_reported_as_a_diagnostic() {
        let dir = std::env::temp_dir().join(format!("scry-integrations-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ca = dir.join("broken-ca.pem");
        std::fs::write(&ca, "-----BEGIN CERTIFICATE-----\nnot base64 at all\n").unwrap();
        let toml = format!(
            "[[integrations.proxmox]]\nname = \"lab\"\nurl = \"https://pve.example.internal:8006\"\ntoken_id = \"scry@pve!launcher\"\ntoken_secret = \"credman:scry/px\"\ntls = {{ ca_file = '{}' }}\n",
            ca.display()
        );
        let l = scry_config::load_str(&toml);
        let built = build(&l.config.integrations, &ctx(), None);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(built.providers.is_empty() && built.sources.is_empty());
        assert_eq!(built.failed.len(), 1, "{:?}", built.failed);
        let f = &built.failed[0];
        assert_eq!(f.id(), "proxmox.lab");
        let d = f.diagnostic();
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.path, "integrations.proxmox");
        assert_eq!(d.code, Some("integration-setup"));
        assert_eq!(d.effects, ["entry-skipped"]);
        assert_eq!(d.args["kind"], "proxmox");
        assert_eq!(d.args["name"], "lab");
        assert_eq!(d.args["system"], "Proxmox VE");
        assert!(
            d.message
                .starts_with("Proxmox VE \"lab\" cannot be set up: "),
            "{}",
            d.message
        );
    }

    #[tokio::test]
    async fn a_connection_check_asks_the_saved_instance_once() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/containers/json"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                r#"[{"Id":"abc","Names":["/web"],"State":"restarting","Status":"Restarting (1)"},{"Id":"def","Names":["/db"],"State":"running","Status":"Up 1 hour"}]"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        let toml = format!(
            "[[integrations.docker]]\nname = \"d1\"\nurl = \"{}\"\nenabled = false\n[[integrations.docker]]\nname = \"gone\"\nurl = \"http://127.0.0.1:9\"\ntimeout = \"1s\"\n",
            server.uri()
        );
        let config = scry_config::load_str(&toml).config.integrations;
        // A disabled entry can be checked before it is switched on.
        let report = check_connection(&config, &ctx(), "docker", "d1")
            .await
            .unwrap();
        assert_eq!(report.checks, 2, "{report:?}");
        assert_eq!(report.worst, Health::Down);
        assert_eq!(report.problems.len(), 1);
        assert_eq!(report.problems[0].title, "web");
        assert_eq!(
            serde_json::to_value(&report).unwrap()["problems"][0]["health"],
            "down"
        );
        // Nothing answers: the error of the query, with its code.
        let e = check_connection(&config, &ctx(), "docker", "gone")
            .await
            .unwrap_err();
        let ConnectionError::Query(e) = e else {
            panic!("{e:?}");
        };
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable);
        // Unsaved or unknown entries and types.
        for (kind, name) in [("docker", "new-1"), ("nope", "d1")] {
            assert!(matches!(
                check_connection(&config, &ctx(), kind, name).await,
                Err(ConnectionError::UnknownInstance { .. })
            ));
        }
    }

    #[tokio::test]
    async fn a_service_is_checked_even_without_its_health_check() {
        use wiremock::matchers::method;
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
        let toml = format!(
            "[[integrations.services]]\nname = \"photos\"\nurl = \"{}\"\nhealth = {{ enabled = false }}\n",
            server.uri()
        );
        let config = scry_config::load_str(&toml).config.integrations;
        let report = check_connection(&config, &ctx(), "services", "photos")
            .await
            .unwrap();
        assert_eq!((report.checks, report.worst), (1, Health::Ok));
        assert!(report.problems.is_empty());
    }
}
