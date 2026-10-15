//! The calculator as a search provider (`=`, and in every search).

use scry_core::{
    Action, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query, async_trait,
};

use crate::calc::{
    Answer, Locale, answer, format_number, format_number_to, measure_decimals, plain_number,
    plain_number_to,
};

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
        let expression = input.trim().trim_start_matches('=').trim();
        // Title, copied result, subtitle, and the calculation as text ("2*(3+4) = 14").
        let (title, copy, subtitle, calculation) = match answer(input, l)? {
            Answer::Number { value, expression } => {
                let title = format_number(value, l);
                let calculation = format!("{expression} = {title}");
                (
                    title,
                    plain_number(value, l),
                    format!("= {expression}"),
                    calculation,
                )
            }
            Answer::Base { text, value } => {
                let calculation = format!("{expression} = {text}");
                (text.clone(), text, format!("{value}"), calculation)
            }
            Answer::Conversion(c) => {
                // Measured values: four decimals are plenty (6.2137 mi, not 6.2137119224 mi).
                let decimals = measure_decimals(c.result);
                let title = format!("{} {}", format_number_to(c.result, l, decimals), c.to);
                let from = format!("{} {}", format_number(c.value, l), c.from);
                (
                    title.clone(),
                    plain_number_to(c.result, l, decimals),
                    format!("{from} → {}", c.to),
                    format!("{from} = {title}"),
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
                .action(Action::copy("copy-calculation", copy_all, calculation))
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
        assert_eq!(conv[0].title, "6,2137 mi");
        let copy = |items: &[Item], id: &str| match &items[0].find_action(id).unwrap().kind {
            scry_core::ActionKind::Copy { text } => text.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(copy(&conv, "copy"), "6,2137");
        assert_eq!(copy(&conv, "copy-calculation"), "10 km = 6,2137 mi");
        // German input with a dot, and the documented example without parentheses.
        let items = p.search(&Query::new("1.5 * 2", 1)).await.unwrap();
        assert_eq!(items[0].title, "3");
        assert_eq!(copy(&items, "copy-calculation"), "1.5 * 2 = 3");
        let en = CalcProvider::new(Locale::En);
        let items = en.search(&Query::new("=sqrt 2", 1)).await.unwrap();
        assert_eq!(items[0].title, "1.4142135624");
        let items = en.search(&Query::new("255 in hex", 1)).await.unwrap();
        assert_eq!(copy(&items, "copy-calculation"), "255 in hex = 0xFF");
    }
}
