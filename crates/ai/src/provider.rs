//! The launcher's results: "Ask Claude Code: …" for `cc`, "Ask Codex: …" for `cx`, and the
//! default program for `ai`.
//!
//! Typing never sends anything: the provider only describes the question. It holds no hub and
//! cannot start a program; Enter in the launcher hands the question to the answer view, which
//! asks through the app (`ai_ask`). The results are transient (not remembered, never "recent")
//! and unaudited (asking changes no system).

use std::sync::Arc;

use scry_core::{
    Action, ActionKind, ActionOutcome, Icon, Item, Provider, ProviderError, ProviderInfo, Query,
    Risk, async_trait,
};

use crate::tool::Tool;

/// The action id the launcher recognises as "ask in the answer view".
pub const ASK_ACTION: &str = "ai.ask";

/// One keyword of the AI tools.
#[derive(Debug, Clone)]
pub struct AiProvider {
    id: &'static str,
    keyword: &'static str,
    tool: Tool,
    german: bool,
}

impl AiProvider {
    /// The provider of `keyword` (`ai`, `cc`, `cx`) asking `tool`.
    pub fn new(id: &'static str, keyword: &'static str, tool: Tool, german: bool) -> Self {
        Self {
            id,
            keyword,
            tool,
            german,
        }
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    fn name(&self) -> String {
        if self.id == "ai" {
            let ai = if self.german { "KI" } else { "AI" };
            format!("{ai} ({})", self.tool.name())
        } else {
            self.tool.name().to_owned()
        }
    }
}

#[async_trait]
impl Provider for AiProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local(self.id, self.name())
            .keyword(self.keyword)
            .global(false)
            .icon(Icon::Builtin("sparkles".to_owned()))
            .unaudited()
            .transient()
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        let text = query.text.trim();
        let name = self.tool.name();
        let icon = Icon::Builtin("sparkles".to_owned());
        if text.is_empty() {
            let (title, subtitle) = if self.german {
                (
                    format!("{name} fragen …"),
                    format!("Frage nach „{}“ eingeben; Enter sendet sie", self.keyword),
                )
            } else {
                (
                    format!("Ask {name}…"),
                    format!("Type a question after \"{}\"; Enter sends it", self.keyword),
                )
            };
            return Ok(vec![
                Item::new("hint", title)
                    .subtitle(subtitle)
                    .icon(icon)
                    .relevance(1.0),
            ]);
        }
        let shown = crate::error::shorten(text, 200);
        let (title, subtitle, label) = if self.german {
            (
                format!("{name} fragen: {shown}"),
                format!("Enter sendet die Frage an {name} – über dein eigenes Konto"),
                "Fragen",
            )
        } else {
            (
                format!("Ask {name}: {shown}"),
                format!("Enter sends the question to {name}, with your own account"),
                "Ask",
            )
        };
        Ok(vec![
            Item::new("ask", title)
                .subtitle(subtitle)
                .icon(icon)
                .relevance(1.0)
                .action(Action::new(
                    ASK_ACTION,
                    label,
                    Risk::Safe,
                    ActionKind::Invoke {
                        command: ASK_ACTION.to_owned(),
                        args: serde_json::json!({ "tool": self.tool, "question": text }),
                    },
                )),
        ])
    }

    /// Asking goes through the answer view, not through the engine.
    async fn execute(
        &self,
        _item_id: &str,
        command: &str,
        _args: &serde_json::Value,
    ) -> Result<ActionOutcome, ProviderError> {
        Err(ProviderError::unsupported(format!(
            "{command}: questions are asked in the launcher's answer view"
        ))
        .with_code("ai-answer-view"))
    }
}

/// The providers of the configuration: `ai` (the default program), `cc` and `cx` for the
/// programs that are switched on. None when the AI tools are off.
pub fn ai_providers(config: &scry_config::Ai, german: bool) -> Vec<Arc<dyn Provider>> {
    if !config.enabled {
        return Vec::new();
    }
    let mut out: Vec<Arc<dyn Provider>> = Vec::new();
    if let Some(default) = config.effective_default() {
        out.push(Arc::new(AiProvider::new(
            "ai",
            "ai",
            default.into(),
            german,
        )));
    }
    if config.claude.enabled {
        out.push(Arc::new(AiProvider::new(
            "ai.claude",
            "cc",
            Tool::Claude,
            german,
        )));
    }
    if config.codex.enabled {
        out.push(Arc::new(AiProvider::new(
            "ai.codex",
            "cx",
            Tool::Codex,
            german,
        )));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str, keyword: &str) -> Query {
        Query {
            raw: format!("{keyword} {text}"),
            text: text.to_owned(),
            keyword: Some(keyword.to_owned()),
            generation: 1,
        }
    }

    #[tokio::test]
    async fn describes_the_question_without_sending_it() {
        let p = AiProvider::new("ai.claude", "cc", Tool::Claude, true);
        let info = p.info();
        assert!(!info.global && info.transient && !info.audit && !info.remote);
        assert_eq!(info.keyword.as_deref(), Some("cc"));

        let items = p.search(&query("wie spät ist es?", "cc")).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Claude Code fragen: wie spät ist es?");
        let action = &items[0].actions[0];
        assert_eq!(action.id, ASK_ACTION);
        assert_eq!(action.risk, Risk::Safe);
        assert_eq!(
            action.kind,
            ActionKind::Invoke {
                command: ASK_ACTION.to_owned(),
                args: serde_json::json!({"tool": "claude", "question": "wie spät ist es?"}),
            }
        );
        // Running the action through the engine sends nothing either.
        let e = p
            .execute("ask", ASK_ACTION, &action_args(action))
            .await
            .unwrap_err();
        assert_eq!(e.code.as_deref(), Some("ai-answer-view"));

        let hint = p.search(&query("", "cc")).await.unwrap();
        assert!(
            hint[0].actions.is_empty(),
            "nothing to run without a question"
        );
        assert_eq!(hint[0].title, "Claude Code fragen …");
    }

    fn action_args(a: &Action) -> serde_json::Value {
        match &a.kind {
            ActionKind::Invoke { args, .. } => args.clone(),
            _ => serde_json::Value::Null,
        }
    }

    #[tokio::test]
    async fn english_titles_and_long_questions() {
        let p = AiProvider::new("ai", "ai", Tool::Codex, false);
        assert_eq!(p.info().name, "AI (Codex)");
        let long = "x".repeat(500);
        let items = p.search(&query(&long, "ai")).await.unwrap();
        assert!(items[0].title.starts_with("Ask Codex: xxx"));
        assert!(items[0].title.chars().count() < 220);
        // The question itself is complete.
        assert_eq!(action_args(&items[0].actions[0])["question"], long.as_str());
    }

    #[test]
    fn providers_follow_the_configuration() {
        let ids = |c: &scry_config::Ai| -> Vec<(String, Option<String>)> {
            ai_providers(c, false)
                .iter()
                .map(|p| (p.info().id, p.info().keyword))
                .collect()
        };
        let mut c = scry_config::Ai::default();
        assert_eq!(
            ids(&c),
            [
                ("ai".to_owned(), Some("ai".to_owned())),
                ("ai.claude".to_owned(), Some("cc".to_owned())),
                ("ai.codex".to_owned(), Some("cx".to_owned()))
            ]
        );
        c.claude.enabled = false;
        let p = ai_providers(&c, false);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].info().name, "AI (Codex)");
        c.enabled = false;
        assert!(ai_providers(&c, false).is_empty());
    }
}
