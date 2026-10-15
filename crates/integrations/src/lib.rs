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
//! | `glances` | [`glances`] | `gl` |

pub mod common;
pub mod glances;
pub mod pbs;
pub mod proxmox;
pub mod services;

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
    for cfg in config.proxmox.iter().filter(|c| c.enabled) {
        let id = common::provider_id(&proxmox::KIND, &cfg.name);
        match proxmox::Proxmox::new(cfg.clone(), ctx.clone()) {
            Ok(p) => {
                out.providers
                    .push(Arc::new(proxmox::ProxmoxProvider(p.clone())));
                out.sources.push(p);
            }
            Err(e) => out.failed.push((id, e.message)),
        }
    }
    for cfg in config.pbs.iter().filter(|c| c.enabled) {
        let id = common::provider_id(&pbs::KIND, &cfg.name);
        match pbs::Pbs::new(cfg.clone(), ctx.clone()) {
            Ok(p) => {
                out.providers.push(Arc::new(pbs::PbsProvider(p.clone())));
                out.sources.push(p);
            }
            Err(e) => out.failed.push((id, e.message)),
        }
    }
    for cfg in config.glances.iter().filter(|c| c.enabled) {
        let id = common::provider_id(&glances::KIND, &cfg.name);
        match glances::Glances::new(cfg.clone(), ctx.clone()) {
            Ok(g) => {
                out.providers
                    .push(Arc::new(glances::GlancesProvider(g.clone())));
                out.sources.push(g);
            }
            Err(e) => out.failed.push((id, e.message)),
        }
    }
    for (id, reason) in &out.failed {
        tracing::warn!(%id, %reason, "integration not available");
    }
    out
}
