//! The calculator as a search provider (`=`, and in every search).

use scry_core::{
    Action, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query, async_trait,
};

use crate::calc::{Answer, Locale, answer, format_number, plain_number};

/// Calculator provider.
#[derive(Debug)]
pub struct CalcProvider {
    locale: Locale,
}

impl CalcProvider {
    pub fn new(locale: Locale) -> Self {
        Self { locale }
    }

    fn item(&self, input: &str) -> Option<Item> {
        let l = self.locale;
        let (title, copy, subtitle) = match answer(input, l)? {
            Answer::Number { value, expression } => (
                format_number(value, l),
                plain_number(value, l),
                format!("= {expression}"),
            ),
            Answer::Base { text, value } => (text.clone(), text, format!("{value}")),
            Answer::Conversion(c) => {
                let result = format_number(c.result, l);
                (
                    format!("{result} {}", c.to),
                    plain_number(c.result, l),
                    format!("{} {} → {}", format_number(c.value, l), c.from, c.to),
                )
            }
        };
        let copy_label = if l == Locale::De {
            "Ergebnis kopieren"
        } else {
            "Copy result"
        };
        let copy_all = if l == Locale::De {
            "Rechnung kopieren"
        } else {
            "Copy calculation"
        };
        Some(
            Item::new("result", title.clone())
                .subtitle(subtitle.clone())
                .icon(Icon::Builtin("calculator".to_owned()))
                .relevance(1.0)
                .action(Action::copy("copy", copy_label, copy))
                .action(Action::copy(
                    "copy-calculation",
                    copy_all,
                    format!("{} {title}", subtitle.trim_start_matches("= ")),
                ))
                .preview(Preview::Text(format!("{}\n\n{title}", input.trim()))),
        )
    }
}

#[async_trait]
impl Provider for CalcProvider {
    fn info(&self) -> ProviderInfo {
        let name = if self.locale == Locale::De {
            "Rechner"
        } else {
            "Calculator"
        };
        ProviderInfo::local("calc", name)
            .keyword("=")
            .weight(1.2)
            .icon(Icon::Builtin("calculator".to_owned()))
            .transient()
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        Ok(self.item(&query.text).into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn answers_calculations_only() {
        let p = CalcProvider::new(Locale::De);
        let items = p.search(&Query::new("1,5 * 2", 1)).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "3");
        assert_eq!(items[0].relevance, Some(1.0));
        assert!(p.search(&Query::new("docker", 1)).await.unwrap().is_empty());
        let conv = p.search(&Query::new("10 km in mi", 1)).await.unwrap();
        assert_eq!(conv[0].title, "6,2137119224 mi");
    }
}
