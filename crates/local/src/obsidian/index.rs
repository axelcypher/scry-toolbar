//! Vault discovery and indexing.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::frontmatter::parse_frontmatter;

/// Largest note that is indexed (bigger files are usually exports or attachments).
const MAX_NOTE_BYTES: u64 = 2 * 1024 * 1024;
/// Text kept per note for full-text search and the preview.
const MAX_BODY_CHARS: usize = 32 * 1024;
/// Notes per vault (protects memory against a misconfigured folder like a whole drive).
const MAX_NOTES: usize = 50_000;

/// One note.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    /// Path inside the vault with forward slashes, including `.md`.
    pub rel: String,
    /// Title: frontmatter `title`, else the file name.
    pub title: String,
    pub aliases: Vec<String>,
    /// Frontmatter and inline `#tags`, without `#`.
    pub tags: Vec<String>,
    pub headings: Vec<String>,
    /// The body (without frontmatter), shortened; empty when full text is off.
    pub body: String,
    pub modified: SystemTime,
}

impl Note {
    /// The folder part of `rel` ("" for the vault root).
    pub fn folder(&self) -> &str {
        self.rel.rsplit_once('/').map_or("", |(f, _)| f)
    }
}

/// The notes of one vault.
#[derive(Debug, Clone, PartialEq)]
pub struct VaultIndex {
    /// Vault name as Obsidian knows it (used in `obsidian://` links).
    pub name: String,
    pub path: PathBuf,
    pub notes: Vec<Note>,
}

/// Vaults Obsidian knows, from `<appdata>/obsidian/obsidian.json`: `(name, path)`.
pub fn detect_vaults(appdata: &Path) -> Vec<(String, PathBuf)> {
    let file = appdata.join("obsidian").join("obsidian.json");
    let Ok(text) = std::fs::read_to_string(&file) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        tracing::warn!(file = %file.display(), "cannot read Obsidian's vault list");
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf)> = json
        .get("vaults")
        .and_then(serde_json::Value::as_object)
        .map(|vaults| {
            vaults
                .values()
                .filter_map(|v| v.get("path").and_then(serde_json::Value::as_str))
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
                .map(|p| (vault_name(&p), p))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out.dedup();
    out
}

/// Obsidian names a vault after its folder.
pub fn vault_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Reads every note of a vault.
pub fn index_vault(name: &str, path: &Path, exclude: &[String], full_text: bool) -> VaultIndex {
    let mut notes = Vec::new();
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                let rel = relative(path, &p);
                let skip = file_name.starts_with('.')
                    || exclude
                        .iter()
                        .any(|e| rel == *e || rel.starts_with(&format!("{e}/")));
                if !skip {
                    stack.push(p);
                }
            } else if kind.is_file() && file_name.to_lowercase().ends_with(".md") {
                if notes.len() >= MAX_NOTES {
                    tracing::warn!(
                        vault = name,
                        "note limit reached; the rest of the vault is not indexed"
                    );
                    break;
                }
                if let Some(note) = read_note(path, &p, full_text) {
                    notes.push(note);
                }
            }
        }
    }
    notes.sort_by(|a, b| a.rel.cmp(&b.rel));
    VaultIndex {
        name: name.to_owned(),
        path: path.to_path_buf(),
        notes,
    }
}

fn relative(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Reads and parses one note; `None` for unreadable or oversized files.
pub(super) fn read_note(root: &Path, file: &Path, full_text: bool) -> Option<Note> {
    let meta = std::fs::metadata(file).ok()?;
    if meta.len() > MAX_NOTE_BYTES {
        return None;
    }
    let bytes = std::fs::read(file).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let (fm, body) = parse_frontmatter(&text);
    let rel = relative(root, file);
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut tags = fm.tags;
    for t in inline_tags(body) {
        if !tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
            tags.push(t);
        }
    }
    let headings = body
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix('#'))
        .filter(|h| h.starts_with(['#', ' ']))
        .map(|h| h.trim_start_matches('#').trim().to_owned())
        .filter(|h| !h.is_empty())
        .take(64)
        .collect();
    Some(Note {
        rel,
        title: fm.title.unwrap_or(stem),
        aliases: fm.aliases,
        tags,
        headings,
        body: if full_text {
            body.chars().take(MAX_BODY_CHARS).collect()
        } else {
            String::new()
        },
        modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
    })
}

/// `#tag` and `#nested/tag` in the text, outside code spans and headings.
fn inline_tags(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_fence = false;
    for line in body.lines() {
        let t = line.trim_start();
        if t.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || t.starts_with('#') && t[1..].starts_with(['#', ' ']) || t.starts_with("# ") {
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        let mut in_code = false;
        while i < chars.len() {
            let c = chars[i];
            if c == '`' {
                in_code = !in_code;
            } else if c == '#' && !in_code && (i == 0 || chars[i - 1].is_whitespace()) {
                let tag: String = chars[i + 1..]
                    .iter()
                    .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
                    .collect();
                // A tag needs a non-digit ("#123" is an issue number).
                if !tag.is_empty()
                    && tag.chars().any(|c| !c.is_ascii_digit())
                    && !out.contains(&tag)
                {
                    i += tag.chars().count();
                    out.push(tag);
                }
            }
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn indexes_notes_with_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "Ideen/Launcher.md",
            "---\ntags: [idee]\naliases: [Scry]\n---\n# Launcher\n## Status\nText mit #windows und `#nocode` #123\n",
        );
        write(root, "Root note.md", "plain");
        write(root, ".obsidian/workspace.md", "ignored");
        write(root, ".trash/old.md", "ignored");
        write(root, "Archiv/x.md", "excluded");
        write(root, "image.png", "not a note");
        let v = index_vault("vault", root, &["Archiv".to_owned()], true);
        let rels: Vec<_> = v.notes.iter().map(|n| n.rel.as_str()).collect();
        assert_eq!(rels, ["Ideen/Launcher.md", "Root note.md"]);
        let n = &v.notes[0];
        assert_eq!(n.title, "Launcher");
        assert_eq!(n.folder(), "Ideen");
        assert_eq!(n.aliases, ["Scry"]);
        assert_eq!(n.tags, ["idee", "windows"]);
        assert_eq!(n.headings, ["Launcher", "Status"]);
        assert!(n.body.contains("Text mit"));
        let without = index_vault("vault", root, &[], false);
        assert!(without.notes.iter().all(|n| n.body.is_empty()));
        assert_eq!(
            without.notes.len(),
            3,
            "Archiv is included without the exclusion"
        );
    }

    #[test]
    fn detects_vaults_from_obsidian_json() {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("My Vault");
        std::fs::create_dir_all(&vault).unwrap();
        let json = serde_json::json!({"vaults": {"abc": {"path": vault, "ts": 1, "open": true}, "gone": {"path": "C:/does/not/exist"}}});
        write(dir.path(), "obsidian/obsidian.json", &json.to_string());
        assert_eq!(
            detect_vaults(dir.path()),
            vec![("My Vault".to_owned(), vault)]
        );
        assert!(detect_vaults(&dir.path().join("none")).is_empty());
    }

    #[test]
    fn inline_tag_rules() {
        assert_eq!(inline_tags("a #x/y b#no #-ok"), ["x/y", "-ok"]);
        assert!(inline_tags("```\n#code\n```\n# Heading").is_empty());
    }
}
