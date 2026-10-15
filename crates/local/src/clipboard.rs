//! Recently copied results (`cb`): the texts Scry itself put on the clipboard, to copy them
//! again. The list lives in memory only (never on disk) and ends with the process; it is not a
//! history of the system clipboard (Windows has Win+V for that).

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use parking_lot::Mutex;
use scry_core::{
    Action, Icon, Item, Platform, PlatformError, Preview, Provider, ProviderError, ProviderInfo,
    Query, async_trait,
};

/// Entries kept.
pub const CAPACITY: usize = 20;
/// Longer texts are not kept (whole files, logs).
pub const MAX_CHARS: usize = 10_000;

/// The texts copied through Scry, newest first.
#[derive(Debug, Default)]
pub struct CopyLog {
    entries: Mutex<VecDeque<(String, SystemTime)>>,
}

impl CopyLog {
    /// Remembers `text`; copying it again moves it to the front.
    pub fn record(&self, text: &str) {
        if text.trim().is_empty() || text.chars().count() > MAX_CHARS {
            return;
        }
        let mut e = self.entries.lock();
        e.retain(|(t, _)| t != text);
        e.push_front((text.to_owned(), SystemTime::now()));
        e.truncate(CAPACITY);
    }

    pub fn entries(&self) -> Vec<(String, SystemTime)> {
        self.entries.lock().iter().cloned().collect()
    }

    pub fn clear(&self) {
        self.entries.lock().clear();
    }
}

/// Runs the platform operations of another [`Platform`] and remembers what was copied.
pub struct LoggingPlatform {
    inner: Arc<dyn Platform>,
    log: Arc<CopyLog>,
}

impl std::fmt::Debug for LoggingPlatform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoggingPlatform").finish_non_exhaustive()
    }
}

impl LoggingPlatform {
    pub fn new(inner: Arc<dyn Platform>, log: Arc<CopyLog>) -> Self {
        Self { inner, log }
    }
}

impl Platform for LoggingPlatform {
    fn open(&self, target: &str) -> Result<(), PlatformError> {
        self.inner.open(target)
    }

    fn launch(
        &self,
        program: &Path,
        args: &[String],
        cwd: Option<&Path>,
        elevated: bool,
    ) -> Result<(), PlatformError> {
        self.inner.launch(program, args, cwd, elevated)
    }

    fn copy(&self, text: &str) -> Result<(), PlatformError> {
        self.inner.copy(text)?;
        self.log.record(text);
        Ok(())
    }

    fn reveal(&self, path: &Path) -> Result<(), PlatformError> {
        self.inner.reveal(path)
    }
}

/// "3 min ago" for the subtitle.
fn ago(at: SystemTime, now: SystemTime, german: bool) -> String {
    let secs = now.duration_since(at).map_or(0, |d| d.as_secs());
    let (n, de, en) = match secs {
        0..60 => return (if german { "gerade eben" } else { "just now" }).to_owned(),
        60..3600 => (secs / 60, "Min.", "min"),
        3600..86_400 => (secs / 3600, "Std.", "h"),
        _ => (secs / 86_400, "Tg.", "d"),
    };
    if german {
        format!("vor {n} {de}")
    } else {
        format!("{n} {en} ago")
    }
}

/// One line of at most 80 characters.
fn headline(text: &str) -> String {
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    let mut out: String = line.chars().take(80).collect();
    if line.chars().count() > 80 || text.trim().lines().count() > 1 {
        out.push('…');
    }
    out
}

/// Lists the recently copied texts.
pub struct ClipboardProvider {
    log: Arc<CopyLog>,
    german: bool,
}

impl std::fmt::Debug for ClipboardProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClipboardProvider").finish_non_exhaustive()
    }
}

impl ClipboardProvider {
    pub fn new(log: Arc<CopyLog>, german: bool) -> Self {
        Self { log, german }
    }
}

#[async_trait]
impl Provider for ClipboardProvider {
    fn info(&self) -> ProviderInfo {
        let name = if self.german {
            "Zuletzt kopiert"
        } else {
            "Recently copied"
        };
        ProviderInfo::local("clipboard", name)
            .keyword("cb")
            .global(false)
            .icon(Icon::Builtin("clipboard".to_owned()))
            .transient()
            .unaudited()
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        let de = self.german;
        let now = SystemTime::now();
        // Without text the newest come first; with text the engine matches and ranks (a fixed
        // relevance would keep every entry).
        let filtering = !query.text.trim().is_empty();
        Ok(self
            .log
            .entries()
            .into_iter()
            .enumerate()
            .map(|(i, (text, at))| {
                let item = Item::new(format!("{i}"), headline(&text))
                    .subtitle(ago(at, now, de))
                    .icon(Icon::Builtin("clipboard".to_owned()))
                    .keyword(text.clone())
                    .preview(Preview::Text(text.clone()))
                    .action(Action::copy(
                        "copy",
                        if de { "Erneut kopieren" } else { "Copy again" },
                        text,
                    ));
                if filtering {
                    item
                } else {
                    #[allow(clippy::cast_precision_loss)]
                    item.relevance(1.0 - i as f32 / 100.0)
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_core::{PlatformCall, RecordingPlatform};
    use std::time::Duration;

    #[test]
    fn keeps_the_newest_once_and_skips_huge_texts() {
        let log = CopyLog::default();
        for t in ["a", "b", "a", "  ", &"x".repeat(MAX_CHARS + 1)] {
            log.record(t);
        }
        let texts: Vec<_> = log.entries().into_iter().map(|(t, _)| t).collect();
        assert_eq!(texts, ["a", "b"]);
        for i in 0..30 {
            log.record(&i.to_string());
        }
        assert_eq!(log.entries().len(), CAPACITY);
        assert_eq!(log.entries()[0].0, "29");
        log.clear();
        assert!(log.entries().is_empty());
    }

    #[test]
    fn the_platform_records_successful_copies_only() {
        let inner = Arc::new(RecordingPlatform::default());
        let log = Arc::new(CopyLog::default());
        let p = LoggingPlatform::new(inner.clone(), log.clone());
        p.copy("42").unwrap();
        p.open("https://example.internal").unwrap();
        *inner.fail_with.lock() = Some("busy".into());
        assert!(p.copy("lost").is_err());
        assert_eq!(log.entries().len(), 1);
        assert_eq!(inner.calls.lock()[0], PlatformCall::Copy("42".into()));
    }

    #[tokio::test]
    async fn lists_newest_first_with_age_and_copy_action() {
        let log = Arc::new(CopyLog::default());
        log.record("first line\nsecond line");
        log.record("C:\\Users\\me\\report.pdf");
        let p = ClipboardProvider::new(log, true);
        let items = p.search(&Query::new("", 1)).await.unwrap();
        assert_eq!(items[0].title, "C:\\Users\\me\\report.pdf");
        assert_eq!(items[1].title, "first line…");
        assert_eq!(items[0].subtitle.as_deref(), Some("gerade eben"));
        assert!(items[0].relevance > items[1].relevance);
        assert!(matches!(&items[1].preview, Some(Preview::Text(t)) if t.contains("second line")));
        assert_eq!(items[1].actions[0].id, "copy");
        assert!(p.info().transient && !p.info().audit && !p.info().global);
    }

    #[test]
    fn ages() {
        let now = SystemTime::now();
        assert_eq!(ago(now, now, false), "just now");
        assert_eq!(ago(now - Duration::from_secs(150), now, true), "vor 2 Min.");
        assert_eq!(ago(now - Duration::from_secs(7300), now, false), "2 h ago");
        assert_eq!(
            ago(now - Duration::from_secs(3 * 86_400), now, true),
            "vor 3 Tg."
        );
    }
}
