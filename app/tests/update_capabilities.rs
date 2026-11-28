//! The update commands are granted to the settings window only, and each is declared and
//! handled.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

const UPDATE_COMMANDS: &[&str] = &[
    "update_status",
    "update_check",
    "update_install",
    "update_open_page",
];

fn permissions(window: &str) -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text =
        std::fs::read_to_string(dir.join("capabilities").join(format!("{window}.json"))).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p.as_str().map(str::to_owned))
        .collect()
}

#[test]
fn only_the_settings_window_may_update() {
    let settings = permissions("settings");
    let launcher = permissions("launcher");
    for c in UPDATE_COMMANDS {
        let permission = format!("allow-{}", c.replace('_', "-"));
        assert!(
            settings.contains(&permission),
            "settings lacks {permission}"
        );
        assert!(!launcher.contains(&permission), "the launcher may not {c}");
    }
}

#[test]
fn every_update_command_is_declared_and_handled() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let build = std::fs::read_to_string(dir.join("build.rs")).unwrap();
    let lib = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    for c in UPDATE_COMMANDS {
        assert!(build.contains(&format!("\"{c}\"")), "build.rs lacks {c}");
        assert!(
            lib.contains(&format!("updates::{c},")),
            "generate_handler! lacks {c}"
        );
    }
}

/// The MSI's upgrade code is written down: it must stay the one Tauri derived for the releases
/// already installed, and the updater finds the installed copy by it.
#[test]
fn the_upgrade_code_is_fixed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("tauri.conf.json")).unwrap())
            .unwrap();
    let code = conf["bundle"]["windows"]["wix"]["upgradeCode"]
        .as_str()
        .unwrap();
    assert_eq!(code, "163883bd-13d3-50ac-8f41-0e76e7cb6c9c");
    let source = std::fs::read_to_string(dir.join("../crates/update/src/win.rs")).unwrap();
    assert!(source.contains(&format!("\"{{{}}}\"", code.to_uppercase())));
}
