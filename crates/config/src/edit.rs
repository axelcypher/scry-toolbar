//! Editing `scry.toml` without losing the user's comments and layout.
//!
//! The settings window sends a list of [`EditOp`]s (set or remove the value at a path). They are
//! applied to the parsed document with `toml_edit`, which keeps comments, key order and
//! formatting of everything that does not change. Objects are merged key by key into existing
//! tables, so editing one field of an integration entry leaves the comments of its other fields
//! in place.
//!
//! [`save`] writes atomically (temporary file, then rename), keeps the previous file as
//! `scry.toml.bak`, keeps the file's line endings, and refuses to write a result that adds a
//! configuration error. [`save_if_unchanged`] also refuses when the file changed since the
//! settings window read it (its [`revision`]), so edits made by hand are not overwritten.
//!
//! An operation never does nothing silently: a path that does not fit the file (a key inside a
//! plain value, an index beyond a list) is an [`EditError::Path`], and a save whose operations
//! leave the file exactly as it was is an [`EditError::Unchanged`]. Removing a key that is not in
//! the file is fine on its own (the key is already absent, its default applies).
//!
//! The settings window numbers integration entries as the loaded configuration has them; the
//! loader skips broken entries, so [`save_if_unchanged`] translates those indices to positions
//! in the file and never edits an entry the window did not show.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

use crate::load::{Diagnostic, EntryPositions, Loaded, load_str};

/// One segment of a path: a table key or an array index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PathSegment {
    Key(String),
    Index(usize),
}

/// Set (`value` present) or remove (`value` absent or `null`) the value at `path`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditOp {
    pub path: Vec<PathSegment>,
    #[serde(default)]
    pub value: Option<serde_json::Value>,
}

impl EditOp {
    pub fn set(path: &[&str], value: serde_json::Value) -> Self {
        Self {
            path: path
                .iter()
                .map(|k| PathSegment::Key((*k).to_owned()))
                .collect(),
            value: Some(value),
        }
    }

    pub fn remove(path: &[&str]) -> Self {
        Self {
            path: path
                .iter()
                .map(|k| PathSegment::Key((*k).to_owned()))
                .collect(),
            value: None,
        }
    }
}

/// Why an edit could not be applied or saved.
#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("the current file is not valid TOML: {0}")]
    Parse(String),
    #[error("{path}: {message}")]
    Path { path: String, message: String },
    /// The change adds these errors.
    #[error("the change would make the configuration invalid")]
    Invalid(Vec<Diagnostic>),
    #[error("the file was changed by someone else in the meantime")]
    Conflict,
    /// There were operations, but the file would stay exactly as it is: the values are already
    /// there, or a cleared field was not set in the file in the first place.
    #[error("the changes do not alter the file")]
    Unchanged,
    /// The change replaces or removes a whole list whose file has entries Scry could not load
    /// (and the settings window therefore did not show); they would be lost.
    #[error(
        "{path}: the file has entries here that could not be loaded; fix them in scry.toml first"
    )]
    SkippedEntries { path: String },
    #[error("cannot read {path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("cannot write {path}: {source}")]
    Write {
        path: String,
        source: std::io::Error,
    },
}

impl EditError {
    /// Stable code for the user interface: `parse`, `path`, `invalid`, `conflict`, `unchanged`,
    /// `skipped-entries`, or `io` for a file that cannot be read or written (the message says
    /// which).
    pub fn code(&self) -> &'static str {
        match self {
            Self::Parse(_) => "parse",
            Self::Path { .. } => "path",
            Self::Invalid(_) => "invalid",
            Self::Conflict => "conflict",
            Self::Unchanged => "unchanged",
            Self::SkippedEntries { .. } => "skipped-entries",
            Self::Read { .. } | Self::Write { .. } => "io",
        }
    }
}

/// Identifies a version of the file's text (FNV-1a over the bytes): what the settings window
/// read, to detect changes made in between.
pub fn revision(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}-{}", text.len())
}

/// Reads the file; a missing file is empty.
pub fn read(path: &Path) -> Result<String, EditError> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(source) => Err(EditError::Read {
            path: path.display().to_string(),
            source,
        }),
    }
}

fn render(path: &[PathSegment]) -> String {
    let mut out = String::new();
    for seg in path {
        match seg {
            PathSegment::Key(k) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(k);
            }
            PathSegment::Index(i) => out.push_str(&format!("[{i}]")),
        }
    }
    out
}

/// Applies the operations to TOML text and returns the new text.
pub fn apply(text: &str, ops: &[EditOp]) -> Result<String, EditError> {
    apply_tracked(text, ops).map(|(out, _)| out)
}

/// [`apply`], and whether the operations changed the document at all (line endings and a byte
/// order mark, which only the writing normalises, do not count).
fn apply_tracked(text: &str, ops: &[EditOp]) -> Result<(String, bool), EditError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| EditError::Parse(e.message().to_owned()))?;
    let crlf = text.contains("\r\n");
    let before = doc.to_string();
    for op in ops {
        if op.path.is_empty() {
            return Err(EditError::Path {
                path: String::new(),
                message: "empty path".to_owned(),
            });
        }
        let err = |message: &str| EditError::Path {
            path: render(&op.path),
            message: message.to_owned(),
        };
        materialize_default_list(&mut doc, &op.path).map_err(|m| err(&m))?;
        match op.value.as_ref().filter(|v| !v.is_null()) {
            Some(value) => set(doc.as_item_mut(), &op.path, value, 0).map_err(|m| err(&m))?,
            None => remove(doc.as_item_mut(), &op.path).map_err(|m| err(&m))?,
        }
    }
    let out = doc.to_string();
    let changed = out != before;
    // New lines come out with LF; a file written with CRLF (Notepad) keeps CRLF throughout.
    let out = if crlf {
        out.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        out
    };
    Ok((out, changed))
}

/// A list the file does not contain is in effect with its default (the built-in web search
/// engines). The settings window shows that list and addresses its entries by index; before such
/// an operation the default list is written into the file, so the index means what the window
/// showed.
fn materialize_default_list(doc: &mut DocumentMut, path: &[PathSegment]) -> Result<(), String> {
    let Some(at) = path.iter().position(|s| matches!(s, PathSegment::Index(_))) else {
        return Ok(());
    };
    let prefix = &path[..at];
    if prefix.is_empty() || present(doc.as_item(), prefix) {
        return Ok(());
    }
    match default_list(prefix) {
        Some(list) => set(doc.as_item_mut(), prefix, &list, 0),
        None => Ok(()),
    }
}

/// The default of a list with entries of its own (the serialised configuration leaves defaults
/// out, so they are named here). Lists that default to empty need nothing.
fn default_list(path: &[PathSegment]) -> Option<serde_json::Value> {
    let keys: Vec<&str> = path
        .iter()
        .map(|s| match s {
            PathSegment::Key(k) => Some(k.as_str()),
            PathSegment::Index(_) => None,
        })
        .collect::<Option<_>>()?;
    match keys.as_slice() {
        ["web", "engines"] => serde_json::to_value(crate::local::default_engines()).ok(),
        _ => None,
    }
}

/// Whether the document has a value at `path` (keys only).
fn present(item: &Item, path: &[PathSegment]) -> bool {
    let mut current = item;
    for seg in path {
        let PathSegment::Key(k) = seg else {
            return true;
        };
        match current.as_table_like().and_then(|t| t.get(k)) {
            Some(next) => current = next,
            None => return false,
        }
    }
    !current.is_none()
}

/// Applies the operations to the file at `path`, validates the result and writes it.
///
/// The write is refused with [`EditError::Invalid`] if the result is not valid TOML or has an
/// error the current file does not have (a pre-existing mistake elsewhere does not block saving,
/// but fixing one mistake does not excuse a new one), and with [`EditError::Unchanged`] if the
/// operations do not change the file (so nobody is told "saved" for a change that did nothing).
pub fn save(path: &Path, ops: &[EditOp]) -> Result<Loaded, EditError> {
    save_if_unchanged(path, ops, None)
}

/// [`save`], but only if the file still has the `expected` [`revision`].
///
/// Indices of entries of lists of tables (`["integrations", <kind>, <index>, …]`,
/// `["web", "engines", <index>, …]`) are positions in the loaded configuration, as the settings
/// window shows it; they are translated to positions in the file (see [`file_positions`]).
pub fn save_if_unchanged(
    path: &Path,
    ops: &[EditOp],
    expected: Option<&str>,
) -> Result<Loaded, EditError> {
    let current = read(path)?;
    if expected.is_some_and(|r| r != revision(&current)) {
        return Err(EditError::Conflict);
    }
    let before = load_str(&current);
    let ops = file_positions(ops, &before.positions)?;
    let (text, changed) = apply_tracked(&current, &ops)?;
    if !ops.is_empty() && !changed {
        return Err(EditError::Unchanged);
    }
    let after = load_str(&text);
    let added = added_errors(&before, &after);
    if after.fatal {
        return Err(EditError::Invalid(after.diagnostics));
    }
    if !added.is_empty() {
        return Err(EditError::Invalid(added));
    }
    write_atomic(path, &current, &text)?;
    Ok(after)
}

/// Translates indices of entries of lists of tables (integrations, web search engines, vaults)
/// from positions in the loaded configuration to positions in the file, which also holds the
/// entries the loader skipped. Replacing or removing a whole list (or the section or table it is
/// in) would drop such hidden entries, so that is refused while there are any.
pub fn file_positions(
    ops: &[EditOp],
    positions: &EntryPositions,
) -> Result<Vec<EditOp>, EditError> {
    ops.iter()
        .map(|op| {
            let mut op = op.clone();
            let keys: Vec<&str> = op
                .path
                .iter()
                .map_while(|s| match s {
                    PathSegment::Key(k) => Some(k.as_str()),
                    PathSegment::Index(_) => None,
                })
                .collect();
            let (depth, list) = (keys.len(), keys.join("."));
            if depth == op.path.len() {
                if positions.skipped_below(&keys) {
                    return Err(EditError::SkippedEntries {
                        path: render(&op.path),
                    });
                }
                return Ok(op);
            }
            if let Some(PathSegment::Index(i)) = op.path.get_mut(depth) {
                *i = positions.file_index(&list, *i);
            }
            Ok(op)
        })
        .collect()
}

/// The errors of `after` that `before` does not have. Entry indices do not count: removing an
/// entry moves the errors of the entries after it to other indices, which makes them no new ones.
fn added_errors(before: &Loaded, after: &Loaded) -> Vec<Diagnostic> {
    let key = |d: &Diagnostic| {
        let mut path = String::with_capacity(d.path.len());
        let mut in_index = false;
        for c in d.path.chars() {
            match c {
                '[' => in_index = true,
                ']' => in_index = false,
                _ if !in_index => path.push(c),
                _ => {}
            }
        }
        (path, d.message.clone())
    };
    let mut old: std::collections::HashMap<(String, String), usize> =
        std::collections::HashMap::new();
    for d in before.errors() {
        *old.entry(key(d)).or_default() += 1;
    }
    after
        .errors()
        .filter(|d| match old.get_mut(&key(d)) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
        })
        .cloned()
        .collect()
}

fn write_atomic(path: &Path, previous: &str, text: &str) -> Result<(), EditError> {
    let io = |source| EditError::Write {
        path: path.display().to_string(),
        source,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    if !previous.is_empty() {
        std::fs::write(sibling(path, "bak"), previous).map_err(io)?;
    }
    let tmp = sibling(path, "tmp");
    std::fs::write(&tmp, text).map_err(io)?;
    // Replaces the target atomically (MoveFileEx with MOVEFILE_REPLACE_EXISTING on Windows).
    std::fs::rename(&tmp, path).map_err(io)
}

fn sibling(path: &Path, ext: &str) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(format!(".{ext}"));
    path.with_file_name(name)
}

/// Sets `value` at `path` below `item`. `depth` counts table levels from the root (for choosing
/// between `[table]` and inline tables).
fn set(
    item: &mut Item,
    path: &[PathSegment],
    value: &serde_json::Value,
    depth: usize,
) -> Result<(), String> {
    let Some((first, rest)) = path.split_first() else {
        merge(item, value, depth);
        return Ok(());
    };
    match first {
        PathSegment::Key(key) => {
            if item.is_none() {
                *item = Item::Table(implicit_table());
            }
            let table = item
                .as_table_like_mut()
                .ok_or_else(|| format!("`{key}` is inside a value that is not a table"))?;
            if table.get(key).is_none() {
                if rest.is_empty() {
                    table.insert(key, new_item(value, depth + 1));
                    return Ok(());
                }
                let next_is_index = matches!(rest.first(), Some(PathSegment::Index(_)));
                let fresh = if next_is_index {
                    Item::ArrayOfTables(ArrayOfTables::new())
                } else if table.is_dotted() || depth >= 2 {
                    Item::Value(Value::InlineTable(InlineTable::new()))
                } else {
                    Item::Table(implicit_table())
                };
                table.insert(key, fresh);
            }
            let child = table
                .get_mut(key)
                .ok_or_else(|| format!("cannot create `{key}`"))?;
            let was_value = child.is_value();
            set(child, rest, value, depth + 1)?;
            // A table that became a value (`[[web.engines]]` emptied to `engines = []`) has no
            // spacing around `=` yet.
            if !was_value
                && table.get(key).is_some_and(Item::is_value)
                && let Some(mut k) = table.key_mut(key)
            {
                k.leaf_decor_mut().set_suffix(" ");
            }
            Ok(())
        }
        PathSegment::Index(i) => match item {
            Item::ArrayOfTables(array) => {
                if *i > array.len() {
                    return Err(format!("index {i} is beyond the {} entries", array.len()));
                }
                if rest.is_empty() && !value.is_object() {
                    // Merging it would replace the entry's table, which cannot be written back.
                    return Err(format!("entry {i} must be a table"));
                }
                if *i == array.len() {
                    array.push(Table::new());
                }
                let table = array.get_mut(*i).ok_or_else(|| format!("no entry {i}"))?;
                let mut wrapped = Item::Table(std::mem::take(table));
                let result = set(&mut wrapped, rest, value, depth + 1);
                if let Item::Table(t) = wrapped {
                    *table = t;
                }
                result
            }
            Item::Value(Value::Array(array)) => {
                if *i > array.len() {
                    return Err(format!("index {i} is beyond the {} elements", array.len()));
                }
                if rest.is_empty() {
                    // As in `[[…]]` lists: an entry of a list of tables stays a table, and a list of
                    // plain values takes no table (an empty list takes either).
                    if !array.is_empty() {
                        let tables = array.iter().any(Value::is_inline_table);
                        if tables && !value.is_object() {
                            return Err(format!("entry {i} must be a table"));
                        }
                        if !tables && value.is_object() {
                            return Err(format!("entry {i} must be a plain value, not a table"));
                        }
                    }
                    let v = to_value(value);
                    if *i == array.len() {
                        array.push(v);
                    } else if let Some(slot) = array.get_mut(*i) {
                        *slot = v;
                    }
                    return Ok(());
                }
                // A key inside an element: `services = [{ name = "a", … }]`.
                if *i == array.len() {
                    array.push(Value::InlineTable(InlineTable::new()));
                }
                let slot = array.get_mut(*i).ok_or_else(|| format!("no element {i}"))?;
                if !slot.is_inline_table() {
                    return Err(format!("element {i} is not a table"));
                }
                let mut wrapped = Item::Value(std::mem::replace(slot, Value::from(false)));
                // Everything below an inline value has to stay inline.
                let result = set(&mut wrapped, rest, value, INLINE_DEPTH);
                if let Item::Value(v) = wrapped {
                    *slot = v;
                }
                result
            }
            _ => Err(format!("index {i} used on a value that is not a list")),
        },
    }
}

/// Depth that makes [`set`] and [`new_item`] create only inline values.
const INLINE_DEPTH: usize = 100;

fn implicit_table() -> Table {
    let mut t = Table::new();
    t.set_implicit(true);
    t
}

/// Writes `value` into `item`, merging objects into existing tables key by key.
fn merge(item: &mut Item, value: &serde_json::Value, depth: usize) {
    if let (Some(table), serde_json::Value::Object(map)) = (item.as_table_like_mut(), value) {
        let existing: Vec<String> = table.iter().map(|(k, _)| k.to_owned()).collect();
        for key in existing {
            if map.get(&key).is_none_or(serde_json::Value::is_null) {
                table.remove(&key);
            }
        }
        for (key, v) in map {
            if v.is_null() {
                continue;
            }
            match table.get_mut(key) {
                Some(child) => merge(child, v, depth + 1),
                None => {
                    table.insert(key, new_item(v, depth + 1));
                }
            }
        }
        return;
    }
    match (&mut *item, value) {
        // An empty list becomes `key = []` below: an empty `[[key]]` block would vanish from the
        // file, and the key's default (e.g. the built-in web engines) would apply again.
        (Item::ArrayOfTables(array), serde_json::Value::Array(values))
            if !values.is_empty() && values.iter().all(serde_json::Value::is_object) =>
        {
            while array.len() > values.len() {
                array.remove(array.len() - 1);
            }
            for (i, v) in values.iter().enumerate() {
                if i == array.len() {
                    array.push(Table::new());
                }
                if let Some(t) = array.get_mut(i) {
                    let mut wrapped = Item::Table(std::mem::take(t));
                    merge(&mut wrapped, v, depth + 1);
                    if let Item::Table(back) = wrapped {
                        *t = back;
                    }
                }
            }
        }
        (Item::Value(Value::Array(array)), serde_json::Value::Array(values))
            if values.iter().all(serde_json::Value::is_object)
                && array.iter().all(Value::is_inline_table) =>
        {
            // Inline entries are merged one by one as well, keeping their formatting.
            while array.len() > values.len() {
                array.remove(array.len() - 1);
            }
            for (i, v) in values.iter().enumerate() {
                if i == array.len() {
                    array.push(to_value(v));
                    continue;
                }
                if let Some(slot) = array.get_mut(i) {
                    let mut wrapped = Item::Value(std::mem::replace(slot, Value::from(false)));
                    merge(&mut wrapped, v, INLINE_DEPTH);
                    if let Item::Value(back) = wrapped {
                        *slot = back;
                    }
                }
            }
        }
        (Item::Value(existing), v) if !v.is_object() => {
            // Keep the decoration (comments) of the old value.
            let decor = existing.decor().clone();
            let was_float = existing.is_float();
            let mut fresh = to_value(v);
            if was_float && let Value::Integer(i) = &fresh {
                #[allow(clippy::cast_precision_loss)]
                let f = *i.value() as f64;
                fresh = Value::from(f);
            }
            *fresh.decor_mut() = decor;
            *existing = fresh;
        }
        _ => {
            *item = new_item(value, depth);
            // A value replacing a table has no spacing of its own: `key = value`.
            if let Item::Value(v) = item
                && v.decor().prefix().is_none()
            {
                v.decor_mut().set_prefix(" ");
            }
        }
    }
}

fn new_item(value: &serde_json::Value, depth: usize) -> Item {
    match value {
        serde_json::Value::Object(map) if depth <= 2 => Item::Table(table_of(map, depth)),
        serde_json::Value::Array(values)
            if !values.is_empty()
                && values.iter().all(serde_json::Value::is_object)
                && depth <= 2 =>
        {
            // Every entry is a `[[…]]` table, however deep the list itself is.
            let mut array = ArrayOfTables::new();
            for v in values {
                if let serde_json::Value::Object(map) = v {
                    array.push(table_of(map, depth + 1));
                }
            }
            Item::ArrayOfTables(array)
        }
        other => Item::Value(to_value(other)),
    }
}

/// A table of an object's values; nested objects become inline tables (`tls = { … }`).
fn table_of(map: &serde_json::Map<String, serde_json::Value>, depth: usize) -> Table {
    let mut t = Table::new();
    for (k, v) in map {
        if !v.is_null() {
            let item = if v.is_object() {
                Item::Value(to_value(v))
            } else {
                new_item(v, depth + 1)
            };
            t.insert(k, item);
        }
    }
    t
}

fn to_value(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::Bool(b) => Value::from(*b),
        serde_json::Value::Number(n) => match n.as_i64() {
            Some(i) => Value::from(i),
            None => Value::from(n.as_f64().unwrap_or(0.0)),
        },
        serde_json::Value::String(s) => Value::from(s.as_str()),
        serde_json::Value::Array(values) => {
            let mut a = Array::new();
            for v in values.iter().filter(|v| !v.is_null()) {
                a.push(to_value(v));
            }
            Value::Array(a)
        }
        serde_json::Value::Object(map) => {
            let mut t = InlineTable::new();
            for (k, v) in map {
                if !v.is_null() {
                    t.insert(k, to_value(v));
                }
            }
            Value::InlineTable(t)
        }
        // Callers filter nulls; an empty string is the least surprising fallback.
        serde_json::Value::Null => Value::from(""),
    }
}

/// Removes the value at `path` below `item`. A key that is not there is already removed; a path
/// that does not fit the document (a key inside a plain value, an index beyond a list or on
/// something that is no list) is an error, so the removal is never skipped silently.
fn remove(item: &mut Item, path: &[PathSegment]) -> Result<(), String> {
    let Some((first, rest)) = path.split_first() else {
        return Err("empty path".to_owned());
    };
    match first {
        PathSegment::Key(k) => {
            let table = item
                .as_table_like_mut()
                .ok_or_else(|| format!("`{k}` is inside a value that is not a table"))?;
            if rest.is_empty() {
                table.remove(k);
                return Ok(());
            }
            match table.get_mut(k) {
                Some(child) => remove(child, rest),
                // Already absent, and so is everything below it.
                None => Ok(()),
            }
        }
        PathSegment::Index(i) => match item {
            Item::ArrayOfTables(array) => {
                let len = array.len();
                if *i >= len {
                    return Err(format!("index {i} is beyond the {len} entries"));
                }
                if rest.is_empty() {
                    array.remove(*i);
                    return Ok(());
                }
                let table = array.get_mut(*i).ok_or_else(|| format!("no entry {i}"))?;
                let mut wrapped = Item::Table(std::mem::take(table));
                let result = remove(&mut wrapped, rest);
                if let Item::Table(back) = wrapped {
                    *table = back;
                }
                result
            }
            Item::Value(Value::Array(array)) => {
                let len = array.len();
                if *i >= len {
                    return Err(format!("index {i} is beyond the {len} elements"));
                }
                if rest.is_empty() {
                    array.remove(*i);
                    return Ok(());
                }
                // A key inside an element: `services = [{ name = "a", description = "…" }]`.
                let slot = array.get_mut(*i).ok_or_else(|| format!("no element {i}"))?;
                let mut wrapped = Item::Value(std::mem::replace(slot, Value::from(false)));
                let result = remove(&mut wrapped, rest);
                if let Item::Value(back) = wrapped {
                    *slot = back;
                }
                result
            }
            _ => Err(format!("index {i} used on a value that is not a list")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::Severity;
    use serde_json::json;

    const BASE: &str = "# my launcher\nversion = 1\n\n[general]\n# keep this comment\nhotkey = \"Alt+Space\" # trailing\nautostart = true\n\n[[integrations.services]]\n# photos\nname = \"photos\"\nurl = \"https://photos.example.internal\"\n";

    fn ops(v: serde_json::Value) -> Vec<EditOp> {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn set_scalar_keeps_comments() {
        let out = apply(
            BASE,
            &ops(json!([{"path": ["general", "hotkey"], "value": "Ctrl+Space"}])),
        )
        .unwrap();
        assert!(out.contains("# keep this comment"));
        assert!(out.contains("hotkey = \"Ctrl+Space\" # trailing"), "{out}");
        assert!(out.contains("# my launcher"));
    }

    #[test]
    fn creates_sections_and_nested_inline_tables() {
        let out = apply(BASE, &ops(json!([
            {"path": ["appearance", "width"], "value": 900},
            {"path": ["vault"], "value": {"url": "https://v.example.internal", "token": "credman:t", "tls": {"insecure_skip_verify": true}}}
        ]))).unwrap();
        let l = load_str(&out);
        assert!(l.config.vault.is_some(), "{out}\n{:?}", l.diagnostics);
        assert_eq!(l.config.appearance.width, 900);
        assert!(out.contains("[appearance]"), "{out}");
        assert!(out.contains("tls = {"), "{out}");
    }

    #[test]
    fn entries_are_merged_appended_and_removed() {
        // Edit one field of an entry: its comment survives.
        let out = apply(BASE, &ops(json!([
            {"path": ["integrations", "services", 0], "value": {"name": "photos", "url": "https://immich.example.internal", "aliases": ["immich"]}}
        ]))).unwrap();
        assert!(out.contains("# photos"), "{out}");
        assert!(out.contains("immich.example.internal"));
        // Append a second entry.
        let out = apply(&out, &ops(json!([
            {"path": ["integrations", "services", 1], "value": {"name": "git", "url": "https://git.example.internal"}}
        ]))).unwrap();
        assert_eq!(
            load_str(&out).config.integrations.services.len(),
            2,
            "{out}"
        );
        // Remove the first.
        let out = apply(
            &out,
            &ops(json!([{"path": ["integrations", "services", 0]}])),
        )
        .unwrap();
        let l = load_str(&out);
        assert_eq!(l.config.integrations.services.len(), 1);
        assert_eq!(l.config.integrations.services[0].name, "git");
        // Index beyond the end is an error.
        assert!(apply(&out, &ops(json!([{"path": ["integrations", "services", 5], "value": {"name": "x", "url": "https://x"}}]))).is_err());
    }

    #[test]
    fn remove_nested_keys_and_missing_paths() {
        let text = "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example\"\ntls = { insecure_skip_verify = true }\n";
        let out = apply(
            text,
            &ops(json!([{"path": ["integrations", "services", 0, "tls"]}])),
        )
        .unwrap();
        assert!(!out.contains("tls"), "{out}");
        // Removing something absent is fine.
        apply(
            text,
            &ops(json!([{"path": ["vault", "url"]}, {"path": ["nope", 3]}])),
        )
        .unwrap();
    }

    #[test]
    fn floats_stay_floats() {
        let out = apply(
            "[appearance]\nfont_scale = 1.2\n",
            &ops(json!([{"path": ["appearance", "font_scale"], "value": 1}])),
        )
        .unwrap();
        assert!(out.contains("font_scale = 1.0"), "{out}");
        // A new float key written as integer still loads (serde accepts integers for floats).
        let out = apply(
            "",
            &ops(json!([{"path": ["appearance", "font_scale"], "value": 1}])),
        )
        .unwrap();
        assert!(load_str(&out).diagnostics.is_empty(), "{out}");
    }

    #[test]
    fn save_is_atomic_keeps_a_backup_and_refuses_invalid_results() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scry.toml");
        std::fs::write(&path, BASE).unwrap();
        let loaded = save(
            &path,
            &ops(json!([{"path": ["general", "autostart"], "value": false}])),
        )
        .unwrap();
        assert!(!loaded.config.general.autostart);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("scry.toml.bak")).unwrap(),
            BASE
        );
        assert!(!dir.path().join("scry.toml.tmp").exists());

        let before = std::fs::read_to_string(&path).unwrap();
        let err = save(
            &path,
            &ops(json!([{"path": ["general", "hotkey"], "value": "Banana"}])),
        )
        .unwrap_err();
        assert!(
            matches!(err, EditError::Invalid(ref d) if d.iter().any(|d| d.path == "general.hotkey")),
            "{err:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before,
            "nothing written"
        );

        // A new file is created.
        let fresh = dir.path().join("new").join("scry.toml");
        save(
            &fresh,
            &ops(json!([{"path": ["search", "frecency"], "value": false}])),
        )
        .unwrap();
        assert!(fresh.exists());
    }

    #[test]
    fn inline_entries_are_editable() {
        let text = "[integrations]\nservices = [{ name = \"a\", url = \"https://a.example.internal\" }] # mine\n";
        let out = apply(
            text,
            &ops(json!([
                {"path": ["integrations", "services", 0, "url"], "value": "https://b.example.internal"},
                {"path": ["integrations", "services", 0, "tls", "insecure_skip_verify"], "value": true},
                {"path": ["integrations", "services", 1], "value": {"name": "c", "url": "https://c.example.internal"}}
            ])),
        )
        .unwrap();
        let l = load_str(&out);
        assert!(
            l.diagnostics.iter().all(|d| d.severity != Severity::Error),
            "{out}\n{:?}",
            l.diagnostics
        );
        let services = &l.config.integrations.services;
        assert_eq!(services.len(), 2, "{out}");
        assert_eq!(services[0].url.to_string(), "https://b.example.internal/");
        assert!(services[0].tls.insecure_skip_verify);
        assert!(out.contains("# mine"), "{out}");
        // Whole entries are merged, too.
        let out = apply(
            text,
            &ops(json!([{"path": ["integrations", "services"], "value": [{"name": "a", "url": "https://z.example.internal"}]}])),
        )
        .unwrap();
        assert!(out.contains("services = [{"), "stays inline: {out}");
        assert!(out.contains("z.example.internal"));
    }

    #[test]
    fn line_endings_are_kept() {
        let text = "version = 1\r\n\r\n[general]\r\nhotkey = \"Alt+Space\"\r\n";
        let out = apply(
            text,
            &ops(json!([{"path": ["appearance", "width"], "value": 900}])),
        )
        .unwrap();
        assert!(!out.replace("\r\n", "").contains('\n'), "{out:?}");
        let lf = apply(
            "version = 1\n",
            &ops(json!([{"path": ["appearance", "width"], "value": 900}])),
        )
        .unwrap();
        assert!(!lf.contains('\r'));
    }

    #[test]
    fn a_new_error_is_refused_even_when_another_one_is_fixed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scry.toml");
        std::fs::write(&path, "[general]\nhotkey = \"Banana\"\n").unwrap();
        let err = save(
            &path,
            &ops(json!([
                {"path": ["general", "hotkey"], "value": "Ctrl+Space"},
                {"path": ["appearance", "accent"], "value": "not a colour"}
            ])),
        )
        .unwrap_err();
        match err {
            EditError::Invalid(added) => {
                assert_eq!(added.len(), 1, "{added:?}");
                assert_eq!(added[0].path, "appearance.accent");
            }
            other => panic!("{other:?}"),
        }
        // The old error alone does not block an unrelated change.
        save(
            &path,
            &ops(json!([{"path": ["appearance", "width"], "value": 900}])),
        )
        .unwrap();
    }

    #[test]
    fn changes_made_in_between_are_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scry.toml");
        std::fs::write(&path, BASE).unwrap();
        let seen = revision(&read(&path).unwrap());
        assert_eq!(revision(BASE), seen);
        std::fs::write(&path, format!("{BASE}\n[appearance]\nwidth = 800\n")).unwrap();
        let op = ops(json!([{"path": ["general", "autostart"], "value": false}]));
        let err = save_if_unchanged(&path, &op, Some(&seen)).unwrap_err();
        assert!(matches!(err, EditError::Conflict));
        assert_eq!(err.code(), "conflict");
        let fresh = revision(&read(&path).unwrap());
        save_if_unchanged(&path, &op, Some(&fresh)).unwrap();
        // A missing file has the revision of the empty text.
        assert_eq!(read(&dir.path().join("none.toml")).unwrap(), "");
    }

    #[test]
    fn built_in_lists_can_be_edited_by_index() {
        let keywords = |text: &str| -> Vec<String> {
            load_str(text)
                .config
                .web
                .engines
                .iter()
                .map(|e| e.keyword.clone())
                .collect()
        };
        // Add a seventh to the six built-in engines of an empty file.
        let out = apply(
            "# mine\n",
            &ops(json!([{"path": ["web", "engines", 6], "value": {"keyword": "sp", "name": "Startpage", "url": "https://www.startpage.com/do/search?q={query}"}}])),
        )
        .unwrap();
        assert_eq!(
            keywords(&out),
            ["g", "ddg", "gh", "yt", "wiki", "maps", "sp"],
            "{out}"
        );
        assert!(out.contains("# mine"), "the comment stays: {out}");
        // Edit one in place.
        let out = apply("", &ops(json!([{"path": ["web", "engines", 4, "url"], "value": "https://en.wikipedia.org/w/index.php?search={query}"}]))).unwrap();
        let l = load_str(&out);
        assert!(l.diagnostics.is_empty(), "{out}\n{:?}", l.diagnostics);
        assert_eq!(l.config.web.engines.len(), 6);
        assert!(l.config.web.engines[4].url.starts_with("https://en."));
        // Remove one.
        let out = apply("", &ops(json!([{"path": ["web", "engines", 5]}]))).unwrap();
        assert_eq!(keywords(&out), ["g", "ddg", "gh", "yt", "wiki"]);
        // A list that is in the file is used as it is.
        let own = "[[web.engines]]\nkeyword = \"ddg\"\nname = \"DuckDuckGo\"\nurl = \"https://duckduckgo.com/?q={query}\"\n";
        let out = apply(
            own,
            &ops(json!([{"path": ["web", "engines", 0, "global"], "value": true}])),
        )
        .unwrap();
        assert_eq!(keywords(&out), ["ddg"]);
        // Lists without defaults (integrations) are not filled in.
        assert!(apply("", &ops(json!([{"path": ["integrations", "services", 3, "url"], "value": "https://x.example.internal"}]))).is_err());
    }

    #[test]
    fn emptied_lists_stay_empty() {
        let text = "[[web.engines]]\nkeyword = \"g\"\nname = \"Google\"\nurl = \"https://www.google.com/search?q={query}\"\n";
        assert_eq!(load_str(text).config.web.engines.len(), 1);
        let out = apply(
            text,
            &ops(json!([{"path": ["web", "engines"], "value": []}])),
        )
        .unwrap();
        let l = load_str(&out);
        assert!(
            l.config.web.engines.is_empty(),
            "no engines, not the defaults: {out}"
        );
        assert!(out.contains("engines = []"), "{out}");
    }

    #[test]
    fn invalid_current_file_is_reported() {
        assert!(matches!(apply("[general", &[]), Err(EditError::Parse(_))));
    }

    #[test]
    fn keys_inside_inline_entries_are_removed() {
        let text = "[integrations]\nservices = [{ name = \"a\", url = \"https://a.example.internal\", description = \"old\", health = { path = \"/x\" }, tls = { fingerprint_sha256 = \"AA\" } }, { name = \"b\", url = \"https://b.example.internal\", icon = \"b\" }] # mine\n";
        let out = apply(
            text,
            &ops(json!([
                {"path": ["integrations", "services", 0, "description"]},
                {"path": ["integrations", "services", 0, "health", "path"]},
                {"path": ["integrations", "services", 0, "tls"]},
                {"path": ["integrations", "services", 1, "icon"]}
            ])),
        )
        .unwrap();
        let services = load_str(&out).config.integrations.services;
        assert_eq!(services.len(), 2, "{out}");
        assert_eq!(services[0].description, None, "{out}");
        assert_eq!(services[0].health.path, None, "{out}");
        assert!(services[0].tls.fingerprint_sha256.is_none(), "{out}");
        assert_eq!(services[1].icon, None, "{out}");
        assert!(out.contains("services = [{"), "stays inline: {out}");
        assert!(out.contains("# mine"), "{out}");
        assert!(out.contains("name = \"b\""), "{out}");
    }

    #[test]
    fn removals_that_do_not_fit_the_file_are_errors() {
        let text = "[general]\nhotkey = \"Alt+Space\"\n\n[integrations]\nservices = [{ name = \"a\", url = \"https://a.example.internal\" }]\n";
        for (path, why) in [
            (json!(["general", "hotkey", "key"]), "inside a value"),
            (json!(["general", 0]), "not a list"),
            (
                json!(["integrations", "services", 3, "description"]),
                "beyond",
            ),
            (json!(["integrations", "services", 1]), "beyond"),
        ] {
            let err = apply(text, &ops(json!([{ "path": path.clone() }]))).unwrap_err();
            assert!(
                matches!(&err, EditError::Path { message, .. } if message.contains(why)),
                "{path}: {err:?}"
            );
            assert_eq!(err.code(), "path");
        }
        let toml =
            "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\n";
        let err = apply(
            toml,
            &ops(json!([{"path": ["integrations", "services", 2]}])),
        )
        .unwrap_err();
        assert!(matches!(err, EditError::Path { .. }), "{err:?}");
        // A key that is not there is already removed.
        apply(
            text,
            &ops(json!([{"path": ["integrations", "services", 0, "description"]}])),
        )
        .unwrap();
    }

    #[test]
    fn an_entry_is_never_replaced_by_a_plain_value() {
        let text =
            "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\n";
        let err = apply(
            text,
            &ops(json!([{"path": ["integrations", "services", 0], "value": "x"}])),
        )
        .unwrap_err();
        assert!(
            matches!(&err, EditError::Path { message, .. } if message.contains("must be a table")),
            "{err:?}"
        );
        // The same for entries written inline; lists of texts still take texts.
        let text =
            "[integrations]\nservices = [{ name = \"a\", url = \"https://a.example.internal\" }]\n";
        let err = apply(
            text,
            &ops(json!([{"path": ["integrations", "services", 0], "value": "x"}])),
        )
        .unwrap_err();
        assert!(
            matches!(&err, EditError::Path { message, .. } if message.contains("must be a table")),
            "{err:?}"
        );
        let out = apply(
            "[files]\nexclude = [\"a\", \"b\"]\n",
            &ops(json!([{"path": ["files", "exclude", 1], "value": "c"}])),
        )
        .unwrap();
        assert!(out.contains(r#"exclude = ["a", "c"]"#), "{out}");
        let err = apply(
            "[files]\nexclude = [\"a\"]\n",
            &ops(json!([{"path": ["files", "exclude", 0], "value": {"x": 1}}])),
        )
        .unwrap_err();
        assert!(
            matches!(&err, EditError::Path { message, .. } if message.contains("plain value")),
            "{err:?}"
        );
    }

    #[test]
    fn a_save_without_effect_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scry.toml");
        let text = "\u{feff}[appearance]\r\nwidth = 900\r\n";
        std::fs::write(&path, text).unwrap();
        for op in [
            // Clearing a field the file does not set: its default stays in effect.
            json!([{"path": ["search", "fallback"]}]),
            json!([{"path": ["integrations", "services", 0, "description"]}]),
            // The file has this value already.
            json!([{"path": ["appearance", "width"], "value": 900}]),
        ] {
            let err = save(&path, &ops(op.clone())).unwrap_err();
            assert!(matches!(err, EditError::Unchanged), "{op}: {err:?}");
            assert_eq!(err.code(), "unchanged");
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        assert!(
            !dir.path().join("scry.toml.bak").exists(),
            "nothing written"
        );
        // An effective change next to an ineffective one is saved.
        let loaded = save(
            &path,
            &ops(json!([
                {"path": ["search", "fallback"]},
                {"path": ["appearance", "width"], "value": 1000}
            ])),
        )
        .unwrap();
        assert_eq!(loaded.config.appearance.width, 1000);
    }

    /// A file with a broken entry between two good ones: the window shows `a` and `c` as entries
    /// 0 and 1.
    const SKIPPED: &str = "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\n\n[[integrations.services]]\nname = \"b\"\nurl = \"ftp://b.example.internal\"\n\n[[integrations.services]]\nname = \"c\"\nurl = \"https://c.example.internal\"\n";

    fn saved_with(text: &str, op: serde_json::Value) -> (Result<Loaded, EditError>, String) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scry.toml");
        std::fs::write(&path, text).unwrap();
        let result = save(&path, &ops(op));
        (result, std::fs::read_to_string(&path).unwrap())
    }

    #[test]
    fn entries_are_edited_where_they_are_in_the_file() {
        let loaded = load_str(SKIPPED);
        let names: Vec<_> = loaded
            .config
            .integrations
            .services
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names, ["a", "c"]);
        assert_eq!(loaded.positions.file_index("integrations.services", 1), 2);
        assert_eq!(
            loaded.positions.file_index("integrations.services", 2),
            3,
            "appended after the file's last"
        );
        assert!(loaded.positions.has_skipped("integrations.services"));

        // Entry 1 of the window is "c", the third entry of the file.
        let (result, out) = saved_with(
            SKIPPED,
            json!([{"path": ["integrations", "services", 1, "description"], "value": "mine"}]),
        );
        result.unwrap();
        let c = out.find("name = \"c\"").unwrap();
        assert!(out[c..].contains("description = \"mine\""), "{out}");
        assert!(!out[..c].contains("description"), "{out}");

        // Removing it removes "c", not the broken "b" the window does not show.
        let (result, out) = saved_with(SKIPPED, json!([{"path": ["integrations", "services", 1]}]));
        result.unwrap();
        assert!(
            out.contains("name = \"b\"") && !out.contains("name = \"c\""),
            "{out}"
        );

        // A new entry goes after the broken one.
        let (result, out) = saved_with(
            SKIPPED,
            json!([{"path": ["integrations", "services", 2], "value": {"name": "d", "url": "https://d.example.internal"}}]),
        );
        result.unwrap();
        assert!(
            out.ends_with("name = \"d\"\nurl = \"https://d.example.internal\"\n"),
            "{out}"
        );
    }

    #[test]
    fn hidden_entries_are_never_dropped_with_their_list() {
        for op in [
            json!([{"path": ["integrations", "services"]}]),
            json!([{"path": ["integrations", "services"], "value": [{"name": "x", "url": "https://x.example.internal"}]}]),
            json!([{"path": ["integrations"]}]),
        ] {
            let (result, out) = saved_with(SKIPPED, op.clone());
            let err = result.unwrap_err();
            assert!(
                matches!(err, EditError::SkippedEntries { .. }),
                "{op}: {err:?}"
            );
            assert_eq!(err.code(), "skipped-entries");
            assert_eq!(out, SKIPPED, "nothing written");
        }
        // Without hidden entries the whole list may go.
        let text =
            "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\n";
        let (result, out) = saved_with(text, json!([{"path": ["integrations", "services"]}]));
        result.unwrap();
        assert!(!out.contains("services"), "{out}");
    }

    #[test]
    fn errors_that_only_move_to_another_index_are_not_new() {
        // Removing "a" moves the error of the broken "b" from index 1 to index 0.
        let (result, out) = saved_with(SKIPPED, json!([{"path": ["integrations", "services", 0]}]));
        result.unwrap();
        assert!(!out.contains("name = \"a\""), "{out}");
        // A second broken entry with the same problem is new, though.
        let (result, _) = saved_with(
            SKIPPED,
            json!([{"path": ["integrations", "services", 2], "value": {"name": "d", "url": "ftp://d.example.internal"}}]),
        );
        assert!(matches!(result, Err(EditError::Invalid(_))), "{result:?}");
    }

    #[test]
    fn read_and_write_failures_say_which() {
        let dir = tempfile::tempdir().unwrap();
        // A folder where the file should be: reading fails (not with "not found"), writing too.
        let path = dir.path().join("scry.toml");
        std::fs::create_dir_all(&path).unwrap();
        let err = read(&path).unwrap_err();
        assert!(matches!(err, EditError::Read { .. }), "{err:?}");
        assert_eq!(err.code(), "io");
        assert!(err.to_string().starts_with("cannot read "), "{err}");
        let err = write_atomic(&path, "", "version = 1\n").unwrap_err();
        assert!(matches!(err, EditError::Write { .. }), "{err:?}");
        assert!(err.to_string().starts_with("cannot write "), "{err}");
    }
}
