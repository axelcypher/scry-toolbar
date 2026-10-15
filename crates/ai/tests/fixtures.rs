//! The parsers against recorded (and sanitised) output of both programs.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use scry_ai::parse::{ClaudeParser, CodexParser, Failure, Parsed, StreamParser};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

fn parse(parser: &mut dyn StreamParser, name: &str) -> Vec<Parsed> {
    fixture(name).lines().flat_map(|l| parser.line(l)).collect()
}

fn text(events: &[Parsed]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            Parsed::Delta(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn claude_streams_text_and_reports_its_session() {
    let events = parse(&mut ClaudeParser::new(), "claude-answer.jsonl");
    let deltas: Vec<&Parsed> = events
        .iter()
        .filter(|e| matches!(e, Parsed::Delta(_)))
        .collect();
    // Two chunks; the complete `assistant` copy of the streamed message is not used again.
    assert_eq!(
        deltas,
        [&Parsed::Delta("O".into()), &Parsed::Delta("K".into())]
    );
    assert_eq!(
        events.first(),
        Some(&Parsed::Session(
            "11111111-2222-4333-8444-555555555555".into()
        ))
    );
    assert_eq!(
        events.last(),
        Some(&Parsed::Done {
            text: Some("OK".into())
        })
    );
    // The rate limit event says "allowed": no warning.
    assert!(!events.iter().any(|e| matches!(e, Parsed::Warning { .. })));
}

#[test]
fn claude_separates_messages_around_tool_use() {
    let events = parse(&mut ClaudeParser::new(), "claude-tools.jsonl");
    assert_eq!(
        text(&events),
        "Let me look that up.\n\n**Rust 2024** is the newest edition."
    );
    assert!(matches!(events.last(), Some(Parsed::Done { .. })));
}

#[test]
fn claude_reports_a_missing_login_and_the_usage_limit() {
    let events = parse(&mut ClaudeParser::new(), "claude-not-logged-in.jsonl");
    assert!(
        matches!(
            events.last(),
            Some(Parsed::Failed { kind: Failure::NotLoggedIn, message }) if message.contains("/login")
        ),
        "{events:?}"
    );
    let events = parse(&mut ClaudeParser::new(), "claude-rate-limited.jsonl");
    assert!(
        matches!(
            events.last(),
            Some(Parsed::Failed {
                kind: Failure::RateLimited,
                ..
            })
        ),
        "{events:?}"
    );
}

#[test]
fn claude_ignores_garbage_and_unknown_events() {
    let events = parse(&mut ClaudeParser::new(), "claude-garbage.jsonl");
    assert_eq!(text(&events), "Still fine.");
    assert!(matches!(events.last(), Some(Parsed::Done { .. })));
}

#[test]
fn codex_messages_warnings_and_thread() {
    let events = parse(&mut CodexParser::new(), "codex-answer.jsonl");
    assert_eq!(
        events[0],
        Parsed::Session("aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee".into())
    );
    // Configuration notes arrive as `error` items: warnings, not failures. The two in this
    // recording name the user's `config.toml`; with `--ignore-user-config` Codex does not load
    // that file (checked with codex-cli 0.160.1: `--strict-config` then no longer rejects an
    // unknown key in it), so they come from a run without the option. Either way such an item
    // is only shown under the answer.
    let warnings = events
        .iter()
        .filter(|e| matches!(e, Parsed::Warning { text, .. } if text.contains("config.toml")))
        .count();
    assert_eq!(warnings, 2);
    assert_eq!(text(&events), "OK");
    assert_eq!(events.last(), Some(&Parsed::Done { text: None }));

    // Recorded from a run with a shell: with file access the commands are skipped, without it
    // the first command fails the question.
    let events = parse(
        &mut CodexParser::with_file_access(true),
        "codex-two-messages.jsonl",
    );
    assert_eq!(text(&events), "First part.\n\nSecond part with `code`.");
    let events = parse(&mut CodexParser::new(), "codex-two-messages.jsonl");
    assert!(events.iter().any(|e| matches!(
        e,
        Parsed::Failed {
            kind: Failure::ToolUsed,
            ..
        }
    )));
}

#[test]
fn codex_failures() {
    let events = parse(&mut CodexParser::new(), "codex-failed.jsonl");
    assert!(events.contains(&Parsed::Error("Reconnecting... 1/5".into())));
    assert!(
        matches!(
            events.last(),
            Some(Parsed::Failed {
                kind: Failure::NotLoggedIn,
                ..
            })
        ),
        "{events:?}"
    );
}

/// Every model a fixture mentions is the placeholder `model-x`.
fn models_are_placeholders(v: &serde_json::Value, file: &str) {
    match v {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                if k == "model" || k == "canonicalModel" {
                    let m = v.as_str().unwrap_or_default();
                    assert!(m == "model-x" || m == "<synthetic>", "{file}: {m}");
                }
                if k == "modelUsage" {
                    for name in v.as_object().unwrap().keys() {
                        assert_eq!(name, "model-x", "{file}");
                    }
                }
                models_are_placeholders(v, file);
            }
        }
        serde_json::Value::Array(items) => {
            for v in items {
                models_are_placeholders(v, file);
            }
        }
        _ => {}
    }
}

#[test]
fn fixtures_name_no_models_users_or_real_paths() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let raw = std::fs::read_to_string(&path).unwrap();
        let file = path.display().to_string();
        for line in raw.lines() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                models_are_placeholders(&v, &file);
            }
        }
        let text = raw.to_lowercase();
        for line in text.lines() {
            if let Some(i) = line.find("c:\\\\users\\\\") {
                assert!(
                    line[i..].starts_with("c:\\\\users\\\\me\\\\"),
                    "{}: {line}",
                    path.display()
                );
            }
        }
    }
}
