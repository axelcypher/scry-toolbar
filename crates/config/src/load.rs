//! Tolerant loading with readable diagnostics.
//!
//! The file is parsed once. Each section and each integration entry is then deserialized on its
//! own, so a mistake only disables the part it is in:
//!
//! * a syntax error makes the whole file unusable ([`Loaded::fatal`]); the application keeps
//!   the configuration it had before,
//! * an invalid section falls back to its defaults,
//! * an invalid integration entry is skipped,
//! * an invalid value that validation can repair falls back to its default.
//!
//! Every problem becomes a [`Diagnostic`] with the dotted path of the key and, when known, its
//! line, phrased for people rather than for parsers.

use std::fmt;
use std::path::Path;

use indexmap::IndexMap;
use serde::de::DeserializeOwned;
use toml_edit::{Document, Item, TableLike};

use crate::integrations::Integrations;
use crate::model::{CONFIG_VERSION, Config};
use crate::validate;

/// Severity of a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// Something Scry ignored or replaced (unknown key, out-of-range value).
    Warning,
    /// Something that does not work as written (invalid section or entry).
    Error,
}

/// A problem found while loading the configuration.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    /// Dotted path of the key, e.g. `general.hotkey` or `integrations.proxmox[0].url`.
    pub path: String,
    /// 1-based line in the file, when known.
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = match self.severity {
            Severity::Warning => "warning",
            Severity::Error => "error",
        };
        match (self.line, self.path.is_empty()) {
            (Some(line), false) => {
                write!(f, "{level}: line {line}, {}: {}", self.path, self.message)
            }
            (Some(line), true) => write!(f, "{level}: line {line}: {}", self.message),
            (None, false) => write!(f, "{level}: {}: {}", self.path, self.message),
            (None, true) => write!(f, "{level}: {}", self.message),
        }
    }
}

/// Result of loading a configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub config: Config,
    pub diagnostics: Vec<Diagnostic>,
    /// The file could not be parsed at all; `config` holds the defaults.
    pub fatal: bool,
}

impl Loaded {
    pub fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
    }

    pub fn has_errors(&self) -> bool {
        self.errors().next().is_some()
    }
}

/// Error reading the configuration file.
#[derive(Debug, thiserror::Error)]
#[error("cannot read {path}: {source}")]
pub struct ReadError {
    pub path: String,
    pub source: std::io::Error,
}

/// Loads the configuration file. A missing file yields the defaults without diagnostics.
pub fn load_file(path: &Path) -> Result<Loaded, ReadError> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(load_str(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Loaded {
            config: Config::default(),
            diagnostics: Vec::new(),
            fatal: false,
        }),
        Err(source) => Err(ReadError {
            path: path.display().to_string(),
            source,
        }),
    }
}

/// Loads a configuration from text.
pub fn load_str(text: &str) -> Loaded {
    // Strip a UTF-8 byte order mark that Notepad may write.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let table: toml::Table = match toml::from_str(text) {
        Ok(t) => t,
        Err(e) => {
            let line = e.span().map(|s| line_of(text, s.start));
            // The parser quotes the offending value; it may be a secret typed into the wrong
            // place, so quoted literals are left out.
            let message = strip_quoted(e.message().trim());
            return Loaded {
                config: Config::default(),
                diagnostics: vec![Diagnostic {
                    severity: Severity::Error,
                    path: String::new(),
                    line,
                    message: format!("the file is not valid TOML: {message}"),
                }],
                fatal: true,
            };
        }
    };
    let doc = Document::parse(text.to_owned()).ok();
    let mut ctx = LoadContext {
        text,
        doc: doc.as_ref(),
        diagnostics: Vec::new(),
    };
    let mut config = Config::default();

    for (key, value) in &table {
        match key.as_str() {
            "version" => match value.as_integer() {
                Some(v) if v == i64::from(CONFIG_VERSION) => {}
                Some(v) if v > i64::from(CONFIG_VERSION) => ctx.warn(
                    &["version"],
                    format!(
                        "the file was written by a newer Scry (format {v}, this version reads \
                         {CONFIG_VERSION}); unknown settings are ignored"
                    ),
                ),
                _ => ctx.warn(
                    &["version"],
                    format!("expected {CONFIG_VERSION}; the value is ignored"),
                ),
            },
            "general" => config.general = ctx.load_section(&["general"], value),
            "appearance" => config.appearance = ctx.load_section(&["appearance"], value),
            "search" => config.search = ctx.load_section(&["search"], value),
            "actions" => config.actions = ctx.load_section(&["actions"], value),
            "vault" => config.vault = ctx.load_optional(&["vault"], value),
            "web" => config.web = ctx.load_section(&["web"], value),
            "files" => config.files = ctx.load_section(&["files"], value),
            "apps" => config.apps = ctx.load_section(&["apps"], value),
            "obsidian" => config.obsidian = ctx.load_section(&["obsidian"], value),
            "providers" => config.providers = ctx.load_providers(value),
            "integrations" => match value.as_table() {
                Some(t) => config.integrations = Integrations::load(t, &mut ctx),
                None => ctx.error(
                    &["integrations"],
                    "must be a table, e.g. [[integrations.proxmox]]",
                ),
            },
            other => ctx.unknown_key(&[other], TOP_LEVEL_KEYS),
        }
    }

    // Integration entries were checked while loading, with their positions in the file.
    validate::validate(&mut config, &mut ctx, false);
    Loaded {
        config,
        diagnostics: ctx.diagnostics,
        fatal: false,
    }
}

const TOP_LEVEL_KEYS: &[&str] = &[
    "version",
    "general",
    "appearance",
    "search",
    "actions",
    "vault",
    "web",
    "files",
    "apps",
    "obsidian",
    "providers",
    "integrations",
];

/// One segment of a key path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seg<'a> {
    Key(&'a str),
    Index(usize),
}

impl<'a> From<&'a str> for Seg<'a> {
    fn from(s: &'a str) -> Self {
        Seg::Key(s)
    }
}

impl From<usize> for Seg<'_> {
    fn from(i: usize) -> Self {
        Seg::Index(i)
    }
}

pub(crate) fn render_path(path: &[Seg<'_>]) -> String {
    let mut out = String::new();
    for seg in path {
        match seg {
            Seg::Key(k) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(k);
            }
            Seg::Index(i) => {
                out.push('[');
                out.push_str(&i.to_string());
                out.push(']');
            }
        }
    }
    out
}

/// Collects diagnostics and knows where keys are in the file.
#[derive(Debug)]
pub struct LoadContext<'a> {
    text: &'a str,
    doc: Option<&'a Document<String>>,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

impl<'a> LoadContext<'a> {
    /// A context without source text (for validating a configuration built in code).
    pub(crate) fn detached() -> LoadContext<'static> {
        LoadContext {
            text: "",
            doc: None,
            diagnostics: Vec::new(),
        }
    }

    pub(crate) fn push(
        &mut self,
        severity: Severity,
        path: &[Seg<'_>],
        message: impl Into<String>,
    ) {
        let line = self.line_for(path);
        self.diagnostics.push(Diagnostic {
            severity,
            path: render_path(path),
            line,
            message: message.into(),
        });
    }

    pub(crate) fn warn(&mut self, path: &[&str], message: impl Into<String>) {
        let segs: Vec<Seg<'_>> = path.iter().map(|s| Seg::Key(s)).collect();
        self.push(Severity::Warning, &segs, message);
    }

    pub(crate) fn error(&mut self, path: &[&str], message: impl Into<String>) {
        let segs: Vec<Seg<'_>> = path.iter().map(|s| Seg::Key(s)).collect();
        self.push(Severity::Error, &segs, message);
    }

    pub(crate) fn unknown_key(&mut self, path: &[&str], known: &[&str]) {
        let key = path.last().copied().unwrap_or_default();
        let hint = match closest(key, known) {
            Some(best) => format!("unknown key `{key}` (did you mean `{best}`?); it is ignored"),
            None if known.is_empty() => format!("unknown key `{key}`; it is ignored"),
            None => format!(
                "unknown key `{key}`; it is ignored (known keys: {})",
                known
                    .iter()
                    .map(|k| format!("`{k}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        self.warn(path, hint);
    }

    /// Deserializes a section; on failure reports the error and returns the defaults.
    pub(crate) fn load_section<T: DeserializeOwned + Default>(
        &mut self,
        path: &[&str],
        value: &toml::Value,
    ) -> T {
        let segs: Vec<Seg<'_>> = path.iter().map(|s| Seg::Key(s)).collect();
        match self.deserialize(&segs, value) {
            Some(v) => v,
            None => {
                let last = self.diagnostics.len() - 1;
                self.diagnostics[last]
                    .message
                    .push_str("; the whole section uses its defaults");
                T::default()
            }
        }
    }

    /// Deserializes an optional section; on failure reports the error and returns `None`.
    pub(crate) fn load_optional<T: DeserializeOwned>(
        &mut self,
        path: &[&str],
        value: &toml::Value,
    ) -> Option<T> {
        let segs: Vec<Seg<'_>> = path.iter().map(|s| Seg::Key(s)).collect();
        let v = self.deserialize(&segs, value);
        if v.is_none() {
            let last = self.diagnostics.len() - 1;
            self.diagnostics[last]
                .message
                .push_str("; the section is disabled");
        }
        v
    }

    /// Deserializes every element of an array of tables, skipping broken ones.
    pub(crate) fn load_array<T>(&mut self, path: &[&str], value: &toml::Value) -> Vec<T>
    where
        T: DeserializeOwned + crate::integrations::Integration + crate::integrations::Validate,
    {
        let base: Vec<Seg<'_>> = path.iter().map(|s| Seg::Key(s)).collect();
        let Some(items) = value.as_array() else {
            let key = path.last().copied().unwrap_or_default();
            self.push(
                Severity::Error,
                &base,
                format!("must be a list of tables: write each entry as [[integrations.{key}]]"),
            );
            return Vec::new();
        };
        let mut out = Vec::with_capacity(items.len());
        let mut names = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let mut segs = base.clone();
            segs.push(Seg::Index(i));
            match self.deserialize::<T>(&segs, item) {
                Some(mut v) => {
                    if crate::integrations::check_entry(self, &mut v, i, &mut names) {
                        out.push(v);
                    }
                }
                None => {
                    let name = item
                        .get("name")
                        .and_then(toml::Value::as_str)
                        .unwrap_or("?");
                    let last = self.diagnostics.len() - 1;
                    self.diagnostics[last]
                        .message
                        .push_str(&format!("; the entry \"{name}\" is skipped"));
                }
            }
        }
        out
    }

    fn load_providers(
        &mut self,
        value: &toml::Value,
    ) -> IndexMap<String, crate::model::ProviderSettings> {
        let Some(table) = value.as_table() else {
            self.error(&["providers"], "must be a table, e.g. [providers.files]");
            return IndexMap::new();
        };
        let mut out = IndexMap::new();
        for (id, v) in table {
            let segs = [Seg::Key("providers"), Seg::Key(id)];
            if let Some(settings) = self.deserialize(&segs, v) {
                out.insert(id.clone(), settings);
            } else {
                let last = self.diagnostics.len() - 1;
                self.diagnostics[last]
                    .message
                    .push_str("; the overrides of this provider are ignored");
            }
        }
        out
    }

    /// Deserializes `value`, reporting a failure with the exact key path. Always pushes exactly
    /// one diagnostic when it returns `None`.
    fn deserialize<T: DeserializeOwned>(
        &mut self,
        base: &[Seg<'_>],
        value: &toml::Value,
    ) -> Option<T> {
        match serde_path_to_error::deserialize::<_, T>(value.clone()) {
            Ok(v) => Some(v),
            Err(err) => {
                let mut owned: Vec<String> = Vec::new();
                let mut indices: Vec<Option<usize>> = Vec::new();
                for seg in err.path().iter() {
                    match seg {
                        serde_path_to_error::Segment::Seq { index } => {
                            owned.push(String::new());
                            indices.push(Some(*index));
                        }
                        serde_path_to_error::Segment::Map { key } => {
                            owned.push(key.clone());
                            indices.push(None);
                        }
                        _ => {}
                    }
                }
                let mut segs: Vec<Seg<'_>> = base.to_vec();
                for (key, index) in owned.iter().zip(&indices) {
                    segs.push(match index {
                        Some(i) => Seg::Index(*i),
                        None => Seg::Key(key.as_str()),
                    });
                }
                let message = humanize(&err.into_inner().to_string());
                self.push(Severity::Error, &segs, message);
                None
            }
        }
    }

    /// Line of the key at `path`, or of its nearest parent that exists in the file.
    fn line_for(&self, path: &[Seg<'_>]) -> Option<usize> {
        let doc = self.doc?;
        let mut node = Node::Item(doc.as_item());
        let mut best: Option<usize> = None;
        for seg in path {
            match *seg {
                Seg::Key(k) => {
                    let Some(table) = node.table_like() else {
                        break;
                    };
                    if let Some(span) = table.key(k).and_then(|key| key.span()) {
                        best = Some(span.start);
                    }
                    match table.get(k) {
                        Some(item) => node = Node::Item(item),
                        None => break,
                    }
                }
                Seg::Index(i) => match node.element(i) {
                    Some((next, span)) => {
                        if let Some(start) = span {
                            best = Some(start);
                        }
                        node = next;
                    }
                    None => break,
                },
            }
        }
        best.map(|offset| line_of(self.text, offset))
    }
}

/// A position while walking the parsed document.
#[derive(Clone, Copy)]
enum Node<'d> {
    Item(&'d Item),
    Table(&'d toml_edit::Table),
    Value(&'d toml_edit::Value),
}

impl<'d> Node<'d> {
    fn table_like(self) -> Option<&'d dyn TableLike> {
        match self {
            Node::Item(item) => item.as_table_like(),
            Node::Table(t) => Some(t),
            Node::Value(v) => v.as_inline_table().map(|t| t as &dyn TableLike),
        }
    }

    /// Element `i` of an array (of tables) and the start of its span.
    fn element(self, i: usize) -> Option<(Node<'d>, Option<usize>)> {
        let value_array = |v: &'d toml_edit::Value| {
            v.as_array()
                .and_then(|a| a.get(i))
                .map(|e| (Node::Value(e), e.span().map(|s| s.start)))
        };
        match self {
            Node::Item(Item::ArrayOfTables(a)) => a
                .get(i)
                .map(|t| (Node::Table(t), t.span().map(|s| s.start))),
            Node::Item(Item::Value(v)) | Node::Value(v) => value_array(v),
            _ => None,
        }
    }
}
fn line_of(text: &str, offset: usize) -> usize {
    let end = offset.min(text.len());
    text.as_bytes()[..end]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

/// Replaces `…` literals in a parser message.
fn strip_quoted(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    let mut inside = false;
    for ch in message.chars() {
        if ch == '`' {
            if !inside {
                out.push_str("`…`");
            }
            inside = !inside;
        } else if !inside {
            out.push(ch);
        }
    }
    out
}

/// Rewrites serde's messages into something a person can act on.
fn humanize(message: &str) -> String {
    let m = message.trim();
    if let Some(rest) = m.strip_prefix("unknown field ") {
        // serde: "unknown field `x`, expected one of `a`, `b`" (or "expected `a`").
        let mut parts = rest.splitn(2, ", expected ");
        let key = parts.next().unwrap_or_default().trim_matches('`');
        let known: Vec<&str> = parts
            .next()
            .map(|list| {
                list.trim_start_matches("one of ")
                    .split(", ")
                    .map(|k| k.trim_matches('`'))
                    .collect()
            })
            .unwrap_or_default();
        return match closest(key, &known) {
            Some(best) => format!("unknown key `{key}` (did you mean `{best}`?)"),
            None if known.is_empty() => format!("unknown key `{key}`"),
            None => format!(
                "unknown key `{key}` (known keys: {})",
                known
                    .iter()
                    .map(|k| format!("`{k}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
    }
    if let Some(rest) = m.strip_prefix("missing field ") {
        return format!("the required key {rest} is missing");
    }
    if let Some(rest) = m.strip_prefix("unknown variant ") {
        return format!("unknown value {rest}");
    }
    if let Some(rest) = m.strip_prefix("invalid type: ") {
        return format!("wrong type: {rest}");
    }
    m.to_owned()
}

/// The known key closest to `key` (edit distance at most 2), for "did you mean" hints.
fn closest<'k>(key: &str, known: &[&'k str]) -> Option<&'k str> {
    known
        .iter()
        .map(|k| (levenshtein(key, k), *k))
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkey::Hotkey;

    #[test]
    fn empty_file_is_default() {
        let l = load_str("");
        assert_eq!(l.config, Config::default());
        assert!(l.diagnostics.is_empty());
        assert!(!l.fatal);
    }

    #[test]
    fn bom_is_ignored() {
        let l = load_str("\u{feff}[general]\nautostart = false\n");
        assert!(l.diagnostics.is_empty(), "{:?}", l.diagnostics);
        assert!(!l.config.general.autostart);
    }

    #[test]
    fn syntax_error_is_fatal_with_line() {
        let l = load_str("[general]\nautostart = \n");
        assert!(l.fatal);
        assert_eq!(l.diagnostics.len(), 1);
        assert_eq!(l.diagnostics[0].line, Some(2));
        assert!(
            l.diagnostics[0]
                .message
                .starts_with("the file is not valid TOML")
        );
    }

    #[test]
    fn invalid_section_falls_back_and_names_the_key() {
        let text =
            "[general]\nautostart = false\nhotkey = \"Alt+Banana\"\n\n[appearance]\nwidth = 900\n";
        let l = load_str(text);
        assert!(!l.fatal);
        assert_eq!(l.config.general.hotkey, Hotkey::default());
        assert!(
            l.config.general.autostart,
            "the broken section uses its defaults"
        );
        assert_eq!(l.config.appearance.width, 900, "other sections are kept");
        let d = &l.diagnostics[0];
        assert_eq!(d.path, "general.hotkey");
        assert_eq!(d.line, Some(3));
        assert!(
            d.message.contains("unknown key \"Banana\""),
            "{}",
            d.message
        );
        assert!(d.message.ends_with("the whole section uses its defaults"));
    }

    #[test]
    fn unknown_keys_warn_with_suggestion() {
        let l = load_str("[general]\nautostrat = true\n");
        let d = &l.diagnostics[0];
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.path, "general.autostrat");
        assert!(
            d.message.contains("unknown key `autostrat`"),
            "{}",
            d.message
        );

        let l = load_str("[apperance]\n");
        let d = &l.diagnostics[0];
        assert_eq!(d.severity, Severity::Warning);
        assert_eq!(d.line, Some(1));
        assert!(
            d.message.contains("did you mean `appearance`"),
            "{}",
            d.message
        );
    }

    #[test]
    fn newer_version_warns() {
        let l = load_str("version = 7\n");
        assert_eq!(l.diagnostics[0].severity, Severity::Warning);
        assert!(l.diagnostics[0].message.contains("newer Scry"));
    }

    #[test]
    fn plaintext_secret_in_vault_section_is_reported() {
        let text = "[vault]\nurl = \"https://vault.example.internal\"\ntoken = \"hvs.abcdef\"\n";
        let l = load_str(text);
        assert!(l.config.vault.is_none());
        let d = &l.diagnostics[0];
        assert_eq!(d.path, "vault.token");
        assert_eq!(d.line, Some(3));
        assert!(d.message.contains("Credential Manager"), "{}", d.message);
        assert!(
            !d.message.contains("hvs.abcdef"),
            "the secret is never echoed"
        );
    }

    #[test]
    fn providers_are_loaded_individually() {
        let text = "[providers.files]\nkeyword = \"f\"\n\n[providers.apps]\nweight = \"heavy\"\n";
        let l = load_str(text);
        assert_eq!(l.config.providers["files"].keyword.as_deref(), Some("f"));
        assert!(!l.config.providers.contains_key("apps"));
        assert_eq!(l.diagnostics[0].path, "providers.apps.weight");
        assert_eq!(l.diagnostics[0].line, Some(5));
    }

    #[test]
    fn unknown_integration_kind_warns() {
        let l = load_str("[[integrations.nothing]]\nname = \"x\"\n");
        assert_eq!(l.diagnostics[0].severity, Severity::Warning);
        assert_eq!(l.diagnostics[0].path, "integrations.nothing");
    }

    #[test]
    fn display_format() {
        let d = Diagnostic {
            severity: Severity::Error,
            path: "general.hotkey".into(),
            line: Some(3),
            message: "bad".into(),
        };
        assert_eq!(d.to_string(), "error: line 3, general.hotkey: bad");
    }

    #[test]
    fn missing_file_is_default() {
        let dir = tempfile::tempdir().unwrap();
        let l = load_file(&dir.path().join("none.toml")).unwrap();
        assert_eq!(l.config, Config::default());
    }

    #[test]
    fn levenshtein_basics() {
        assert_eq!(levenshtein("kitten", "sitting"), 3);
        assert_eq!(levenshtein("", "abc"), 3);
        assert_eq!(closest("serch", &["search", "general"]), Some("search"));
        assert_eq!(closest("zzzzzz", &["search"]), None);
    }
}
