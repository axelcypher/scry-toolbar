//! The repository's text files are UTF-8 without mojibake: no text that was decoded as cp1252
//! and encoded as UTF-8 again (an "ä" turned into U+00C3 U+00A4, an ellipsis into U+00E2 U+20AC
//! U+00A6), no byte order mark, no replacement character. User-facing texts live in these files,
//! so one bad editing step would show up in the windows.
//!
//! The review reports in `docs/reviews/` are kept unchanged and may quote such text.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

const TEXT_EXTENSIONS: &[&str] = &[
    "rs", "ts", "js", "svelte", "html", "css", "md", "toml", "json", "yml", "yaml", "txt",
];
const SKIPPED_DIRS: &[&str] = &["target", "node_modules", "dist", "gen", ".git"];

/// What cp1252 shows for the bytes 0x80–0x9F (the bytes 0xA0–0xBF show as U+00A0–U+00BF).
const CP1252_CONTINUATIONS: &str = "€‚ƒ„…†‡ˆ‰Š‹ŒŽ‘’“”•–—˜™š›œžŸ";

/// Sequences that only occur when UTF-8 text was decoded as cp1252 (or Latin-1) and encoded again:
/// the lead byte of a two- or three-byte sequence turned into U+00C2, U+00C3 or U+00E2, followed
/// by a character that stands for a continuation byte. Also a byte order mark, a replacement
/// character and C1 control characters.
fn mojibake(line: &str) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    for pair in chars.windows(2) {
        let (lead, next) = (pair[0], pair[1]);
        let continuation =
            matches!(next, '\u{80}'..='\u{bf}') || CP1252_CONTINUATIONS.contains(next);
        if matches!(lead, '\u{c2}' | '\u{c3}' | '\u{e2}') && continuation {
            return Some(format!("{lead}{next}"));
        }
    }
    line.chars()
        .find(|c| matches!(c, '\u{feff}' | '\u{fffd}' | '\u{80}'..='\u{9f}'))
        .map(|c| format!("U+{:04X}", u32::from(c)))
}

fn text_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().unwrap().is_dir() {
            if !SKIPPED_DIRS.contains(&name.as_str()) {
                text_files(&path, out);
            }
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| TEXT_EXTENSIONS.contains(&e))
        {
            out.push(path);
        }
    }
}

#[test]
fn the_detector_finds_double_encoded_text() {
    assert_eq!(
        mojibake("name = \"a\", \u{e2}\u{20ac}\u{a6}"),
        Some("\u{e2}\u{20ac}".to_owned())
    );
    assert_eq!(
        mojibake("Gr\u{c3}\u{bc}\u{c3}\u{9f}e"),
        Some("\u{c3}\u{bc}".to_owned())
    );
    assert_eq!(mojibake("\u{feff}version = 1"), Some("U+FEFF".to_owned()));
    for fine in [
        "Grüße, „Zitat“ – …",
        "Ärger, Öl, Übung",
        "Scry – Einstellungen",
        "€ 5",
    ] {
        assert_eq!(mojibake(fine), None, "{fine}");
    }
}

#[test]
fn text_files_have_no_mojibake() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let reviews = repo.join("docs").join("reviews");
    let mut files = Vec::new();
    text_files(&repo, &mut files);
    assert!(files.len() > 50, "found only {} files", files.len());
    let mut found = Vec::new();
    for file in files.iter().filter(|f| !f.starts_with(&reviews)) {
        let bytes = std::fs::read(file).unwrap();
        let Ok(text) = String::from_utf8(bytes) else {
            found.push(format!("{}: not UTF-8", file.display()));
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            if let Some(what) = mojibake(line) {
                found.push(format!("{}:{}: {what}", file.display(), i + 1));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}
