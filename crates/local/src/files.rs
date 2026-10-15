//! File search through Everything (voidtools).
//!
//! The provider is platform-neutral: it asks a [`FileIndex`], which is Everything's IPC on
//! Windows (`files_win::EverythingIndex`) and a fake in tests. The search text goes to the index in
//! Everything's syntax; excluded folders are added as `!"<folder>"` terms and filtered once more
//! from the answer.

use std::fmt::Display;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Local, TimeZone};
use scry_config::Files;
use scry_core::{
    Action, ActionKind, Icon, Item, Preview, Provider, ProviderError, ProviderErrorKind,
    ProviderInfo, Query, Risk, async_trait,
};

/// Characters a search without keyword needs before the index is asked.
const GLOBAL_MIN_CHARS: usize = 3;
/// Results of a search without keyword.
const GLOBAL_MAX: u32 = 8;
/// Results of a search with the keyword.
const SCOPED_MAX: u32 = 50;
/// Results that get a text preview.
const PREVIEW_ITEMS: usize = 5;
/// Bytes shown in a text preview.
const PREVIEW_BYTES: usize = 4096;
/// Files of this size or larger get no text preview.
const PREVIEW_MAX_FILE: u64 = 256 * 1024;
/// No further preview is read once reading took this long (slow disks, network drives).
const PREVIEW_BUDGET: Duration = Duration::from_millis(250);
/// Extensions of files with a text preview.
const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "log", "json", "toml", "yaml", "yml", "ini", "cfg", "conf", "csv", "xml", "rs",
    "ts", "js", "py", "ps1", "sh", "bat", "cmd", "html", "css", "sql",
];
/// Where Everything can be downloaded.
pub const DOWNLOAD_URL: &str = "https://www.voidtools.com/downloads/";

/// One file or folder found by the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHit {
    pub path: PathBuf,
    pub folder: bool,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
}

/// Why the index could not answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileIndexError {
    #[error("Everything is not running")]
    NotRunning,
    #[error("Everything did not answer in time")]
    Timeout,
    #[error("{0}")]
    Failed(String),
}

/// A file index that answers queries in Everything's search syntax.
pub trait FileIndex: Send + Sync {
    /// Up to `max` results for `query`; blocks until the index answers.
    fn search(&self, query: &str, max: u32) -> Result<Vec<FileHit>, FileIndexError>;
}

/// Where Everything.exe is installed by default: `<folder>\Everything\Everything.exe`.
pub fn everything_candidates(program_folders: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    program_folders
        .into_iter()
        .map(|folder| folder.join("Everything").join("Everything.exe"))
        .collect()
}

/// The configured Everything.exe if it exists, otherwise the first candidate that exists.
pub fn locate_everything(configured: Option<&Path>, candidates: &[PathBuf]) -> Option<PathBuf> {
    if let Some(path) = configured {
        if path.is_file() {
            return Some(path.to_owned());
        }
        tracing::warn!(path = %path.display(), "files.everything does not exist; looking in the program folders");
    }
    candidates.iter().find(|p| p.is_file()).cloned()
}

/// Everything.exe as Scry would start it: the configured one, else from the program folders.
pub fn find_everything(configured: Option<&Path>) -> Option<PathBuf> {
    locate_everything(configured, &everything_candidates(program_folders()))
}

/// `%ProgramFiles%` and `%ProgramFiles(x86)%`.
fn program_folders() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect()
}

/// A file size in steps of 1024 with one decimal ("1,2 MB" in German, "1.2 MB" in English).
pub fn format_size(bytes: u64, german: bool) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    #[allow(clippy::cast_precision_loss)]
    let mut value = bytes as f64;
    let mut unit = 0;
    // Divide while the rounded value would read 1024 or more ("1024,0 KB" becomes "1,0 MB").
    while unit + 1 < UNITS.len() && (value * 10.0).round() >= 10240.0 {
        value /= 1024.0;
        unit += 1;
    }
    let text = format!("{value:.1} {}", UNITS[unit]);
    if german { text.replace('.', ",") } else { text }
}

/// A point in time in local time ("15.10.2026 14:32" in German, "2026-10-15 14:32" in English).
pub fn format_time(time: SystemTime, german: bool) -> Option<String> {
    format_time_in(time, &Local, german)
}

fn format_time_in<Tz: TimeZone>(time: SystemTime, zone: &Tz, german: bool) -> Option<String>
where
    Tz::Offset: Display,
{
    let utc = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => DateTime::from_timestamp(i64::try_from(d.as_secs()).ok()?, d.subsec_nanos())?,
        Err(e) => DateTime::from_timestamp(-i64::try_from(e.duration().as_secs()).ok()?, 0)?,
    };
    let format = if german {
        "%d.%m.%Y %H:%M"
    } else {
        "%Y-%m-%d %H:%M"
    };
    Some(utc.with_timezone(zone).format(format).to_string())
}

/// Splits a Windows path into parent folder and name, on every platform.
fn split_path(path: &str) -> (&str, &str) {
    let trimmed = path.trim_end_matches(['\\', '/']);
    match trimmed.rfind(['\\', '/']) {
        Some(at) => (&trimmed[..at], &trimmed[at + 1..]),
        None => ("", trimmed),
    }
}

fn is_text_file(path: &str) -> bool {
    split_path(path)
        .1
        .rsplit_once('.')
        .is_some_and(|(_, ext)| TEXT_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

/// Drops a character whose last bytes were cut off at the end of `bytes`.
fn without_partial_char(bytes: &[u8]) -> &[u8] {
    // The last character's lead byte is among the final three bytes unless it is complete.
    for back in 1..=bytes.len().min(3) {
        let b = bytes[bytes.len() - back];
        if b & 0xC0 != 0x80 {
            let len = match b {
                0xF0..=0xFF => 4,
                0xE0..=0xEF => 3,
                0xC0..=0xDF => 2,
                _ => 1,
            };
            return if len > back {
                &bytes[..bytes.len() - back]
            } else {
                bytes
            };
        }
    }
    bytes
}

fn decode_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16, cut: bool) -> String {
    let mut units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| unit(*c)).collect();
    if cut && units.last().is_some_and(|u| (0xD800..0xDC00).contains(u)) {
        // A high surrogate whose partner was cut off.
        units.pop();
    }
    String::from_utf16_lossy(&units)
}

/// Decodes the beginning of a text file: UTF-8 (with or without BOM) or UTF-16 with BOM, invalid
/// sequences replaced. With `cut`, the bytes end before the file does and a character cut in
/// half at the end is dropped.
fn decode_text(bytes: &[u8], cut: bool) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, u16::from_le_bytes, cut);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, u16::from_be_bytes, cut);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let bytes = if cut {
        without_partial_char(bytes)
    } else {
        bytes
    };
    String::from_utf8_lossy(bytes).into_owned()
}

/// Whether `path` is on a network share (UNC or a mapped network drive).
fn on_network(path: &str) -> bool {
    #[cfg(windows)]
    {
        scry_win::icons::is_network_path(path)
    }
    #[cfg(not(windows))]
    {
        path.starts_with(r"\\")
    }
}

/// The beginning of a small local text file; `None` for other files or when it cannot be read.
fn text_preview(hit: &FileHit) -> Option<String> {
    let path = hit.path.to_string_lossy();
    // Network paths can block for many seconds when the server is away.
    if hit.folder || on_network(&path) || !is_text_file(&path) {
        return None;
    }
    let size = match hit.size {
        Some(size) => size,
        None => std::fs::metadata(&hit.path).ok()?.len(),
    };
    if size >= PREVIEW_MAX_FILE {
        return None;
    }
    let mut bytes = Vec::with_capacity(PREVIEW_BYTES);
    std::fs::File::open(&hit.path)
        .ok()?
        .take(PREVIEW_BYTES as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = decode_text(&bytes, bytes.len() == PREVIEW_BYTES);
    (!text.trim().is_empty()).then_some(text)
}

/// Excluded folders as given, without quotes and with backslashes.
fn clean_prefixes(exclude: &[String]) -> Vec<String> {
    exclude
        .iter()
        .map(|p| p.replace('"', "").replace('/', "\\").trim().to_owned())
        .filter(|p| !p.is_empty())
        .collect()
}

/// The search text in Everything's syntax with one `!"<folder>"` term per excluded folder.
fn everything_query(text: &str, exclude: &[String]) -> String {
    let mut query = text.to_owned();
    if !exclude.is_empty() && query.matches('"').count() % 2 == 1 {
        // Close an open phrase so the exclusions stay outside of it.
        query.push('"');
    }
    for prefix in exclude {
        query.push_str(" !\"");
        query.push_str(prefix);
        query.push('"');
    }
    query
}

fn excluded(path: &Path, prefixes_lower: &[String]) -> bool {
    if prefixes_lower.is_empty() {
        return false;
    }
    let path = path.to_string_lossy().to_lowercase();
    prefixes_lower.iter().any(|p| path.starts_with(p.as_str()))
}

/// Asks the index and reads the text previews; blocks.
fn lookup(
    index: &dyn FileIndex,
    search: &str,
    max: u32,
    exclude_lower: &[String],
    preview_text: bool,
) -> Result<Vec<(FileHit, Option<String>)>, FileIndexError> {
    let mut hits = index.search(search, max)?;
    hits.retain(|h| !excluded(&h.path, exclude_lower));
    hits.truncate(usize::try_from(max).unwrap_or(usize::MAX));
    let started = Instant::now();
    Ok(hits
        .into_iter()
        .enumerate()
        .map(|(i, hit)| {
            let text = if preview_text && i < PREVIEW_ITEMS && started.elapsed() < PREVIEW_BUDGET {
                text_preview(&hit)
            } else {
                None
            };
            (hit, text)
        })
        .collect())
}

/// Searches files and folders with Everything.
pub struct FilesProvider {
    index: Arc<dyn FileIndex>,
    exclude: Vec<String>,
    exclude_lower: Vec<String>,
    preview_text: bool,
    everything: Option<PathBuf>,
    /// The Everything instance (`files.instance`), passed on when Scry starts Everything.
    instance: Option<String>,
    german: bool,
}

impl std::fmt::Debug for FilesProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilesProvider")
            .field("exclude", &self.exclude)
            .field("preview_text", &self.preview_text)
            .field("everything", &self.everything)
            .finish_non_exhaustive()
    }
}

impl FilesProvider {
    /// A provider over `index`. Everything.exe comes from the settings or the program folders and
    /// is offered for starting when Everything is not running.
    pub fn new(index: Arc<dyn FileIndex>, settings: &Files, german: bool) -> Self {
        let everything = locate_everything(
            settings.everything.as_deref(),
            &everything_candidates(program_folders()),
        );
        Self::with_everything(index, settings, german, everything)
    }

    fn with_everything(
        index: Arc<dyn FileIndex>,
        settings: &Files,
        german: bool,
        everything: Option<PathBuf>,
    ) -> Self {
        let exclude = clean_prefixes(&settings.exclude);
        let exclude_lower = exclude.iter().map(|p| p.to_lowercase()).collect();
        Self {
            index,
            exclude,
            exclude_lower,
            preview_text: settings.preview_text,
            everything,
            instance: settings
                .instance
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_owned),
            german,
        }
    }

    fn details(&self, hit: &FileHit, path: &str) -> Vec<(String, String)> {
        let de = self.german;
        let mut rows = vec![(if de { "Pfad" } else { "Path" }.to_owned(), path.to_owned())];
        if let Some(size) = hit.size {
            rows.push((
                if de { "Größe" } else { "Size" }.to_owned(),
                format_size(size, de),
            ));
        }
        if let Some(time) = hit.modified.and_then(|t| format_time(t, de)) {
            rows.push((if de { "Geändert" } else { "Modified" }.to_owned(), time));
        }
        rows
    }

    fn item(&self, hit: &FileHit, text: Option<String>) -> Item {
        let de = self.german;
        let path = hit.path.to_string_lossy().into_owned();
        let (parent, name) = split_path(&path);
        let title = if name.is_empty() {
            path.clone()
        } else {
            name.to_owned()
        };
        let open = match (hit.folder, de) {
            (false, true) => "Datei öffnen",
            (false, false) => "Open file",
            (true, true) => "Ordner öffnen",
            (true, false) => "Open folder",
        };
        let mut item = Item::new(path.to_lowercase(), title.clone())
            .icon(Icon::File(hit.path.clone()))
            .keyword(path.clone())
            .action(Action::new(
                "open",
                open,
                Risk::Safe,
                ActionKind::Open {
                    target: path.clone(),
                },
            ))
            .action(Action::new(
                "reveal",
                if de {
                    "Im Explorer zeigen"
                } else {
                    "Show in Explorer"
                },
                Risk::Safe,
                ActionKind::Reveal {
                    path: hit.path.clone(),
                },
            ))
            .action(Action::copy(
                "copy-path",
                if de { "Pfad kopieren" } else { "Copy path" },
                path.clone(),
            ));
        if !parent.is_empty() {
            // A drive root reads "C:\", not "C:".
            item = item.subtitle(if parent.ends_with(':') {
                format!("{parent}\\")
            } else {
                parent.to_owned()
            });
        }
        if !hit.folder {
            item = item.action(Action::copy(
                "copy-name",
                if de { "Namen kopieren" } else { "Copy name" },
                title,
            ));
        }
        item.preview(match text {
            Some(text) => Preview::Text(text),
            None => Preview::Table(self.details(hit, &path)),
        })
    }

    /// The hint shown instead of results when Everything is not running.
    fn not_running(&self) -> Item {
        let de = self.german;
        let item = Item::new(
            "everything-not-running",
            if de {
                "Everything läuft nicht"
            } else {
                "Everything is not running"
            },
        )
        .icon(Icon::Builtin("alert".to_owned()))
        .relevance(1.0);
        match &self.everything {
            Some(exe) => item
                .subtitle(if de {
                    "Enter startet Everything im Hintergrund"
                } else {
                    "Press Enter to start it in the background"
                })
                .action(Action::new(
                    "start-everything",
                    if de {
                        "Everything starten"
                    } else {
                        "Start Everything"
                    },
                    Risk::Safe,
                    ActionKind::Launch {
                        program: exe.clone(),
                        args: match &self.instance {
                            Some(name) => vec![
                                "-startup".to_owned(),
                                "-instance".to_owned(),
                                name.clone(),
                            ],
                            None => vec!["-startup".to_owned()],
                        },
                        cwd: None,
                        elevated: false,
                    },
                )),
            None => item
                .subtitle(if de {
                    "Die Dateisuche braucht Everything von voidtools: Enter öffnet die Download-Seite"
                } else {
                    "File search needs Everything by voidtools: press Enter for the download page"
                })
                .action(Action::new(
                    "open",
                    if de {
                        "Download-Seite öffnen"
                    } else {
                        "Open download page"
                    },
                    Risk::Safe,
                    ActionKind::Open {
                        target: DOWNLOAD_URL.to_owned(),
                    },
                )),
        }
    }
}

#[async_trait]
impl Provider for FilesProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local("files", if self.german { "Dateien" } else { "Files" })
            .keyword("f")
            .global(true)
            .weight(0.9)
            .icon(Icon::Builtin("file".to_owned()))
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        let text = query.text.trim();
        let scoped = query.keyword.is_some();
        if text.is_empty() || (!scoped && text.chars().count() < GLOBAL_MIN_CHARS) {
            return Ok(Vec::new());
        }
        let max = if scoped { SCOPED_MAX } else { GLOBAL_MAX };
        let search = everything_query(text, &self.exclude);
        let index = self.index.clone();
        let exclude_lower = self.exclude_lower.clone();
        let preview_text = self.preview_text;
        let found = tokio::task::spawn_blocking(move || {
            lookup(index.as_ref(), &search, max, &exclude_lower, preview_text)
        })
        .await
        .map_err(|e| ProviderError::failed(format!("the file search stopped: {e}")))?;
        let de = self.german;
        // With Everything's own syntax (`ext:pdf report`, `*.log`) the text is no pattern the
        // engine could match file names against: Everything's choice and order stand. In the
        // global search only with a search function (`ext:`, `path:`): there `2*3` or `10:30`
        // are calculations and times, and file names must match the text to show up.
        let syntax = uses_everything_syntax(text) && (scoped || uses_everything_function(text));
        match found {
            Ok(hits) => Ok(hits
                .into_iter()
                .enumerate()
                .map(|(i, (hit, text))| {
                    let item = self.item(&hit, text);
                    if syntax {
                        #[allow(clippy::cast_precision_loss)]
                        let r = 0.9 - (i as f32) / 1000.0;
                        item.relevance(r)
                    } else {
                        item
                    }
                })
                .collect()),
            // Not worth a message on every keystroke; asked directly, the hint explains it.
            Err(FileIndexError::NotRunning) if scoped => Ok(vec![self.not_running()]),
            Err(FileIndexError::NotRunning) => Ok(Vec::new()),
            Err(FileIndexError::Timeout) => Err(ProviderError::new(
                ProviderErrorKind::Unavailable,
                if de {
                    "Everything hat nicht rechtzeitig geantwortet"
                } else {
                    "Everything did not answer in time"
                },
            )
            .with_code("everything-timeout")),
            Err(FileIndexError::Failed(message)) => Err(ProviderError::failed(if de {
                format!("Everything-Abfrage fehlgeschlagen: {message}")
            } else {
                format!("Everything query failed: {message}")
            })),
        }
    }
}

/// Whether the search text uses Everything operators or functions (`ext:`, wildcards, `|`, `!`,
/// `<…>` grouping, quotes).
pub fn uses_everything_syntax(text: &str) -> bool {
    text.contains([':', '*', '?', '|', '<', '>', '"'])
        || text.split_whitespace().any(|w| w.starts_with('!'))
}

/// Whether the search text uses one of Everything's search functions: a word of letters before a
/// colon (`ext:pdf`, `!path:temp`, `size:>1mb`; a drive like `c:` counts as well).
pub fn uses_everything_function(text: &str) -> bool {
    text.split_whitespace().any(|w| {
        w.trim_start_matches(['!', '<', '('])
            .split_once(':')
            .is_some_and(|(name, _)| {
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic())
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use parking_lot::Mutex;

    #[test]
    fn everything_syntax_is_recognised() {
        for t in [
            "ext:pdf report",
            "*.log",
            "a | b",
            "!temp notes",
            "\"exact phrase\"",
            "<a b>",
            "size:>1mb",
        ] {
            assert!(uses_everything_syntax(t), "{t}");
        }
        for t in ["report", "annual report 2024", "c++ notes", "don't"] {
            assert!(!uses_everything_syntax(t), "{t}");
        }
        for t in ["ext:pdf report", "!path:temp x", "size:>1mb", r"c:\users"] {
            assert!(uses_everything_function(t), "{t}");
        }
        for t in ["2*3", "10:30", "*.log", "a | b", "\"phrase\""] {
            assert!(!uses_everything_function(t), "{t}");
        }
    }

    #[derive(Default)]
    struct FakeIndex {
        hits: Vec<FileHit>,
        error: Option<FileIndexError>,
        calls: Mutex<Vec<(String, u32)>>,
    }

    impl FileIndex for FakeIndex {
        fn search(&self, query: &str, max: u32) -> Result<Vec<FileHit>, FileIndexError> {
            self.calls.lock().push((query.to_owned(), max));
            match &self.error {
                Some(e) => Err(e.clone()),
                None => Ok(self.hits.iter().take(max as usize).cloned().collect()),
            }
        }
    }

    fn hit(path: &str, folder: bool, size: Option<u64>) -> FileHit {
        FileHit {
            path: PathBuf::from(path),
            folder,
            size,
            modified: None,
        }
    }

    fn many(n: usize) -> Vec<FileHit> {
        (0..n)
            .map(|i| hit(&format!(r"C:\data\file{i}.bin"), false, Some(1)))
            .collect()
    }

    fn settings(exclude: &[&str], preview_text: bool) -> Files {
        Files {
            everything: None,
            instance: None,
            exclude: exclude.iter().map(|&s| s.to_owned()).collect(),
            preview_text,
        }
    }

    fn provider(index: FakeIndex, settings: &Files) -> (FilesProvider, Arc<FakeIndex>) {
        let index = Arc::new(index);
        let p = FilesProvider::with_everything(index.clone(), settings, true, None);
        (p, index)
    }

    fn scoped(text: &str) -> Query {
        Query {
            raw: format!("f {text}"),
            text: text.into(),
            keyword: Some("f".into()),
            generation: 1,
        }
    }

    fn global(text: &str) -> Query {
        Query::new(text, 1)
    }

    #[test]
    fn info() {
        let (p, _) = provider(FakeIndex::default(), &Files::default());
        let info = p.info();
        assert_eq!(info.id, "files");
        assert_eq!(info.name, "Dateien");
        assert_eq!(info.keyword.as_deref(), Some("f"));
        assert!(info.global && !info.remote && !info.transient);
        assert!((info.weight - 0.9).abs() < f32::EPSILON);
        assert_eq!(info.icon, Some(Icon::Builtin("file".into())));
        let en = FilesProvider::with_everything(
            Arc::new(FakeIndex::default()),
            &Files::default(),
            false,
            None,
        );
        assert_eq!(en.info().name, "Files");
    }

    #[tokio::test]
    async fn global_search_needs_three_characters_and_shows_eight() {
        let (p, index) = provider(
            FakeIndex {
                hits: many(20),
                ..FakeIndex::default()
            },
            &settings(&[], false),
        );
        assert!(p.search(&global("ab")).await.unwrap().is_empty());
        // Characters, not bytes.
        assert!(p.search(&global("äö")).await.unwrap().is_empty());
        assert!(index.calls.lock().is_empty());
        assert_eq!(p.search(&global("abc")).await.unwrap().len(), 8);
        assert_eq!(p.search(&global("äöü")).await.unwrap().len(), 8);
        assert_eq!(
            *index.calls.lock(),
            [("abc".to_owned(), 8), ("äöü".to_owned(), 8)]
        );
    }

    #[tokio::test]
    async fn keyword_search_shows_up_to_fifty() {
        let (p, index) = provider(
            FakeIndex {
                hits: many(80),
                ..FakeIndex::default()
            },
            &settings(&[], false),
        );
        assert!(p.search(&scoped("")).await.unwrap().is_empty());
        assert!(index.calls.lock().is_empty());
        assert_eq!(p.search(&scoped("a")).await.unwrap().len(), 50);
        assert_eq!(p.search(&scoped("ext:pdf report")).await.unwrap().len(), 50);
        assert_eq!(
            *index.calls.lock(),
            [("a".to_owned(), 50), ("ext:pdf report".to_owned(), 50)]
        );
    }

    #[tokio::test]
    async fn exclusions_are_added_to_the_query_and_filtered_again() {
        let (p, index) = provider(
            FakeIndex {
                hits: vec![
                    hit(r"c:\windows\system32\report.txt", false, Some(1)),
                    hit(r"C:\Users\me\report.txt", false, Some(1)),
                    hit(r"D:\TEMP\x\report.txt", false, Some(1)),
                    hit(r"D:\Temporary\report.txt", false, Some(1)),
                ],
                ..FakeIndex::default()
            },
            &settings(&[r#"C:\Win"dows"#, "  ", "D:/Temp/"], false),
        );
        let items = p.search(&scoped("report")).await.unwrap();
        let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, [r"c:\users\me\report.txt", r"d:\temporary\report.txt"]);
        assert_eq!(
            index.calls.lock()[0].0,
            r#"report !"C:\Windows" !"D:\Temp\""#
        );
    }

    #[test]
    fn open_phrases_are_closed_before_exclusions() {
        let exclude = vec![r"C:\Windows".to_owned()];
        assert_eq!(
            everything_query(r#""my doc"#, &exclude),
            r#""my doc" !"C:\Windows""#
        );
        assert_eq!(
            everything_query(r#""my doc" x"#, &exclude),
            r#""my doc" x !"C:\Windows""#
        );
        assert_eq!(everything_query(r#""open"#, &[]), r#""open"#);
    }

    #[tokio::test]
    async fn not_running_is_silent_in_global_searches() {
        let (p, _) = provider(
            FakeIndex {
                error: Some(FileIndexError::NotRunning),
                ..FakeIndex::default()
            },
            &Files::default(),
        );
        assert!(p.search(&global("report")).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn not_running_offers_the_download_page_without_exe() {
        let (p, _) = provider(
            FakeIndex {
                error: Some(FileIndexError::NotRunning),
                ..FakeIndex::default()
            },
            &Files::default(),
        );
        let items = p.search(&scoped("report")).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Everything läuft nicht");
        assert_eq!(items[0].relevance, Some(1.0));
        assert_eq!(items[0].actions.len(), 1);
        assert_eq!(
            items[0].actions[0].kind,
            ActionKind::Open {
                target: DOWNLOAD_URL.into()
            }
        );
    }

    #[tokio::test]
    async fn not_running_starts_a_known_everything() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Everything.exe");
        std::fs::write(&exe, b"").unwrap();
        let files = Files {
            everything: Some(exe.clone()),
            ..Files::default()
        };
        let index = Arc::new(FakeIndex {
            error: Some(FileIndexError::NotRunning),
            ..FakeIndex::default()
        });
        let p = FilesProvider::new(index, &files, false);
        let items = p.search(&scoped("report")).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Everything is not running");
        assert_eq!(items[0].relevance, Some(1.0));
        assert_eq!(items[0].actions[0].id, "start-everything");
        assert_eq!(
            items[0].actions[0].kind,
            ActionKind::Launch {
                program: exe.clone(),
                args: vec!["-startup".into()],
                cwd: None,
                elevated: false
            }
        );
        // A named instance is started as that instance.
        let files = Files {
            instance: Some(" 1.5a ".into()),
            ..files
        };
        let index = Arc::new(FakeIndex {
            error: Some(FileIndexError::NotRunning),
            ..FakeIndex::default()
        });
        let items = FilesProvider::new(index, &files, false)
            .search(&scoped("report"))
            .await
            .unwrap();
        assert_eq!(
            items[0].actions[0].kind,
            ActionKind::Launch {
                program: exe,
                args: vec!["-startup".into(), "-instance".into(), "1.5a".into()],
                cwd: None,
                elevated: false
            }
        );
    }

    #[tokio::test]
    async fn timeouts_and_failures_are_errors() {
        let (p, _) = provider(
            FakeIndex {
                error: Some(FileIndexError::Timeout),
                ..FakeIndex::default()
            },
            &Files::default(),
        );
        for q in [scoped("report"), global("report")] {
            let e = p.search(&q).await.unwrap_err();
            assert_eq!(e.kind, ProviderErrorKind::Unavailable);
            assert_eq!(e.code.as_deref(), Some("everything-timeout"));
        }
        let (p, _) = provider(
            FakeIndex {
                error: Some(FileIndexError::Failed("bad reply".into())),
                ..FakeIndex::default()
            },
            &Files::default(),
        );
        let e = p.search(&scoped("report")).await.unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Failed);
        assert!(e.message.contains("bad reply"), "{}", e.message);
    }

    #[tokio::test]
    async fn file_items() {
        let modified = UNIX_EPOCH + Duration::from_secs(1_704_067_200);
        let (p, _) = provider(
            FakeIndex {
                hits: vec![FileHit {
                    modified: Some(modified),
                    ..hit(r"C:\Users\me\Report.PDF", false, Some(1_258_291))
                }],
                ..FakeIndex::default()
            },
            &settings(&[], true),
        );
        let items = p.search(&scoped("report")).await.unwrap();
        let it = &items[0];
        let path = r"C:\Users\me\Report.PDF";
        assert_eq!(it.id, r"c:\users\me\report.pdf");
        assert_eq!(it.title, "Report.PDF");
        assert_eq!(it.subtitle.as_deref(), Some(r"C:\Users\me"));
        assert_eq!(it.icon, Some(Icon::File(PathBuf::from(path))));
        assert_eq!(it.keywords, [path]);
        assert_eq!(it.relevance, None);
        let ids: Vec<&str> = it.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["open", "reveal", "copy-path", "copy-name"]);
        assert_eq!(
            it.actions[0].kind,
            ActionKind::Open {
                target: path.into()
            }
        );
        assert_eq!(
            it.actions[1].kind,
            ActionKind::Reveal {
                path: PathBuf::from(path)
            }
        );
        assert_eq!(it.actions[1].title, "Im Explorer zeigen");
        assert_eq!(it.actions[2].kind, ActionKind::Copy { text: path.into() });
        assert_eq!(
            it.actions[3].kind,
            ActionKind::Copy {
                text: "Report.PDF".into()
            }
        );
        assert!(it.actions.iter().all(|a| a.risk == Risk::Safe));
        // Not a text file: the table even with text previews on.
        assert_eq!(
            it.preview,
            Some(Preview::Table(vec![
                ("Pfad".into(), path.into()),
                ("Größe".into(), "1,2 MB".into()),
                ("Geändert".into(), format_time(modified, true).unwrap()),
            ]))
        );
    }

    #[tokio::test]
    async fn folder_items() {
        let (p, _) = provider(
            FakeIndex {
                hits: vec![hit(r"C:\Projekte", true, None)],
                ..FakeIndex::default()
            },
            &settings(&[], true),
        );
        let items = p.search(&scoped("projekte")).await.unwrap();
        let it = &items[0];
        assert_eq!(it.title, "Projekte");
        assert_eq!(it.subtitle.as_deref(), Some(r"C:\"));
        let ids: Vec<&str> = it.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["open", "reveal", "copy-path"]);
        assert_eq!(it.actions[0].title, "Ordner öffnen");
        assert_eq!(
            it.preview,
            Some(Preview::Table(vec![("Pfad".into(), r"C:\Projekte".into())]))
        );
    }

    #[test]
    fn paths_split_on_both_separators() {
        assert_eq!(split_path(r"C:\a\b.txt"), (r"C:\a", "b.txt"));
        assert_eq!(split_path("/tmp/x/b.txt"), ("/tmp/x", "b.txt"));
        assert_eq!(split_path(r"C:\a\dir\"), (r"C:\a", "dir"));
        assert_eq!(split_path(r"\\nas\share\f.md"), (r"\\nas\share", "f.md"));
        assert_eq!(split_path("C:"), ("", "C:"));
    }

    #[test]
    fn sizes() {
        assert_eq!(format_size(0, true), "0 B");
        assert_eq!(format_size(1023, false), "1023 B");
        assert_eq!(format_size(1024, true), "1,0 KB");
        assert_eq!(format_size(1536, false), "1.5 KB");
        assert_eq!(format_size(1_258_291, true), "1,2 MB");
        assert_eq!(format_size(1_258_291, false), "1.2 MB");
        // Rounding up to the next unit.
        assert_eq!(format_size(1024 * 1024 - 1, true), "1,0 MB");
        assert_eq!(format_size(3 * 1024 * 1024 * 1024, false), "3.0 GB");
        assert_eq!(format_size(5 * 1024u64.pow(4), true), "5,0 TB");
        assert_eq!(format_size(2048 * 1024u64.pow(4), false), "2048.0 TB");
    }

    #[test]
    fn times() {
        let t = UNIX_EPOCH + Duration::from_secs(1_704_067_200); // 2024-01-01T00:00:00Z
        let plus_two = FixedOffset::east_opt(2 * 3600).unwrap();
        assert_eq!(
            format_time_in(t, &plus_two, true).as_deref(),
            Some("01.01.2024 02:00")
        );
        assert_eq!(
            format_time_in(t, &chrono::Utc, false).as_deref(),
            Some("2024-01-01 00:00")
        );
        let before = UNIX_EPOCH - Duration::from_secs(86_400);
        assert_eq!(
            format_time_in(before, &chrono::Utc, true).as_deref(),
            Some("31.12.1969 00:00")
        );
        assert!(format_time(t, true).is_some());
    }

    #[test]
    fn decoding() {
        assert_eq!(decode_text(b"plain", false), "plain");
        assert_eq!(decode_text(b"\xEF\xBB\xBFbom", false), "bom");
        assert_eq!(decode_text(b"\xFF\xFEh\0i\0", false), "hi");
        assert_eq!(decode_text(b"\xFE\xFF\0h\0i", false), "hi");
        // "aä" cut after the first byte of "ä".
        assert_eq!(decode_text(b"a\xC3", true), "a");
        assert_eq!(decode_text("aä".as_bytes(), true), "aä");
        // A 4-byte character cut after 3 bytes; a complete one stays.
        assert_eq!(decode_text(b"a\xF0\x9F\x98", true), "a");
        assert_eq!(decode_text("a😀".as_bytes(), true), "a😀");
        // Invalid bytes elsewhere are replaced, not dropped.
        assert_eq!(decode_text(b"a\xFFb", true), "a\u{FFFD}b");
        // UTF-16 with a high surrogate whose partner was cut off.
        assert_eq!(decode_text(b"\xFF\xFEa\0\x3D\xD8", true), "a");
    }

    #[test]
    fn text_extensions() {
        for name in [
            "a.txt",
            "B.MD",
            "x.y.json",
            "run.ps1",
            "c.Yml",
            r"C:\d.e\f.sql",
        ] {
            assert!(is_text_file(name), "{name}");
        }
        for name in ["a.pdf", "txt", "a.txt.exe", r"C:\x.txt\file", ".gitignore"] {
            assert!(!is_text_file(name), "{name}");
        }
    }

    fn write(dir: &Path, name: &str, content: &[u8]) -> FileHit {
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        FileHit {
            path,
            folder: false,
            size: Some(content.len() as u64),
            modified: None,
        }
    }

    fn previews(items: &[Item]) -> Vec<Option<&str>> {
        items
            .iter()
            .map(|i| match &i.preview {
                Some(Preview::Text(t)) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn text_previews_of_small_text_files() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let mut long = vec![b'a'; PREVIEW_BYTES - 1];
        long.extend_from_slice("äöü".as_bytes());
        let limit = usize::try_from(PREVIEW_MAX_FILE).unwrap();
        let mut unknown_size = write(d, "notes.TXT", b"no size from the index");
        unknown_size.size = None;
        let hits = vec![
            write(d, "small.txt", b"hello world"),
            write(d, "long.md", &long),
            write(d, "almost.log", &vec![b'x'; limit - 1]),
            write(d, "big.log", &vec![b'x'; limit]),
            unknown_size,
        ];
        let (p, _) = provider(
            FakeIndex {
                hits,
                ..FakeIndex::default()
            },
            &settings(&[], true),
        );
        let items = p.search(&scoped("x")).await.unwrap();
        let shown = previews(&items);
        assert_eq!(shown[0], Some("hello world"));
        assert_eq!(shown[1], Some("a".repeat(PREVIEW_BYTES - 1).as_str()));
        assert_eq!(shown[2].map(str::len), Some(PREVIEW_BYTES));
        assert_eq!(shown[3], None, "256 KB and more");
        assert_eq!(shown[4], Some("no size from the index"));
        assert!(matches!(&items[3].preview, Some(Preview::Table(_))));
    }

    #[tokio::test]
    async fn text_previews_only_for_the_first_five_results() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let mut hits = vec![
            write(d, "picture.png", b"text, but not by name"),
            write(d, "empty.txt", b"  \n"),
            hit(&d.join("gone.txt").to_string_lossy(), false, Some(5)),
            FileHit {
                folder: true,
                ..write(d, "folder.txt", b"x")
            },
        ];
        hits.extend((0..3).map(|i| write(d, &format!("{i}.txt"), b"text")));
        let (p, _) = provider(
            FakeIndex {
                hits: hits.clone(),
                ..FakeIndex::default()
            },
            &settings(&[], true),
        );
        let items = p.search(&scoped("x")).await.unwrap();
        assert_eq!(
            previews(&items),
            [None, None, None, None, Some("text"), None, None]
        );
        assert!(
            items
                .iter()
                .all(|i| i.preview.is_some() && i.actions.len() >= 3)
        );
        // Switched off: tables only.
        let (p, _) = provider(
            FakeIndex {
                hits,
                ..FakeIndex::default()
            },
            &settings(&[], false),
        );
        let items = p.search(&scoped("x")).await.unwrap();
        assert!(previews(&items).iter().all(Option::is_none));
    }

    #[test]
    fn network_paths_get_no_text_preview() {
        assert_eq!(
            text_preview(&hit(r"\\nas.example.internal\share\a.txt", false, Some(3))),
            None
        );
    }

    #[test]
    fn everything_exe_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let pf = dir.path().join("pf");
        let pf86 = dir.path().join("pf86");
        let candidates = everything_candidates([pf.clone(), pf86.clone()]);
        assert_eq!(
            candidates,
            [
                pf.join("Everything").join("Everything.exe"),
                pf86.join("Everything").join("Everything.exe")
            ]
        );
        assert_eq!(locate_everything(None, &candidates), None);
        std::fs::create_dir_all(pf86.join("Everything")).unwrap();
        std::fs::write(&candidates[1], b"").unwrap();
        assert_eq!(
            locate_everything(None, &candidates),
            Some(candidates[1].clone())
        );
        // A configured path that does not exist falls back to the program folders.
        let configured = dir.path().join("Everything-portable.exe");
        assert_eq!(
            locate_everything(Some(&configured), &candidates),
            Some(candidates[1].clone())
        );
        std::fs::write(&configured, b"").unwrap();
        assert_eq!(
            locate_everything(Some(&configured), &candidates),
            Some(configured)
        );
        // The first program folder wins.
        std::fs::create_dir_all(pf.join("Everything")).unwrap();
        std::fs::write(&candidates[0], b"").unwrap();
        assert_eq!(
            locate_everything(None, &candidates),
            Some(candidates[0].clone())
        );
    }
}
