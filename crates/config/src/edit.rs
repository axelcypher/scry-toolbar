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

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

use crate::load::{Diagnostic, Loaded, Severity, load_str};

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
    #[error("cannot write {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
}

impl EditError {
    /// Stable code for the user interface (`parse`, `path`, `invalid`, `conflict`, `io`).
    pub fn code(&self) -> &'static str {
        match self {
            Self::Parse(_) => "parse",
            Self::Path { .. } => "path",
            Self::Invalid(_) => "invalid",
            Self::Conflict => "conflict",
            Self::Io { .. } => "io",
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
        Err(source) => Err(EditError::Io {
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
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| EditError::Parse(e.message().to_owned()))?;
    let crlf = text.contains("\r\n");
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
        match op.value.as_ref().filter(|v| !v.is_null()) {
            Some(value) => set(doc.as_item_mut(), &op.path, value, 0).map_err(|m| err(&m))?,
            None => remove(doc.as_item_mut(), &op.path).map_err(|m| err(&m))?,
        }
    }
    let out = doc.to_string();
    // New lines come out with LF; a file written with CRLF (Notepad) keeps CRLF throughout.
    Ok(if crlf {
        out.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        out
    })
}

/// Applies the operations to the file at `path`, validates the result and writes it.
///
/// The write is refused with [`EditError::Invalid`] if the result is not valid TOML or has an
/// error the current file does not have (a pre-existing mistake elsewhere does not block saving,
/// but fixing one mistake does not excuse a new one).
pub fn save(path: &Path, ops: &[EditOp]) -> Result<Loaded, EditError> {
    save_if_unchanged(path, ops, None)
}

/// [`save`], but only if the file still has the `expected` [`revision`].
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
    let text = apply(&current, ops)?;
    let after = load_str(&text);
    let errors = |l: &Loaded| -> Vec<Diagnostic> {
        l.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .cloned()
            .collect()
    };
    let old = errors(&before);
    let added: Vec<Diagnostic> = errors(&after)
        .into_iter()
        .filter(|d| {
            !old.iter()
                .any(|o| o.path == d.path && o.message == d.message)
        })
        .collect();
    if after.fatal {
        return Err(EditError::Invalid(after.diagnostics));
    }
    if !added.is_empty() {
        return Err(EditError::Invalid(added));
    }
    write_atomic(path, &current, &text)?;
    Ok(after)
}

fn write_atomic(path: &Path, previous: &str, text: &str) -> Result<(), EditError> {
    let io = |source| EditError::Io {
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
                    let v = to_value(value);
                    if *i == array.len() {
                        array.push(v);
                    } else if let Some(slot) = array.get_mut(*i) {
                        *slot = v;
                    }
                    return Ok(());
                }
                // A key inside an element: `services = [{ name = "a", â€¦ }]`.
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
        serde_json::Value::Object(map) if depth <= 2 => {
            let mut t = Table::new();
            for (k, v) in map {
                if !v.is_null() {
                    // Nested objects of a section become inline tables (`tls = { â€¦ }`).
                    let item = if v.is_object() {
                        Item::Value(to_value(v))
                    } else {
                        new_item(v, depth + 1)
                    };
                    t.insert(k, item);
                }
            }
            Item::Table(t)
        }
        serde_json::Value::Array(values)
            if !values.is_empty()
                && values.iter().all(serde_json::Value::is_object)
                && depth <= 2 =>
        {
            let mut array = ArrayOfTables::new();
            for v in values {
                if let Item::Table(t) = new_item(v, depth + 1) {
                    array.push(t);
                }
            }
            Item::ArrayOfTables(array)
        }
        other => Item::Value(to_value(other)),
    }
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

fn remove(item: &mut Item, path: &[PathSegment]) -> Result<(), String> {
    let Some((first, rest)) = path.split_first() else {
        return Ok(());
    };
    if rest.is_empty() {
        match first {
            PathSegment::Key(k) => {
                if let Some(t) = item.as_table_like_mut() {
                    t.remove(k);
                }
            }
            PathSegment::Index(i) => match item {
                Item::ArrayOfTables(a) if *i < a.len() => {
                    a.remove(*i);
                }
                Item::Value(Value::Array(a)) if *i < a.len() => {
                    a.remove(*i);
                }
                _ => {}
            },
        }
        return Ok(());
    }
    match first {
        PathSegment::Key(k) => match item.as_table_like_mut().and_then(|t| t.get_mut(k)) {
            Some(child) => remove(child, rest),
            // Already absent.
            None => Ok(()),
        },
        PathSegment::Index(i) => match item {
            Item::ArrayOfTables(a) => match a.get_mut(*i) {
                Some(table) => {
                    let mut wrapped = Item::Table(std::mem::take(table));
                    let result = remove(&mut wrapped, rest);
                    if let Item::Table(back) = wrapped {
                        *table = back;
                    }
                    result
                }
                None => Ok(()),
            },
            _ => Ok(()),
        },
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
}
