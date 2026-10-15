//! Web search shortcuts: one provider per configured engine.

use std::sync::Arc;

use scry_config::WebEngine;
use scry_core::{Action, Icon, Item, Provider, ProviderError, ProviderInfo, Query, async_trait};

/// Searches the web with one engine.
#[derive(Debug)]
pub struct WebSearchProvider {
    engine: WebEngine,
    german: bool,
}

/// Percent-encodes a search text for any part of a URL (spaces become `%20`).
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl WebSearchProvider {
    pub fn new(engine: WebEngine, german: bool) -> Self {
        Self { engine, german }
    }

    /// Provider id: `web.<keyword>` with characters outside `[a-z0-9]` replaced.
    pub fn id_for(keyword: &str) -> String {
        let safe: String = keyword
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        format!("web.{safe}")
    }

    fn address(&self, text: &str) -> String {
        if text.is_empty() {
            // The engine's start page.
            return url::Url::parse(&self.engine.url.replace("{query}", "")).map_or_else(
                |_| self.engine.url.replace("{query}", ""),
                |u| u.origin().ascii_serialization(),
            );
        }
        self.engine.url.replace("{query}", &encode(text))
    }
}

#[async_trait]
impl Provider for WebSearchProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local(Self::id_for(&self.engine.keyword), self.engine.name.clone())
            .keyword(self.engine.keyword.clone())
            .global(self.engine.global)
            .weight(0.6)
            .icon(Icon::Builtin("globe".to_owned()))
            .transient()
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        let text = query.text.trim();
        let title = match (text.is_empty(), self.german) {
            (true, true) => format!("{} öffnen", self.engine.name),
            (true, false) => format!("Open {}", self.engine.name),
            (false, true) => format!("„{text}“ mit {} suchen", self.engine.name),
            (false, false) => format!("Search {} for “{text}”", self.engine.name),
        };
        let address = self.address(text);
        // Scoped by keyword (or as fallback) the result belongs on top; in a global search it is
        // a last resort.
        let relevance = if query.keyword.is_some() || !self.engine.global {
            1.0
        } else {
            0.05
        };
        Ok(vec![
            Item::new("search", title)
                .subtitle(address.clone())
                .icon(Icon::Builtin("globe".to_owned()))
                .relevance(relevance)
                .action(Action::open(address.clone()))
                .action(Action::copy(
                    "copy-url",
                    if self.german {
                        "Adresse kopieren"
                    } else {
                        "Copy address"
                    },
                    address,
                )),
        ])
    }
}

/// Providers for the configured engines.
pub fn web_providers(engines: &[WebEngine], german: bool) -> Vec<Arc<dyn Provider>> {
    engines
        .iter()
        .map(|e| Arc::new(WebSearchProvider::new(e.clone(), german)) as Arc<dyn Provider>)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(url: &str) -> WebEngine {
        WebEngine {
            keyword: "g".into(),
            name: "Google".into(),
            url: url.into(),
            global: false,
        }
    }

    #[test]
    fn encoding() {
        assert_eq!(encode("a b&c=ä/"), "a%20b%26c%3D%C3%A4%2F");
        assert_eq!(encode("v1.2_x~-"), "v1.2_x~-");
    }

    #[tokio::test]
    async fn builds_search_and_start_page_addresses() {
        let p = WebSearchProvider::new(engine("https://www.google.com/search?q={query}"), true);
        let q = Query {
            raw: "g rust tauri".into(),
            text: "rust tauri".into(),
            keyword: Some("g".into()),
            generation: 1,
        };
        let items = p.search(&q).await.unwrap();
        assert_eq!(items[0].title, "„rust tauri“ mit Google suchen");
        assert_eq!(
            items[0].actions[0].kind,
            scry_core::ActionKind::Open {
                target: "https://www.google.com/search?q=rust%20tauri".into()
            }
        );
        let start = p
            .search(&Query {
                text: String::new(),
                ..q
            })
            .await
            .unwrap();
        assert_eq!(
            start[0].actions[0].kind,
            scry_core::ActionKind::Open {
                target: "https://www.google.com".into()
            }
        );
    }

    #[test]
    fn ids_are_safe() {
        assert_eq!(WebSearchProvider::id_for("G"), "web.g");
        assert_eq!(WebSearchProvider::id_for("a:b"), "web.a_b");
    }
}
