//! The AI commands are granted to exactly the window that needs them: the launcher asks,
//! follows up, cancels, copies and opens a terminal for its own conversations; only the settings
//! window may look for the programs (`ai_check`, which starts them with `--version`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::Path;

fn granted(window: &str) -> BTreeSet<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text =
        std::fs::read_to_string(dir.join("capabilities").join(format!("{window}.json"))).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["windows"], serde_json::json!([window]));
    v["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p.as_str()?.strip_prefix("allow-"))
        .map(|p| p.replace('-', "_"))
        .collect()
}

const LAUNCHER_AI: &[&str] = &[
    "ai_ask",
    "ai_follow_up",
    "ai_cancel",
    "ai_conversation",
    "ai_copy",
    "ai_open_terminal",
];

#[test]
fn the_launcher_asks_and_the_settings_window_checks() {
    let launcher = granted("launcher");
    let settings = granted("settings");
    for c in LAUNCHER_AI {
        assert!(launcher.contains(*c), "the launcher needs {c}");
        assert!(
            !settings.contains(*c),
            "the settings window may not call {c}"
        );
    }
    assert!(settings.contains("ai_check"));
    assert!(
        !launcher.contains("ai_check"),
        "the launcher may not call ai_check"
    );
}

#[test]
fn every_ai_command_is_declared_and_handled() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let build = std::fs::read_to_string(dir.join("build.rs")).unwrap();
    let lib = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    for c in LAUNCHER_AI.iter().chain(&["ai_check"]) {
        assert!(build.contains(&format!("\"{c}\"")), "build.rs lacks {c}");
        assert!(
            lib.contains(&format!("commands::{c},")),
            "generate_handler! lacks {c}"
        );
    }
}

#[test]
fn answers_are_sent_to_the_launcher_only() {
    let lib =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs")).unwrap();
    assert!(lib.contains("emit_to(app, launcher::LABEL, \"ai-event\""));
    assert_eq!(lib.matches("\"ai-event\"").count(), 1);
}
