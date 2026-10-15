//! Queries and keyword routing.
//!
//! A keyword scopes a search to the providers that own it:
//!
//! * word keywords ("px", "ha") activate when followed by a space: `px web` searches Proxmox for
//!   "web", `px ` lists everything of Proxmox, `px` alone is an ordinary search for "px";
//! * symbol keywords ("=", ">", "?") activate immediately: `=2*21` goes to the calculator.
//!
//! Keywords are compared case-insensitively. Several providers may share a keyword.

use serde::Serialize;

/// A query as a provider sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Query {
    /// The complete input.
    pub raw: String,
    /// The input without the keyword, trimmed.
    pub text: String,
    /// The keyword that scoped the query, lower case.
    pub keyword: Option<String>,
    /// Increases with every keystroke; results of older generations are discarded.
    pub generation: u64,
}

impl Query {
    pub fn new(raw: impl Into<String>, generation: u64) -> Self {
        let raw = raw.into();
        let text = raw.trim().to_owned();
        Self {
            raw,
            text,
            keyword: None,
            generation,
        }
    }

    /// No search text (a bare keyword or an empty launcher).
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The words of the search text.
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.text.split_whitespace()
    }
}

/// Returns `true` for keywords made only of symbols, which activate without a space.
pub fn is_symbol_keyword(keyword: &str) -> bool {
    !keyword.is_empty() && !keyword.chars().any(char::is_alphanumeric)
}

/// Splits `raw` into a matched keyword and the remaining text.
///
/// `keywords` are lower case. Returns `None` if no keyword applies.
pub fn split_keyword<'k>(
    raw: &str,
    keywords: impl IntoIterator<Item = &'k str>,
) -> Option<(String, String)> {
    let input = raw.trim_start();
    let lower = input.to_lowercase();
    let mut best: Option<&str> = None;
    for k in keywords {
        let matches = if is_symbol_keyword(k) {
            lower.starts_with(k)
        } else {
            // The keyword, then whitespace.
            lower
                .strip_prefix(k)
                .is_some_and(|rest| rest.starts_with(char::is_whitespace))
        };
        if matches && best.is_none_or(|b| k.len() > b.len()) {
            best = Some(k);
        }
    }
    let keyword = best?;
    // `to_lowercase` can change lengths (e.g. 'İ' becomes two characters), so walk the original
    // input until its lower-case form covers the keyword.
    let mut covered = 0usize;
    let mut split_at = input.len();
    for (index, c) in input.char_indices() {
        if covered >= keyword.len() {
            split_at = index;
            break;
        }
        covered += c.to_lowercase().map(char::len_utf8).sum::<usize>();
    }
    Some((keyword.to_owned(), input[split_at..].trim().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KW: &[&str] = &["px", "ha", "=", ">", "px2", "=="];

    fn split(raw: &str) -> Option<(String, String)> {
        split_keyword(raw, KW.iter().copied())
    }

    #[test]
    fn word_keywords_need_a_space() {
        assert_eq!(split("px web"), Some(("px".into(), "web".into())));
        assert_eq!(split("PX  web  "), Some(("px".into(), "web".into())));
        assert_eq!(split("px "), Some(("px".into(), String::new())));
        assert_eq!(split("px"), None);
        assert_eq!(split("pxweb"), None);
        assert_eq!(split("  ha licht"), Some(("ha".into(), "licht".into())));
    }

    #[test]
    fn longest_keyword_wins() {
        assert_eq!(split("px2 x"), Some(("px2".into(), "x".into())));
        assert_eq!(split("==1"), Some(("==".into(), "1".into())));
    }

    #[test]
    fn symbol_keywords_activate_immediately() {
        assert_eq!(split("=2*21"), Some(("=".into(), "2*21".into())));
        assert_eq!(split(">reload"), Some((">".into(), "reload".into())));
        assert!(is_symbol_keyword("?"));
        assert!(!is_symbol_keyword("g"));
        assert!(!is_symbol_keyword(""));
    }

    #[test]
    fn query_helpers() {
        let q = Query::new("  hello world ", 3);
        assert_eq!(q.text, "hello world");
        assert_eq!(q.words().collect::<Vec<_>>(), ["hello", "world"]);
        assert!(!q.is_empty());
        assert!(Query::new("   ", 1).is_empty());
    }

    #[test]
    fn unicode_case_folding_keeps_the_rest_intact() {
        // "İ" lower-cases to "i" plus a combining dot: one character becomes two.
        let kws = ["i\u{307}x"];
        assert_eq!(
            split_keyword("İx Äpfel", kws),
            Some(("i\u{307}x".into(), "Äpfel".into()))
        );
        assert_eq!(
            split_keyword("ÄX ü", ["äx"]),
            Some(("äx".into(), "ü".into()))
        );
    }
}
