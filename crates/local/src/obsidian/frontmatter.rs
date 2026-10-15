//! The parts of YAML frontmatter Scry needs: `aliases`, `tags`, `title`.
//!
//! A full YAML parser is not needed: Obsidian writes these keys as `key: value`,
//! `key: [a, b]` or a block list (`key:` followed by `- a` lines). Anything else is ignored.

/// Frontmatter values of a note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frontmatter {
    pub title: Option<String>,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
}

/// Splits a note into frontmatter and body. Returns the parsed frontmatter and the body text.
pub fn parse_frontmatter(text: &str) -> (Frontmatter, &str) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = text
        .strip_prefix("---")
        .filter(|r| r.starts_with('\n') || r.starts_with("\r\n"))
    else {
        return (Frontmatter::default(), text);
    };
    // The closing line is "---" (or "...") on its own.
    let mut offset = 0;
    let mut end = None;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end();
        if offset > 0 && (trimmed == "---" || trimmed == "...") {
            end = Some((offset, offset + line.len()));
            break;
        }
        offset += line.len();
    }
    let Some((yaml_end, body_start)) = end else {
        return (Frontmatter::default(), text);
    };
    let yaml = &rest[..yaml_end];
    let body = &rest[body_start..];
    (parse_yaml(yaml), body)
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .or_else(|| s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
        .unwrap_or(s)
        .trim()
        .to_owned()
}

/// A list written on the key's line: `[a, b]`, or a plain value. A plain value is one entry for
/// aliases (`aliases: Mein Projekt`, as YAML and Obsidian read it); tags are also split at commas
/// and spaces, since tags cannot contain spaces and `tags: a b` is common.
fn inline_list(value: &str, split_plain: bool) -> Vec<String> {
    let v = value.trim();
    let inner = v.strip_prefix('[').and_then(|x| x.strip_suffix(']'));
    match inner {
        Some(items) => items
            .split(',')
            .map(unquote)
            .filter(|s| !s.is_empty())
            .collect(),
        None if v.is_empty() => Vec::new(),
        None if split_plain => v
            .split([',', ' '])
            .map(unquote)
            .filter(|s| !s.is_empty())
            .collect(),
        None => vec![unquote(v)],
    }
}

fn parse_yaml(yaml: &str) -> Frontmatter {
    let mut fm = Frontmatter::default();
    let mut current: Option<&str> = None;
    for line in yaml.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if indented || line.starts_with('-') {
            if let (Some(key), Some(item)) = (current, line.trim().strip_prefix('-')) {
                let item = unquote(item);
                if !item.is_empty() {
                    match key {
                        "aliases" | "alias" => fm.aliases.push(item),
                        "tags" | "tag" => fm.tags.push(item),
                        _ => {}
                    }
                }
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            current = None;
            continue;
        };
        let key = key.trim().to_lowercase();
        current = match key.as_str() {
            "aliases" | "alias" => {
                fm.aliases.extend(inline_list(value, false));
                Some("aliases")
            }
            "tags" | "tag" => {
                fm.tags.extend(inline_list(value, true));
                Some("tags")
            }
            "title" => {
                let t = unquote(value);
                if !t.is_empty() {
                    fm.title = Some(t);
                }
                None
            }
            _ => None,
        };
    }
    for tag in &mut fm.tags {
        *tag = tag.trim_start_matches('#').to_owned();
    }
    fm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_alias_is_one_alias_but_plain_tags_are_split() {
        let (fm, _) = parse_frontmatter("---\naliases: Mein Projekt\ntags: a b, c\n---\n");
        assert_eq!(fm.aliases, ["Mein Projekt"]);
        assert_eq!(fm.tags, ["a", "b", "c"]);
        let (fm, _) = parse_frontmatter("---\naliases: \"Ein, Zwei\"\n---\n");
        assert_eq!(fm.aliases, ["Ein, Zwei"]);
    }

    #[test]
    fn inline_and_block_lists() {
        let text = "---\ntags:\n  - idee\n  - windows\naliases: [Launcher, \"Scry\"]\nstatus: idee\n---\n# Launcher\nbody";
        let (fm, body) = parse_frontmatter(text);
        assert_eq!(fm.tags, ["idee", "windows"]);
        assert_eq!(fm.aliases, ["Launcher", "Scry"]);
        assert_eq!(body, "# Launcher\nbody");
    }

    #[test]
    fn variants() {
        let (fm, _) = parse_frontmatter("---\ntags: a, #b c\ntitle: 'My Note'\nalias: x\n---\n");
        assert_eq!(fm.tags, ["a", "b", "c"]);
        assert_eq!(fm.title.as_deref(), Some("My Note"));
        assert_eq!(fm.aliases, ["x"]);
        let (fm, _) = parse_frontmatter("---\r\ntags: [x]\r\n---\r\nbody");
        assert_eq!(fm.tags, ["x"]);
    }

    #[test]
    fn no_or_unterminated_frontmatter() {
        let (fm, body) = parse_frontmatter("# Title\n---\nnot frontmatter");
        assert_eq!(fm, Frontmatter::default());
        assert_eq!(body, "# Title\n---\nnot frontmatter");
        let (fm, body) = parse_frontmatter("---\ntags: [x]\nno end");
        assert_eq!(fm, Frontmatter::default());
        assert!(body.starts_with("---"));
    }
}
