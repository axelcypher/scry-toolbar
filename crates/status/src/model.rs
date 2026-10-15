//! Health values, checks, sources and the snapshot the hub publishes.

use std::time::Duration;

use async_trait::async_trait;
use scry_core::ProviderError;
use serde::Serialize;

/// Health of a check or a system, ordered from good to bad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Health {
    Ok,
    /// Not known yet, or the system does not say.
    Unknown,
    /// Works, but needs attention (high load, an overdue backup, a degraded deployment).
    Degraded,
    /// Does not work (unreachable, stopped, failed).
    Down,
}

impl Health {
    /// The worse of two.
    pub fn worst(self, other: Self) -> Self {
        self.max(other)
    }
}

/// One thing a source checks: a node, a stack, a datastore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// Stable within the source (`node/pve1`, `stack/immich`).
    pub id: String,
    pub title: String,
    pub health: Health,
    /// Why it is not ok, or a short state ("3/4 running", "92 % used").
    pub detail: Option<String>,
    /// Where the user can look at it.
    pub url: Option<String>,
}

impl Check {
    pub fn new(id: impl Into<String>, title: impl Into<String>, health: Health) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            health,
            detail: None,
            url: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }
}

/// A system whose health the hub polls.
#[async_trait]
pub trait StatusSource: Send + Sync {
    /// Unique id, the same as the system's provider (`proxmox.cluster`).
    fn id(&self) -> String;
    /// Display name ("Proxmox cluster").
    fn name(&self) -> String;
    /// Time between two polls (at least [`crate::MIN_INTERVAL`]).
    fn interval(&self) -> Duration;
    /// Longest time one poll may take before it counts as failed.
    fn poll_timeout(&self) -> Duration {
        crate::hub::POLL_TIMEOUT
    }
    /// The current checks. An error means the system could not be asked at all.
    async fn poll(&self) -> Result<Vec<Check>, ProviderError>;
}

/// A confirmed change of a check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Transition {
    /// Unix time in seconds.
    pub at: u64,
    pub from: Health,
    pub to: Health,
}

/// A check as the snapshot reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckStatus {
    pub id: String,
    pub title: String,
    pub health: Health,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Unix time since which the check has this health.
    pub since: u64,
    /// Recent transitions, newest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<Transition>,
}

/// A source as the snapshot reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceStatus {
    pub id: String,
    pub name: String,
    /// The worst of its checks, `down` when the system cannot be reached.
    pub health: Health,
    /// Why the last polls failed (only once the failure is confirmed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub checks: Vec<CheckStatus>,
    /// Unix time of the last successful poll.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_success: Option<u64>,
}

/// Counts over all checks (a source that cannot be reached counts as one `down`, one that has not
/// answered yet as one `unknown`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub ok: usize,
    pub unknown: usize,
    pub degraded: usize,
    pub down: usize,
}

impl Summary {
    /// The worst health present; `None` without any check.
    pub fn worst(&self) -> Option<Health> {
        if self.down > 0 {
            Some(Health::Down)
        } else if self.degraded > 0 {
            Some(Health::Degraded)
        } else if self.unknown > 0 {
            Some(Health::Unknown)
        } else if self.ok > 0 {
            Some(Health::Ok)
        } else {
            None
        }
    }

    /// Checks that need attention.
    pub fn problems(&self) -> usize {
        self.degraded + self.down
    }
}

/// Everything the hub knows, as published to subscribers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct StatusSnapshot {
    pub sources: Vec<SourceStatus>,
    pub summary: Summary,
}

impl StatusSnapshot {
    pub(crate) fn from_sources(sources: Vec<SourceStatus>) -> Self {
        let mut summary = Summary::default();
        for s in &sources {
            if s.error.is_some() {
                summary.down += 1;
                continue;
            }
            if s.last_success.is_none() {
                summary.unknown += 1;
                continue;
            }
            for c in &s.checks {
                match c.health {
                    Health::Ok => summary.ok += 1,
                    Health::Unknown => summary.unknown += 1,
                    Health::Degraded => summary.degraded += 1,
                    Health::Down => summary.down += 1,
                }
            }
        }
        Self { sources, summary }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_order_and_summary() {
        assert_eq!(Health::Ok.worst(Health::Degraded), Health::Degraded);
        assert_eq!(Health::Down.worst(Health::Unknown), Health::Down);
        let check = |h| CheckStatus {
            id: "x".into(),
            title: "x".into(),
            health: h,
            detail: None,
            url: None,
            since: 0,
            history: Vec::new(),
        };
        let s = StatusSnapshot::from_sources(vec![
            SourceStatus {
                id: "a".into(),
                name: "A".into(),
                health: Health::Degraded,
                error: None,
                checks: vec![check(Health::Ok), check(Health::Degraded)],
                last_success: Some(1),
            },
            SourceStatus {
                id: "b".into(),
                name: "B".into(),
                health: Health::Down,
                error: Some("unreachable".into()),
                checks: vec![check(Health::Ok)],
                last_success: None,
            },
        ]);
        assert_eq!(
            s.summary,
            Summary {
                ok: 1,
                unknown: 0,
                degraded: 1,
                down: 1
            }
        );
        assert_eq!(s.summary.worst(), Some(Health::Down));
        // A source that has not answered yet counts as unknown.
        let waiting = StatusSnapshot::from_sources(vec![SourceStatus {
            id: "c".into(),
            name: "C".into(),
            health: Health::Unknown,
            error: None,
            checks: vec![],
            last_success: None,
        }]);
        assert_eq!(waiting.summary.unknown, 1);
        assert_eq!(s.summary.problems(), 2);
        assert_eq!(Summary::default().worst(), None);
        assert_eq!(serde_json::to_value(Health::Degraded).unwrap(), "degraded");
    }
}
