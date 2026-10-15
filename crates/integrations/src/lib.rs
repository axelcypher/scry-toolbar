//! Homelab integrations of Scry.
//!
//! Each module connects one kind of system. An instance (`[[integrations.<type>]]`) becomes a
//! search provider (results and actions, id `<type>.<name>`) and, where the system reports
//! health, a status source of the hub. [`build`] turns the configuration into both lists; an
//! instance that cannot be set up (bad address, unreadable TLS file) is reported and skipped.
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

pub mod argocd;
pub mod common;
pub mod docker;
pub mod glances;
pub mod homeassistant;
pub mod komodo;
pub mod kubernetes;
pub mod opnsense;
pub mod pbs;
pub mod proxmox;
pub mod services;
pub mod synology;
pub mod unifi;
pub mod vault;

use std::sync::Arc;

use scry_config::Integrations;
use scry_core::Provider;
use scry_status::{Hub, StatusSource};

pub use common::Ctx;

/// The providers and status sources of a configuration.
#[derive(Default)]
pub struct Built {
    pub providers: Vec<Arc<dyn Provider>>,
    pub sources: Vec<Arc<dyn StatusSource>>,
    /// Instances that could not be set up: (provider id, reason).
    pub failed: Vec<(String, String)>,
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

/// Sets up the enabled instances of one type: `$system::new(cfg, ctx)` gives the status source,
/// `$provider(system)` the search provider.
macro_rules! instances {
    ($out:ident, $ctx:ident, $list:expr, $module:ident, $system:ident, $provider:ident) => {
        for cfg in $list.iter().filter(|c| c.enabled) {
            let id = common::provider_id(&$module::KIND, &cfg.name);
            match $module::$system::new(cfg.clone(), $ctx.clone()) {
                Ok(system) => {
                    $out.providers
                        .push(Arc::new($module::$provider(system.clone())));
                    $out.sources.push(system);
                }
                Err(e) => $out.failed.push((id, e.message)),
            }
        }
    };
}

/// Sets up every enabled instance of `config`. `hub` lets results show the health their
/// checks reported.
pub fn build(config: &Integrations, ctx: &Ctx, hub: Option<Arc<Hub>>) -> Built {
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
                Err(e) => out
                    .failed
                    .push((common::provider_id(&services::KIND, &s.name), e.message)),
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
    for (id, reason) in &out.failed {
        tracing::warn!(%id, %reason, "integration not available");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{MemoryStore, Secrets};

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
                "vault.vault"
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
                "vault.vault"
            ]
        );
        assert!(built.failed.is_empty());
    }
}
