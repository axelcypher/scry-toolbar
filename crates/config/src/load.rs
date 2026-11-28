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
//! line, phrased for people rather than for parsers. The text is English; the common problems
//! also carry a stable code with the values of its placeholders, so the user interface can word
//! them in the user's language.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use indexmap::IndexMap;
use serde::de::DeserializeOwned;
use toml_edit::{Document, Item, TableLike};

use crate::integrations::Integrations;
use crate::model::{CONFIG_VERSION, Config};
use crate::secret_ref::{NOT_A_REFERENCE, SecretRefError};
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
    /// English text: for logs, and wherever the user interface has no translation of the code.
    pub message: String,
    /// Stable code of the message (`unknown-key`, `out-of-range`, …), worded by the user
    /// interface with [`Diagnostic::args`]; `None` for rare messages that exist only in English.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
    /// What Scry does about the problem (`section-defaults`, `entry-skipped`, …), in the order
    /// the message names it after the problem.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<&'static str>,
    /// Values of the placeholders of the code and the effects.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<&'static str, String>,
}

impl Diagnostic {
    /// Appends what Scry does about the problem to the message.
    pub(crate) fn add_effect(&mut self, effect: Effect<'_>) {
        self.message.push_str("; ");
        self.message.push_str(&effect.text());
        self.effects.push(effect.code());
        if let Effect::EntrySkipped(name) = effect {
            self.args.insert("entry", name.to_owned());
        }
    }
}

/// The text of a diagnostic: the English message, and its code with the placeholder values when
/// the user interface can word it in other languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Text {
    message: String,
    code: Option<&'static str>,
    args: BTreeMap<&'static str, String>,
}

impl Text {
    /// A message with a stable code; add the values of its placeholders with [`Text::arg`].
    pub(crate) fn coded(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: Some(code),
            args: BTreeMap::new(),
        }
    }

    pub(crate) fn arg(mut self, name: &'static str, value: impl ToString) -> Self {
        self.args.insert(name, value.to_string());
        self
    }
}

impl From<String> for Text {
    fn from(message: String) -> Self {
        Self {
            message,
            code: None,
            args: BTreeMap::new(),
        }
    }
}

impl From<&str> for Text {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

/// What Scry does about a problem; appended to its message ("…; the entry "x" is skipped").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Effect<'a> {
    /// The key is ignored.
    Ignored,
    /// The whole section falls back to its defaults.
    SectionDefaults,
    /// An optional section is switched off.
    SectionDisabled,
    /// The overrides of one provider are ignored.
    ProviderIgnored,
    /// The integration entry with this name is skipped.
    EntrySkipped(&'a str),
    /// The Vault section is switched off.
    VaultDisabled,
}

impl Effect<'_> {
    /// Stable code for the user interface (placeholder of `entry-skipped`: `entry`).
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Ignored => "ignored",
            Self::SectionDefaults => "section-defaults",
            Self::SectionDisabled => "section-disabled",
            Self::ProviderIgnored => "provider-ignored",
            Self::EntrySkipped(_) => "entry-skipped",
            Self::VaultDisabled => "vault-disabled",
        }
    }

    fn text(self) -> String {
        match self {
            Self::Ignored => "it is ignored".to_owned(),
            Self::SectionDefaults => "the whole section uses its defaults".to_owned(),
            Self::SectionDisabled => "the section is disabled".to_owned(),
            Self::ProviderIgnored => "the overrides of this provider are ignored".to_owned(),
            Self::EntrySkipped(name) => format!("the entry \"{name}\" is skipped"),
            Self::VaultDisabled => "Vault is disabled".to_owned(),
        }
    }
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
    /// Where the loaded entries of lists of tables are in the file.
    pub positions: EntryPositions,
}

/// Where the loaded entries of lists of tables (integrations, web search engines, Obsidian
/// vaults) are in the file. The loader skips broken entries, so after a skipped one an entry's
/// index in the configuration differs from its index in the file. Lists are named by their dotted
/// path (`integrations.services`, `web.engines`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryPositions {
    lists: BTreeMap<String, Positions>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Positions {
    /// File index of each loaded entry, in order.
    loaded: Vec<usize>,
    /// Number of entries in the file, the skipped ones included.
    in_file: usize,
}

impl EntryPositions {
    /// The file index of entry `index` of the loaded `list`. Indices past the loaded entries count
    /// on after the last entry of the file (new entries are appended there).
    pub fn file_index(&self, list: &str, index: usize) -> usize {
        match self.lists.get(list) {
            None => index,
            Some(p) => match p.loaded.get(index) {
                Some(i) => *i,
                None => p.in_file + (index - p.loaded.len()),
            },
        }
    }

    /// Whether the file has entries of `list` that the loader skipped.
    pub fn has_skipped(&self, list: &str) -> bool {
        self.lists
            .get(list)
            .is_some_and(|p| p.loaded.len() < p.in_file)
    }

    /// Whether a list at or below `keys` (`[]`: anywhere) has skipped entries: replacing that
    /// value as a whole would drop them.
    pub fn skipped_below(&self, keys: &[&str]) -> bool {
        let at = keys.join(".");
        self.lists.iter().any(|(list, p)| {
            p.loaded.len() < p.in_file
                && (keys.is_empty()
                    || *list == at
                    || list
                        .strip_prefix(at.as_str())
                        .is_some_and(|rest| rest.starts_with('.')))
        })
    }

    /// Records that the loaded entry `index` of `list` (with `len` entries so far) was left out
    /// after all.
    pub(crate) fn skip(&mut self, list: &str, index: usize, len: usize) {
        let p = self
            .lists
            .entry(list.to_owned())
            .or_insert_with(|| Positions {
                loaded: (0..len).collect(),
                in_file: len,
            });
        if index < p.loaded.len() {
            p.loaded.remove(index);
        }
    }
}

/// Counts the keys and list elements of a value (the most mistakes a repair loop can remove).
fn nodes(value: &toml::Value) -> usize {
    match value {
        toml::Value::Table(t) => t.values().map(|v| 1 + nodes(v)).sum(),
        toml::Value::Array(a) => a.iter().map(|v| 1 + nodes(v)).sum(),
        _ => 0,
    }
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
            positions: EntryPositions::default(),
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
            let detail = strip_quoted(e.message().trim());
            let mut args = BTreeMap::new();
            args.insert("detail", detail.clone());
            return Loaded {
                config: Config::default(),
                diagnostics: vec![Diagnostic {
                    severity: Severity::Error,
                    path: String::new(),
                    line,
                    message: format!("the file is not valid TOML: {detail}"),
                    code: Some("not-toml"),
                    effects: Vec::new(),
                    args,
                }],
                fatal: true,
                positions: EntryPositions::default(),
            };
        }
    };
    let doc = Document::parse(text.to_owned()).ok();
    let mut ctx = LoadContext {
        text,
        doc: doc.as_ref(),
        diagnostics: Vec::new(),
        positions: EntryPositions::default(),
    };
    let mut config = Config::default();

    for (key, value) in &table {
        match key.as_str() {
            "version" => match value.as_integer() {
                Some(v) if v == i64::from(CONFIG_VERSION) => {}
                Some(v) if v > i64::from(CONFIG_VERSION) => ctx.warn(
                    &["version"],
                    Text::coded(
                        "newer-version",
                        format!(
                            "the file was written by a newer Scry (format {v}, this version \
                             reads {CONFIG_VERSION}); unknown settings are ignored"
                        ),
                    )
                    .arg("found", v)
                    .arg("supported", CONFIG_VERSION),
                ),
                _ => ctx.warn(
                    &["version"],
                    Text::coded(
                        "bad-version",
                        format!("expected {CONFIG_VERSION}; the value is ignored"),
                    )
                    .arg("supported", CONFIG_VERSION),
                ),
            },
            "general" => config.general = ctx.load_section(&["general"], value),
            "appearance" => config.appearance = ctx.load_section(&["appearance"], value),
            "search" => config.search = ctx.load_section(&["search"], value),
            "actions" => config.actions = ctx.load_section(&["actions"], value),
            "vault" => config.vault = ctx.load_optional(&["vault"], value),
            // Their keys and list entries stand on their own: a mistake costs only that part.
            "web" => config.web = ctx.load_tolerant(&["web"], value),
            "files" => config.files = ctx.load_tolerant(&["files"], value),
            "apps" => config.apps = ctx.load_tolerant(&["apps"], value),
            "obsidian" => config.obsidian = ctx.load_tolerant(&["obsidian"], value),
            "ai" => config.ai = ctx.load_tolerant(&["ai"], value),
            "update" => config.update = ctx.load_section(&["update"], value),
            "providers" => config.providers = ctx.load_providers(value),
            "integrations" => match value.as_table() {
                Some(t) => config.integrations = Integrations::load(t, &mut ctx),
                None => ctx.error(
                    &["integrations"],
                    Text::coded(
                        "integrations-not-table",
                        "must be a table, e.g. [[integrations.proxmox]]",
                    ),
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
        positions: ctx.positions,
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
    "ai",
    "providers",
    "integrations",
    "update",
];

/// A segment of a path inside a section that is being repaired.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Key(String),
    Index(usize),
}

/// The key named in serde's "unknown field `x`, expected …".
fn unknown_field(message: &str) -> Option<String> {
    let rest = message.strip_prefix("unknown field `")?;
    rest.split_once('`').map(|(k, _)| k.to_owned())
}

/// The value at `path` inside a TOML value.
fn lookup<'a>(value: &'a toml::Value, path: &[Part]) -> Option<&'a toml::Value> {
    path.iter().try_fold(value, |node, p| match (p, node) {
        (Part::Key(k), toml::Value::Table(t)) => t.get(k),
        (Part::Index(i), toml::Value::Array(a)) => a.get(*i),
        _ => None,
    })
}

/// Removes the key or list entry at `path` from a TOML value. Returns whether something was
/// removed.
fn remove_part(value: &mut toml::Value, path: &[Part]) -> bool {
    let Some((last, parents)) = path.split_last() else {
        return false;
    };
    let mut node = value;
    for p in parents {
        let next = match (p, node) {
            (Part::Key(k), toml::Value::Table(t)) => t.get_mut(k),
            (Part::Index(i), toml::Value::Array(a)) => a.get_mut(*i),
            _ => None,
        };
        match next {
            Some(n) => node = n,
            None => return false,
        }
    }
    match (last, node) {
        (Part::Key(k), toml::Value::Table(t)) => t.remove(k).is_some(),
        (Part::Index(i), toml::Value::Array(a)) if *i < a.len() => {
            a.remove(*i);
            true
        }
        _ => false,
    }
}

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
    pub(crate) positions: EntryPositions,
}

impl<'a> LoadContext<'a> {
    /// A context without source text (for validating a configuration built in code).
    pub(crate) fn detached() -> LoadContext<'static> {
        LoadContext {
            text: "",
            doc: None,
            diagnostics: Vec::new(),
            positions: EntryPositions::default(),
        }
    }

    pub(crate) fn push(&mut self, severity: Severity, path: &[Seg<'_>], text: impl Into<Text>) {
        let text = text.into();
        let line = self.line_for(path);
        self.diagnostics.push(Diagnostic {
            severity,
            path: render_path(path),
            line,
            message: text.message,
            code: text.code,
            effects: Vec::new(),
            args: text.args,
        });
    }

    pub(crate) fn warn(&mut self, path: &[&str], text: impl Into<Text>) {
        let segs: Vec<Seg<'_>> = path.iter().map(|s| Seg::Key(s)).collect();
        self.push(Severity::Warning, &segs, text);
    }

    pub(crate) fn error(&mut self, path: &[&str], text: impl Into<Text>) {
        let segs: Vec<Seg<'_>> = path.iter().map(|s| Seg::Key(s)).collect();
        self.push(Severity::Error, &segs, text);
    }

    /// Appends what Scry does about it to the diagnostic reported last.
    pub(crate) fn effect_on_last(&mut self, effect: Effect<'_>) {
        if let Some(d) = self.diagnostics.last_mut() {
            d.add_effect(effect);
        }
    }

    pub(crate) fn unknown_key(&mut self, path: &[&str], known: &[&str]) {
        let key = path.last().copied().unwrap_or_default();
        self.warn(path, unknown_key_text(key, known));
        self.effect_on_last(Effect::Ignored);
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
                self.effect_on_last(Effect::SectionDefaults);
                T::default()
            }
        }
    }

    /// Deserializes a section whose keys and list entries stand on their own (search engines,
    /// exclusions): a mistake is reported and only the key or list entry it is in is left out,
    /// so one typo neither drops the user's exclusions nor brings back built-in lists.
    pub(crate) fn load_tolerant<T: DeserializeOwned + Default>(
        &mut self,
        path: &[&str],
        value: &toml::Value,
    ) -> T {
        let base: Vec<Seg<'_>> = path.iter().map(|s| Seg::Key(s)).collect();
        // Every repair removes a key or an entry, so there are never more repairs than those.
        let budget = nodes(value) + 1;
        let mut value = value.clone();
        // File positions of the entries of lists of tables, as entries are left out.
        let mut positions = EntryPositions::default();
        for _ in 0..budget {
            let err = match serde_path_to_error::deserialize::<_, T>(value.clone()) {
                Ok(v) => {
                    self.positions.lists.extend(positions.lists);
                    return v;
                }
                Err(err) => err,
            };
            let mut at: Vec<Part> = err
                .path()
                .iter()
                .filter_map(|seg| match seg {
                    serde_path_to_error::Segment::Seq { index } => Some(Part::Index(*index)),
                    serde_path_to_error::Segment::Map { key } => Some(Part::Key(key.clone())),
                    _ => None,
                })
                .collect();
            let message = err.into_inner().to_string();
            // An unknown key: its name is in the message (and usually already the end of the
            // path).
            let unknown = unknown_field(&message);
            if let Some(k) = &unknown
                && !matches!(at.last(), Some(Part::Key(last)) if last == k)
            {
                at.push(Part::Key(k.clone()));
            }
            // Leave out the list entry with the mistake, or else the key itself.
            let first_index = at.iter().position(|p| matches!(p, Part::Index(_)));
            let cut = match first_index {
                Some(i) => at[..=i].to_vec(),
                None => at.clone(),
            };
            // The list the entry is in (`web.engines`), if it holds tables (a text among search
            // engines counts as well); the message names the entry's place in the file, not in
            // what is left of the list.
            let list = first_index.and_then(|i| {
                let keys: Vec<&str> = at[..i]
                    .iter()
                    .filter_map(|p| match p {
                        Part::Key(k) => Some(k.as_str()),
                        Part::Index(_) => None,
                    })
                    .collect();
                let Some(Part::Index(j)) = at.get(i) else {
                    return None;
                };
                let entries = lookup(&value, &at[..i]).and_then(toml::Value::as_array)?;
                entries.iter().any(toml::Value::is_table).then(|| {
                    let mut dotted: Vec<&str> = path.to_vec();
                    dotted.extend(keys);
                    (dotted.join("."), *j, entries.len())
                })
            });
            let mut reported = at.clone();
            if let (Some(i), Some((name, j, _))) = (first_index, &list) {
                reported[i] = Part::Index(positions.file_index(name, *j));
            }
            let mut segs = base.clone();
            segs.extend(reported.iter().map(|p| match p {
                Part::Key(k) => Seg::Key(k.as_str()),
                Part::Index(i) => Seg::Index(*i),
            }));
            let severity = if unknown.is_some() {
                Severity::Warning
            } else {
                Severity::Error
            };
            self.push(severity, &segs, humanize(&message));
            if cut.is_empty() || !remove_part(&mut value, &cut) {
                self.effect_on_last(Effect::SectionDefaults);
                return T::default();
            }
            if let Some((name, j, len)) = list {
                positions.skip(&name, j, len);
            }
            self.effect_on_last(Effect::Ignored);
        }
        // Not reached (each round removes a part); said anyway rather than silently.
        self.push(
            Severity::Error,
            &base,
            Text::coded(
                "section-too-broken",
                "too many mistakes; the section uses its defaults",
            ),
        );
        self.effect_on_last(Effect::SectionDefaults);
        T::default()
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
            self.effect_on_last(Effect::SectionDisabled);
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
                Text::coded(
                    "not-a-list-of-tables",
                    format!("must be a list of tables: write each entry as [[integrations.{key}]]"),
                )
                .arg("key", key),
            );
            return Vec::new();
        };
        let mut out = Vec::with_capacity(items.len());
        let mut names = Vec::new();
        let mut loaded = Vec::with_capacity(items.len());
        for (i, item) in items.iter().enumerate() {
            let mut segs = base.clone();
            segs.push(Seg::Index(i));
            match self.deserialize::<T>(&segs, item) {
                Some(mut v) => {
                    if crate::integrations::check_entry(self, &mut v, i, &mut names) {
                        out.push(v);
                        loaded.push(i);
                    }
                }
                None => {
                    let name = item
                        .get("name")
                        .and_then(toml::Value::as_str)
                        .unwrap_or("?");
                    self.effect_on_last(Effect::EntrySkipped(name));
                }
            }
        }
        self.positions.lists.insert(
            path.join("."),
            Positions {
                loaded,
                in_file: items.len(),
            },
        );
        out
    }

    fn load_providers(
        &mut self,
        value: &toml::Value,
    ) -> IndexMap<String, crate::model::ProviderSettings> {
        let Some(table) = value.as_table() else {
            self.error(
                &["providers"],
                Text::coded(
                    "providers-not-table",
                    "must be a table, e.g. [providers.files]",
                ),
            );
            return IndexMap::new();
        };
        let mut out = IndexMap::new();
        for (id, v) in table {
            let segs = [Seg::Key("providers"), Seg::Key(id)];
            if let Some(settings) = self.deserialize(&segs, v) {
                out.insert(id.clone(), settings);
            } else {
                self.effect_on_last(Effect::ProviderIgnored);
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
                let text = humanize(&err.into_inner().to_string());
                self.push(Severity::Error, &segs, text);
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

/// "unknown key `x`", with the closest known key or the list of known keys.
fn unknown_key_text(key: &str, known: &[&str]) -> Text {
    match closest(key, known) {
        Some(best) => Text::coded(
            "unknown-key-did-you-mean",
            format!("unknown key `{key}` (did you mean `{best}`?)"),
        )
        .arg("key", key)
        .arg("suggestion", best),
        None if known.is_empty() => {
            Text::coded("unknown-key", format!("unknown key `{key}`")).arg("key", key)
        }
        None => {
            let list = known
                .iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", ");
            Text::coded(
                "unknown-key-known",
                format!("unknown key `{key}` (known keys: {list})"),
            )
            .arg("key", key)
            .arg("known", list)
        }
    }
}

/// Rewrites serde's messages into something a person can act on, with a code for the user
/// interface (`invalid-value` with the English text as detail when nothing more specific fits).
fn humanize(message: &str) -> Text {
    // The parser adds a line naming the key ("…\nin `token`"); the diagnostic's path says that.
    let m = message
        .split_once("\nin `")
        .map_or(message, |(head, _)| head)
        .trim();
    if m == SecretRefError::Plaintext.to_string() {
        return Text::coded("plaintext-secret", m);
    }
    if m == NOT_A_REFERENCE {
        return Text::coded("not-a-reference", m);
    }
    if let Some(code) = crate::secret_ref::invalid_code(m) {
        return Text::coded(code, m);
    }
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
        return unknown_key_text(key, &known);
    }
    if let Some(rest) = m.strip_prefix("missing field ") {
        return Text::coded("missing-key", format!("the required key {rest} is missing"))
            .arg("key", rest.trim_matches('`'));
    }
    if let Some(rest) = m.strip_prefix("unknown variant ") {
        let message = format!("unknown value {rest}");
        // serde: "unknown variant `x`, expected one of `a`, `b`" (or "expected `a`").
        return match rest.split_once(", expected ") {
            Some((value, expected)) => Text::coded("unknown-value", message)
                .arg("value", value.trim_matches('`'))
                .arg("expected", expected.trim_start_matches("one of ")),
            None => message.into(),
        };
    }
    if let Some(rest) = m.strip_prefix("invalid type: ") {
        let message = format!("wrong type: {rest}");
        // serde: "invalid type: string \"x\", expected u32".
        return match rest.split_once(", expected ") {
            Some((found, expected)) => Text::coded("wrong-type", message)
                .arg("found", found)
                .arg("expected", expected),
            None => message.into(),
        };
    }
    Text::coded("invalid-value", m).arg("detail", m)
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
            code: None,
            effects: Vec::new(),
            args: BTreeMap::new(),
        };
        assert_eq!(d.to_string(), "error: line 3, general.hotkey: bad");
    }

    fn first(text: &str) -> Diagnostic {
        load_str(text).diagnostics.remove(0)
    }

    fn args(d: &Diagnostic) -> Vec<(&str, &str)> {
        d.args.iter().map(|(k, v)| (*k, v.as_str())).collect()
    }

    #[test]
    fn common_messages_have_codes_and_values() {
        let d = first("[general]\nautostrat = true\n");
        assert_eq!(d.code, Some("unknown-key-did-you-mean"));
        assert_eq!(d.effects, ["section-defaults"]);
        assert_eq!(
            args(&d),
            [("key", "autostrat"), ("suggestion", "autostart")]
        );

        let d = first("[apperance]\n");
        assert_eq!(d.code, Some("unknown-key-did-you-mean"));
        assert_eq!(d.effects, ["ignored"]);
        assert!(d.message.ends_with("; it is ignored"), "{}", d.message);

        let d = first("[general]\nzzzzzz = 1\n");
        assert_eq!(d.code, Some("unknown-key-known"));
        assert!(d.args["known"].contains("`hotkey`"), "{:?}", d.args);

        let d = first("[appearance]\ntheme = \"purple\"\n");
        assert_eq!(d.code, Some("unknown-value"));
        assert_eq!(d.args["value"], "purple");
        assert!(d.args["expected"].contains("`dark`"), "{:?}", d.args);

        let d = first("[appearance]\nwidth = \"wide\"\n");
        assert_eq!(d.code, Some("wrong-type"), "{d:?}");
        assert!(d.args.contains_key("found") && d.args.contains_key("expected"));

        let d = first("[[integrations.services]]\nurl = \"https://a.example.internal\"\n");
        assert_eq!(d.code, Some("missing-key"));
        assert_eq!(d.args["key"], "name");
        assert_eq!(d.effects, ["entry-skipped"]);
        assert_eq!(d.args["entry"], "?");

        let d = first("[vault]\nurl = \"https://v.example.internal\"\ntoken = \"hvs.abcdef\"\n");
        assert_eq!(d.code, Some("plaintext-secret"), "{d:?}");
        assert_eq!(d.effects, ["section-disabled"]);
        assert!(!d.args.values().any(|v| v.contains("hvs.")), "{:?}", d.args);

        let d = first("[general]\nhotkey = \"Alt+Banana\"\n");
        assert_eq!(d.code, Some("invalid-value"));
        assert!(d.args["detail"].contains("Banana"), "{:?}", d.args);

        let d = first("[general\n");
        assert_eq!(d.code, Some("not-toml"));
        assert!(d.args.contains_key("detail"));

        let d = first("version = 7\n");
        assert_eq!(d.code, Some("newer-version"));
        assert_eq!(args(&d), [("found", "7"), ("supported", "1")]);
    }

    #[test]
    fn codes_and_values_reach_the_user_interface() {
        let d = first("[general]\nautostrat = true\n");
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(v["code"], "unknown-key-did-you-mean");
        assert_eq!(v["effects"], serde_json::json!(["section-defaults"]));
        assert_eq!(v["args"]["key"], "autostrat");
        // Messages without a code carry only the text.
        let plain = Diagnostic {
            code: None,
            effects: Vec::new(),
            args: BTreeMap::new(),
            ..d
        };
        let v = serde_json::to_value(&plain).unwrap();
        assert!(
            v.get("code").is_none() && v.get("effects").is_none() && v.get("args").is_none(),
            "{v}"
        );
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
