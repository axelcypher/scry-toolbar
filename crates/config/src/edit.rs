//! Editing `scry.toml` without losing the user's comments and layout.
//!
//! The settings window sends a list of [`EditOp`]s (set or remove the value at a path). They are
//! applied to the parsed document with `toml_edit`, which keeps comments, key order and
//! formatting of everything that does not change. Objects are merged key by key into existing
//! tables, so editing one field of an integration entry leaves the comments of its other fields
//! in place.
//!
//! [`save`] writes atomically (temporary file, then rename), keeps the previous file as
//! `scry.toml.bak`, and refuses to write a result that does not load cleanly.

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
    #[error("the change would make the configuration invalid")]
    Invalid(Vec<Diagnostic>),
    #[error("cannot write {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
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
    Ok(doc.to_string())
}

/// Applies the operations to the file at `path`, validates the result and writes it.
///
/// The write is refused with [`EditError::Invalid`] if the result is not valid TOML or has more
/// errors than the current file (so a pre-existing mistake elsewhere does not block saving).
pub fn save(path: &Path, ops: &[EditOp]) -> Result<Loaded, EditError> {
    let current = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(EditError::Io {
                path: path.display().to_string(),
                source,
            });
        }
    };
    let before = load_str(&current);
    let text = apply(&current, ops)?;
    let after = load_str(&text);
    let errors = |l: &Loaded| {
        l.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count()
    };
    if after.fatal || errors(&after) > errors(&before) {
        return Err(EditError::Invalid(after.diagnostics));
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
            set(child, rest, value, depth + 1)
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
                    Ok(())
                } else {
                    Err("cannot set a key inside an inline array element".to_owned())
                }
            }
            _ => Err(format!("index {i} used on a value that is not a list")),
        },
    }
}

fn implicit_table() -> Table {
    let mut t = Table::new();
    t.set_implicit(true);
    t
}

/// Writes `value` into `item`, merging objects into existing tables key by key.
fn merge(item: &mut Item, value: &serde_json::Value, depth: usize) {
    match (item.as_table_like_mut(), value) {
        (Some(table), serde_json::Value::Object(map)) => {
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
        _ => {}
    }
    match (&mut *item, value) {
        (Item::ArrayOfTables(array), serde_json::Value::Array(values))
            if values.iter().all(serde_json::Value::is_object) =>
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
        (Item::Value(existing), v) if !v.is_object() => {
            // Keep the decoration (comments) of the old value.
            let decor = existing.decor().clone();
            let was_float = existing.is_float();
            let mut fresh = to_value(v);
            if was_float {
                if let Value::Integer(i) = &fresh {
                    #[allow(clippy::cast_precision_loss)]
                    let f = *i.value() as f64;
                    fresh = Value::from(f);
                }
            }
            *fresh.decor_mut() = decor;
            *existing = fresh;
        }
        _ => *item = new_item(value, depth),
    }
}

fn new_item(value: &serde_json::Value, depth: usize) -> Item {
    match value {
        serde_json::Value::Object(map) if depth <= 2 => {
            let mut t = Table::new();
            for (k, v) in map {
                if !v.is_null() {
                    // Nested objects of a section become inline tables (`tls = { … }`).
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
    fn invalid_current_file_is_reported() {
        assert!(matches!(apply("[general", &[]), Err(EditError::Parse(_))));
    }
}
