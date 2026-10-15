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

/// One note. Built with [`Note::new`], which also prepares the lower-case search text; the
/// fields can only be read from outside, so they never drift from that text.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    /// Path inside the vault with forward slashes, including `.md`.
    pub(crate) rel: String,
    /// Title: frontmatter `title`, else the file name.
    pub(crate) title: String,
    pub(crate) aliases: Vec<String>,
    /// Frontmatter and inline `#tags`, without `#`.
    pub(crate) tags: Vec<String>,
    pub(crate) headings: Vec<String>,
    /// The body (without frontmatter), shortened; empty when full text is off.
    pub(crate) body: String,
    pub(crate) modified: SystemTime,
    /// Lower-case search text, prepared once instead of on every keystroke.
    lower: Lower,
}

/// The lower-case text a note is searched in.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Lower {
    /// Title, aliases, tags and path.
    pub meta: String,
    /// The body (empty when full text is off).
    pub body: String,
}

impl Note {
    pub fn new(
        rel: String,
        title: String,
        aliases: Vec<String>,
        tags: Vec<String>,
        headings: Vec<String>,
        body: String,
        modified: SystemTime,
    ) -> Self {
        let lower = Lower {
            meta: format!(
                "{} {} {} {}",
                title.to_lowercase(),
                aliases.join(" ").to_lowercase(),
                tags.join(" ").to_lowercase(),
                rel.to_lowercase()
            ),
            body: body.to_lowercase(),
        };
        Self {
            rel,
            title,
            aliases,
            tags,
            headings,
            body,
            modified,
            lower,
        }
    }

    pub fn rel(&self) -> &str {
        &self.rel
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn aliases(&self) -> &[String] {
        &self.aliases
    }

    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    pub fn headings(&self) -> &[String] {
        &self.headings
    }

    pub fn body(&self) -> &str {
        &self.body
    }

    pub fn modified(&self) -> SystemTime {
        self.modified
    }

    /// The folder part of `rel` ("" for the vault root).
    pub fn folder(&self) -> &str {
        self.rel.rsplit_once('/').map_or("", |(f, _)| f)
    }

    pub(crate) fn lower(&self) -> &Lower {
        &self.lower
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

/// Vaults Obsidian knows, from `<appdata>/obsidian/obsidian.json`: `(name, path)`. Whether
/// their folders can be reached is not checked here (that can take long for a share).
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

/// Notes are read by this many threads: vaults on a network share are bound by latency, not
/// bandwidth.
const READERS: usize = 8;

/// Whether a path inside the vault (relative, `/`-separated) is left out: hidden folders such as
/// `.obsidian` and `.trash`, and the configured folders.
fn excluded(rel: &str, exclude: &[String]) -> bool {
    rel.split('/').any(|part| part.starts_with('.'))
        || exclude
            .iter()
            .map(|e| e.trim().trim_matches('/'))
            .filter(|e| !e.is_empty())
            .any(|e| rel == e || rel.starts_with(&format!("{e}/")))
}

/// The note files of a vault.
fn note_files(name: &str, path: &Path, exclude: &[String]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if excluded(&relative(path, &p), exclude) {
                continue;
            }
            if kind.is_dir() {
                stack.push(p);
            } else if kind.is_file() && p.to_string_lossy().to_lowercase().ends_with(".md") {
                if files.len() >= MAX_NOTES {
                    tracing::warn!(
                        vault = name,
                        "note limit reached; the rest of the vault is not indexed"
                    );
                    return files;
                }
                files.push(p);
            }
        }
    }
    files
}

/// Reads every note of a vault.
pub fn index_vault(name: &str, path: &Path, exclude: &[String], full_text: bool) -> VaultIndex {
    let files = note_files(name, path, exclude);
    let chunk = files.len().div_ceil(READERS).max(1);
    let mut notes: Vec<Note> = std::thread::scope(|scope| {
        let workers: Vec<_> = files
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .filter_map(|f| read_note(path, f, full_text))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_default())
            .collect()
    });
    notes.sort_by(|a, b| a.rel.cmp(&b.rel));
    VaultIndex {
        name: name.to_owned(),
        path: path.to_path_buf(),
        notes,
    }
}

/// Changes on disk: the relative path and the note as it is now. `None` means the path is gone,
/// and with it every note below it (a deleted folder).
pub type Changes = Vec<(String, Option<Note>)>;

/// Reads the notes behind changed paths (from the file watcher), without touching the index.
/// `None` when the change cannot be applied note by note (a folder appeared or was renamed into
/// the vault: its notes are not listed in the event), so the vault has to be read again.
pub fn read_changes(
    root: &Path,
    changed: &[PathBuf],
    exclude: &[String],
    full_text: bool,
) -> Option<Changes> {
    let mut out: Changes = Vec::new();
    for p in changed {
        let Ok(inside) = p.strip_prefix(root) else {
            continue;
        };
        let rel = inside.to_string_lossy().replace('\\', "/");
        if rel.is_empty() || excluded(&rel, exclude) || out.iter().any(|(r, _)| *r == rel) {
            continue;
        }
        let is_note = rel.to_lowercase().ends_with(".md");
        if is_note {
            out.push((rel, read_note(root, p, full_text)));
        } else if p.is_dir() {
            // A new folder: its notes are not listed in the event.
            return None;
        } else if !p.exists() {
            // A deleted attachment or folder: the notes below it (if any) go.
            out.push((rel, None));
        }
    }
    Some(out)
}

/// Puts read changes into the index (quick; the reading happened before).
pub fn apply(vault: &mut VaultIndex, changes: Changes) {
    for (rel, note) in changes {
        let below = format!("{rel}/");
        vault
            .notes
            .retain(|n| n.rel != rel && !n.rel.starts_with(&below));
        if let Some(note) = note {
            let at = vault.notes.partition_point(|n| n.rel < note.rel);
            vault.notes.insert(at, note);
        }
    }
}

/// [`read_changes`] and [`apply`] in one; `false` means the vault has to be read again.
#[cfg(test)]
pub fn apply_changes(
    vault: &mut VaultIndex,
    changed: &[PathBuf],
    exclude: &[String],
    full_text: bool,
) -> bool {
    match read_changes(&vault.path, changed, exclude, full_text) {
        Some(changes) => {
            apply(vault, changes);
            true
        }
        None => false,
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
    Some(Note::new(
        rel,
        fm.title.unwrap_or(stem),
        fm.aliases,
        tags,
        headings,
        if full_text {
            body.chars().take(MAX_BODY_CHARS).collect()
        } else {
            String::new()
        },
        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
    ))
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
        // Missing folders are kept: the indexer checks them in the background and tries again.
        assert_eq!(
            detect_vaults(dir.path()),
            vec![
                ("My Vault".to_owned(), vault),
                ("exist".to_owned(), PathBuf::from("C:/does/not/exist"))
            ]
        );
        assert!(detect_vaults(&dir.path().join("none")).is_empty());
    }

    #[test]
    fn changes_are_applied_note_by_note() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "a.md", "# A");
        write(root, "Ideen/b.md", "# B");
        let mut v = index_vault("v", root, &[], true);
        assert_eq!(v.notes.len(), 2);
        // Edited, created and deleted notes.
        write(root, "a.md", "---\ntitle: Neu\n---\n");
        write(root, "Ideen/c.md", "# C");
        std::fs::remove_file(root.join("Ideen/b.md")).unwrap();
        let changed = [
            root.join("a.md"),
            root.join("Ideen/c.md"),
            root.join("Ideen/b.md"),
            root.join(".obsidian/workspace.json"),
        ];
        assert!(apply_changes(&mut v, &changed, &[], true));
        let rels: Vec<_> = v.notes.iter().map(|n| n.rel.as_str()).collect();
        assert_eq!(rels, ["Ideen/c.md", "a.md"]);
        assert_eq!(v.notes[1].title, "Neu");
        // A deleted attachment changes nothing; a deleted folder takes its notes along.
        write(root, "Ideen/bild.png", "png");
        std::fs::remove_file(root.join("Ideen/bild.png")).unwrap();
        assert!(apply_changes(
            &mut v,
            &[root.join("Ideen/bild.png")],
            &[],
            true
        ));
        assert_eq!(v.notes.len(), 2);
        std::fs::remove_dir_all(root.join("Ideen")).unwrap();
        assert!(apply_changes(&mut v, &[root.join("Ideen")], &[], true));
        let rels: Vec<_> = v.notes.iter().map(|n| n.rel.as_str()).collect();
        assert_eq!(rels, ["a.md"]);
        // A new folder (created or moved in) needs a full pass.
        write(root, "Neu/d.md", "# D");
        assert!(!apply_changes(&mut v, &[root.join("Neu")], &[], true));
        // Paths outside the vault and excluded folders are ignored.
        assert!(apply_changes(
            &mut v,
            &[PathBuf::from("C:/elsewhere/x.md")],
            &[],
            true
        ));
    }

    #[test]
    fn many_notes_are_read_in_parallel_and_sorted() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..50 {
            write(dir.path(), &format!("n/{i:02}.md"), "# x");
        }
        let v = index_vault("v", dir.path(), &["n/skip".to_owned()], false);
        assert_eq!(v.notes.len(), 50);
        assert!(v.notes.windows(2).all(|w| w[0].rel < w[1].rel));
        assert!(excluded("n/skip/x.md", &["n/skip/".to_owned()]));
        assert!(excluded(".trash/x.md", &[]));
        assert!(!excluded("notes/x.md", &["note".to_owned()]));
    }

    #[test]
    fn inline_tag_rules() {
        assert_eq!(inline_tags("a #x/y b#no #-ok"), ["x/y", "-ok"]);
        assert!(inline_tags("```\n#code\n```\n# Heading").is_empty());
    }
}
