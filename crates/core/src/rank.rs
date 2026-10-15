//! Ranking of results.
//!
//! The score of a result combines
//!
//! * **match quality** `m` (0–1.25): case-insensitive fuzzy match of the query words against the title, the
//!   item's keywords and the subtitle (weighted 1.0 / 0.9 / 0.7), normalised by the best possible
//!   score for the query length, plus a bonus for exact (+0.25) and prefix (+0.1) title matches.
//!   Providers that decide relevance themselves set [`Item::relevance`] instead;
//! * **frecency** `f` (0–1): how often and how recently the result was chosen, with a strong
//!   boost for results chosen after typing a query that starts like the current one;
//! * the **provider weight** `w` (0.1–3.0).
//!
//! `score = (0.7·m + 0.3·f) · w`. Results that match no field are dropped.

use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::model::Item;

const MATCH_WEIGHT: f32 = 0.7;
const FRECENCY_WEIGHT: f32 = 0.3;

/// Fuzzy matcher for one query; reuse it for every item of the query.
pub struct QueryMatcher {
    matcher: Matcher,
    pattern: Pattern,
    /// Characters of the pattern without whitespace (for normalisation).
    needle_chars: usize,
    needle_lower: String,
    buf: Vec<char>,
}

impl std::fmt::Debug for QueryMatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QueryMatcher")
            .field("needle", &self.needle_lower)
            .finish_non_exhaustive()
    }
}

impl QueryMatcher {
    pub fn new(text: &str) -> Self {
        // Plain fuzzy atoms per word: no fzf syntax, so "!" or "^" in a query are literal.
        let pattern = Pattern::new(
            text,
            CaseMatching::Ignore,
            Normalization::Smart,
            AtomKind::Fuzzy,
        );
        let needle_chars = text.chars().filter(|c| !c.is_whitespace()).count();
        Self {
            matcher: Matcher::new(Config::DEFAULT),
            pattern,
            needle_chars,
            needle_lower: text.trim().to_lowercase(),
            buf: Vec::new(),
        }
    }

    /// Normalised score of one text (0–1), `None` if it does not match.
    fn score_text(&mut self, haystack: &str) -> Option<f32> {
        if self.needle_chars == 0 {
            return Some(1.0);
        }
        let score = self
            .pattern
            .score(Utf32Str::new(haystack, &mut self.buf), &mut self.matcher)?;
        // A perfect prefix match scores about 24 per character plus a first-character bonus.
        #[allow(clippy::cast_precision_loss)]
        let best = (24 * self.needle_chars + 8) as f32;
        #[allow(clippy::cast_precision_loss)]
        let normalised = score as f32 / best;
        Some(normalised.min(1.0))
    }

    /// Match quality of an item (see the module documentation), `None` if nothing matches.
    pub fn match_quality(&mut self, item: &Item) -> Option<f32> {
        if let Some(r) = item.relevance {
            // `relevance` is a public field: a provider may have set it directly.
            return r.is_finite().then(|| r.clamp(0.0, 1.0));
        }
        if self.needle_chars == 0 {
            return Some(1.0);
        }
        let mut best = self.score_text(&item.title);
        for k in &item.keywords {
            best = max_opt(best, self.score_text(k).map(|s| s * 0.9));
        }
        if let Some(sub) = &item.subtitle {
            best = max_opt(best, self.score_text(sub).map(|s| s * 0.7));
        }
        let mut m = best?;
        let title = item.title.to_lowercase();
        if title == self.needle_lower {
            m += 0.25;
        } else if title.starts_with(&self.needle_lower) {
            m += 0.1;
        }
        Some(m)
    }
}

fn max_opt(a: Option<f32>, b: Option<f32>) -> Option<f32> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, None) => x,
        (None, y) => y,
    }
}

/// Combines the parts of the score.
pub fn combine(match_quality: f32, frecency: f32, weight: f32) -> f32 {
    (MATCH_WEIGHT * match_quality + FRECENCY_WEIGHT * frecency.clamp(0.0, 1.0)) * weight
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str) -> Item {
        Item::new(title, title)
    }

    fn q(m: &mut QueryMatcher, title: &str) -> Option<f32> {
        m.match_quality(&item(title))
    }

    #[test]
    fn exact_beats_prefix_beats_fuzzy() {
        let mut m = QueryMatcher::new("web");
        let exact = q(&mut m, "web").unwrap();
        let prefix = q(&mut m, "webserver").unwrap();
        let inner = q(&mut m, "my-web-app").unwrap();
        let fuzzy = q(&mut m, "w_e_b").unwrap();
        assert!(exact > prefix, "{exact} > {prefix}");
        assert!(prefix > inner, "{prefix} > {inner}");
        assert!(inner > fuzzy, "{inner} > {fuzzy}");
        assert!(q(&mut m, "nothing").is_none());
    }

    #[test]
    fn words_match_in_any_order_and_case() {
        let mut m = QueryMatcher::new("docker vm");
        assert!(q(&mut m, "VM Docker 01").is_some());
        assert!(q(&mut m, "vm-docker-02").is_some());
        assert!(q(&mut m, "docker host").is_none());
    }

    #[test]
    fn special_characters_are_literal() {
        let mut m = QueryMatcher::new("!x");
        assert!(q(&mut m, "!x").is_some());
        assert!(q(&mut m, "y").is_none());
    }

    #[test]
    fn keywords_and_subtitles_match_with_lower_weight() {
        let mut m = QueryMatcher::new("immich");
        let by_title = q(&mut m, "immich").unwrap();
        let by_keyword = m
            .match_quality(&Item::new("1", "Photos").keyword("immich"))
            .unwrap();
        let by_subtitle = m
            .match_quality(&Item::new("2", "Photos").subtitle("immich server"))
            .unwrap();
        assert!(by_title > by_keyword && by_keyword > by_subtitle);
    }

    #[test]
    fn provided_relevance_is_used_verbatim() {
        let mut m = QueryMatcher::new("2+2");
        let it = Item::new("calc", "4").relevance(0.95);
        assert_eq!(m.match_quality(&it), Some(0.95));
        assert_eq!(Item::new("x", "y").relevance(f32::NAN).relevance, Some(0.0));
        assert_eq!(Item::new("x", "y").relevance(7.0).relevance, Some(1.0));
    }

    #[test]
    fn empty_query_matches_everything() {
        let mut m = QueryMatcher::new("  ");
        assert_eq!(q(&mut m, "anything"), Some(1.0));
    }

    #[test]
    fn combine_weights() {
        assert!((combine(1.0, 0.0, 1.0) - 0.7).abs() < 1e-6);
        assert!((combine(1.0, 1.0, 2.0) - 2.0).abs() < 1e-6);
        assert!(combine(0.5, 2.0, 1.0) <= 0.65 + 1e-6, "frecency is clamped");
    }

    #[test]
    fn umlauts_normalise() {
        let mut m = QueryMatcher::new("kuche");
        assert!(q(&mut m, "Küche Deckenlampe").is_some());
    }
}
