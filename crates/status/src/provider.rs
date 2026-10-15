//! The checks as search results (`!`): problems first, every check with a search text.

use async_trait::async_trait;
use scry_core::{
    Action, ActionKind, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query,
    Risk, Tone,
};

use crate::hub::Hub;
use crate::model::{CheckStatus, Health, SourceStatus};

/// Searches the state of the status hub.
pub struct StatusProvider {
    hub: Hub,
    german: bool,
}

impl std::fmt::Debug for StatusProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StatusProvider").finish_non_exhaustive()
    }
}

/// The badge text and tone of a health.
pub fn health_badge(h: Health, german: bool) -> Badge {
    let (de, en, tone) = match h {
        Health::Ok => ("ok", "ok", Tone::Ok),
        Health::Unknown => ("unbekannt", "unknown", Tone::Neutral),
        Health::Degraded => ("beeinträchtigt", "degraded", Tone::Warning),
        Health::Down => ("gestört", "down", Tone::Error),
    };
    Badge::new(if german { de } else { en }, tone)
}

impl StatusProvider {
    pub fn new(hub: Hub, german: bool) -> Self {
        Self { hub, german }
    }

    fn check_item(&self, source: &SourceStatus, c: &CheckStatus, order: f32) -> Item {
        let de = self.german;
        let subtitle = match &c.detail {
            Some(d) => format!("{} · {d}", source.name),
            None => source.name.clone(),
        };
        let mut item = Item::new(format!("{}/{}", source.id, c.id), c.title.clone())
            .subtitle(subtitle)
            .icon(Icon::Builtin("activity".to_owned()))
            .badge(health_badge(c.health, de))
            .keyword(source.name.clone())
            .relevance(order);
        if let Some(url) = &c.url {
            item = item.action(Action::new(
                "open",
                if de { "Öffnen" } else { "Open" },
                Risk::Safe,
                ActionKind::Open {
                    target: url.clone(),
                },
            ));
        }
        let text = c.detail.clone().unwrap_or_else(|| c.title.clone());
        let mut rows = vec![
            ("System".to_owned(), source.name.clone()),
            (
                (if de { "Zustand" } else { "State" }).to_owned(),
                health_badge(c.health, de).text,
            ),
        ];
        if let Some(d) = &c.detail {
            rows.push(("Details".to_owned(), d.clone()));
        }
        item.preview(Preview::Table(rows)).action(Action::copy(
            "copy",
            if de { "Text kopieren" } else { "Copy text" },
            text,
        ))
    }

    fn source_error_item(&self, source: &SourceStatus, error: &str) -> Item {
        let de = self.german;
        Item::new(format!("{}/unreachable", source.id), source.name.clone())
            .subtitle(error.to_owned())
            .icon(Icon::Builtin("alert".to_owned()))
            .badge(health_badge(Health::Down, de))
            .relevance(1.0)
            .action(Action::copy(
                "copy",
                if de { "Fehler kopieren" } else { "Copy error" },
                format!("{}: {error}", source.name),
            ))
    }
}

#[async_trait]
impl Provider for StatusProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local("status", "Status")
            .keyword("!")
            .global(false)
            .icon(Icon::Builtin("activity".to_owned()))
            .transient()
            .unaudited()
    }

    /// `!` alone lists what needs attention (or a single "all fine"), `!text` searches every
    /// check.
    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        let snap = self.hub.snapshot();
        let de = self.german;
        let only_problems = query.is_empty();
        let mut out = Vec::new();
        for source in &snap.sources {
            if let Some(e) = &source.error {
                out.push(self.source_error_item(source, e));
                continue;
            }
            for c in &source.checks {
                if only_problems && c.health < Health::Degraded {
                    continue;
                }
                // Problems first, then by the search engine's matching.
                let order = match c.health {
                    Health::Down => 0.95,
                    Health::Degraded => 0.9,
                    _ => 0.5,
                };
                let mut item = self.check_item(source, c, order);
                if !only_problems {
                    // With search text the engine matches titles; problems still rank higher.
                    item.relevance = None;
                }
                out.push(item);
            }
        }
        if only_problems && out.is_empty() {
            let text = if snap.sources.is_empty() {
                if de {
                    "Keine Systeme mit Status eingerichtet"
                } else {
                    "No systems with status configured"
                }
            } else if de {
                "Alles in Ordnung"
            } else {
                "Everything is fine"
            };
            out.push(
                Item::new("all-fine", text)
                    .subtitle(if de {
                        format!("{} Prüfungen", snap.summary.ok)
                    } else {
                        format!("{} checks", snap.summary.ok)
                    })
                    .icon(Icon::Builtin("activity".to_owned()))
                    .badge(health_badge(Health::Ok, de))
                    .relevance(1.0)
                    .action(Action::new(
                        "list",
                        if de { "Alle zeigen" } else { "Show all" },
                        Risk::Safe,
                        ActionKind::SetQuery {
                            text: "! ".to_owned(),
                        },
                    )),
            );
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Check, StatusSource};
    use std::sync::Arc;
    use std::time::Duration;

    struct Fixed(Result<Vec<Check>, ProviderError>);

    #[async_trait]
    impl StatusSource for Fixed {
        fn id(&self) -> String {
            "px".into()
        }
        fn name(&self) -> String {
            "Proxmox".into()
        }
        fn interval(&self) -> Duration {
            Duration::from_secs(10)
        }
        async fn poll(&self) -> Result<Vec<Check>, ProviderError> {
            self.0.clone()
        }
    }

    async fn hub_with(result: Result<Vec<Check>, ProviderError>, polls: usize) -> Hub {
        let hub = Hub::new(tokio::runtime::Handle::current());
        hub.set_sources(vec![Arc::new(Fixed(result))]);
        let mut rx = hub.subscribe();
        for _ in 0..polls {
            tokio::time::advance(Duration::from_secs(12)).await;
            let _ = tokio::time::timeout(Duration::from_secs(1), rx.changed()).await;
        }
        hub
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("!{text}"),
            text: text.into(),
            keyword: Some("!".into()),
            generation: 1,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn problems_first_and_all_fine() {
        let hub = hub_with(
            Ok(vec![
                Check::new("node/pve1", "pve1", Health::Ok),
                Check::new("vm/100", "web", Health::Down)
                    .detail("stopped")
                    .url("https://pve.example.internal"),
            ]),
            1,
        )
        .await;
        let p = StatusProvider::new(hub.clone(), true);
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 1, "only the problem");
        assert_eq!(items[0].title, "web");
        assert_eq!(items[0].badges[0].text, "gestört");
        assert_eq!(items[0].subtitle.as_deref(), Some("Proxmox · stopped"));
        assert_eq!(items[0].actions[0].id, "open");
        let all = p.search(&q("pve")).await.unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|i| i.relevance.is_none()));

        let fine = hub_with(Ok(vec![Check::new("n", "n", Health::Ok)]), 1).await;
        let items = StatusProvider::new(fine, false)
            .search(&q(""))
            .await
            .unwrap();
        assert_eq!(items[0].title, "Everything is fine");
        assert_eq!(
            items[0].actions[0].kind,
            ActionKind::SetQuery { text: "! ".into() }
        );
    }

    #[tokio::test(start_paused = true)]
    async fn unreachable_systems_are_listed() {
        let hub = hub_with(Err(ProviderError::failed("connection refused")), 2).await;
        let items = StatusProvider::new(hub, false)
            .search(&q(""))
            .await
            .unwrap();
        assert_eq!(items[0].title, "Proxmox");
        assert_eq!(items[0].subtitle.as_deref(), Some("connection refused"));
        assert_eq!(items[0].badges[0].text, "down");
    }
}
