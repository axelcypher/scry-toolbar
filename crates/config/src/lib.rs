//! Configuration of Scry: the model behind `scry.toml`, tolerant loading with readable
//! diagnostics, semantic validation, the JSON schema and live reload.
//!
//! ```
//! let loaded = scry_config::load_str("[general]\nhotkey = \"Ctrl+Space\"\n");
//! assert!(loaded.diagnostics.is_empty());
//! assert_eq!(loaded.config.general.hotkey.to_string(), "Ctrl+Space");
//! ```

pub mod ai;
pub mod duration;
pub mod edit;
pub mod hotkey;
pub mod integrations;
pub mod load;
pub mod local;
pub mod model;
pub mod secret_ref;
pub mod standard;
pub mod types;
pub mod update;
pub mod validate;
pub mod watch;

pub use ai::{Ai, AiTool, AiToolKind, check_model};
pub use duration::Dur;
pub use edit::{EditError, EditOp, PathSegment};
pub use hotkey::{Hotkey, Key, Modifiers};
pub use integrations::{AccessMode, CommonFields, EntryCheck, Integration, Integrations, Validate};
pub use load::{Diagnostic, EntryPositions, Loaded, ReadError, Severity, load_file, load_str};
pub use local::{Apps, Files, Obsidian, ObsidianVault, Web, WebEngine};
pub use model::*;
pub use secret_ref::{SecretRef, SecretRefError};
pub use types::{Color, HttpUrl, Tls};
pub use update::{Update, UpdateChannel};
pub use validate::{check_keyword, validate_config};
pub use watch::{ConfigWatcher, ReloadEvent, watch};

/// The JSON schema of `scry.toml` (draft 2020-12), used by editors and the settings window.
/// The standard paths of the credential fields (`x-standard`) come from
/// [`standard::DEFAULTS`], the one place they are written.
pub fn json_schema() -> serde_json::Value {
    let mut schema = schemars::schema_for!(model::Config).to_value();
    standard::extend_schema(&mut schema);
    schema
}

/// A full path in the platform's form, for tests: `tools\x.cmd` becomes `C:\tools\x.cmd` on
/// Windows and `/tools/x.cmd` elsewhere, so the same path checks run on every platform.
#[cfg(test)]
pub(crate) fn test_abs(rest: &str) -> String {
    if cfg!(windows) {
        format!("C:\\{rest}")
    } else {
        format!("/{}", rest.replace('\\', "/"))
    }
}

#[cfg(test)]
mod schema_tests {
    use std::path::PathBuf;

    fn schema_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schema/scry.schema.json")
    }

    /// The checked-in schema matches the model. Regenerate with `SCRY_BLESS=1`.
    #[test]
    fn schema_is_up_to_date() {
        let mut text = serde_json::to_string_pretty(&super::json_schema()).unwrap();
        text.push('\n');
        let path = schema_path();
        if std::env::var_os("SCRY_BLESS").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
            return;
        }
        let current = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert!(
            current == text,
            "schema/scry.schema.json is outdated; run SCRY_BLESS=1 cargo test -p scry-config"
        );
    }

    /// The range a duration field names in the schema (`x-range`, shown by the settings window)
    /// is the one the loader accepts: both ends load without a warning, a millisecond beyond
    /// either end with one.
    #[test]
    fn duration_ranges_in_the_schema_match_the_checks() {
        use crate::duration::Dur;
        let schema = super::json_schema();
        let schema = serde_json::to_value(&schema).unwrap();
        let defs = &schema["$defs"];
        let target = |node: &serde_json::Value| -> Option<String> {
            let r = node["$ref"]
                .as_str()
                .or_else(|| node["anyOf"][0]["$ref"].as_str())?;
            Some(r.trim_start_matches("#/$defs/").to_owned())
        };
        let warns = |toml: &str| -> bool {
            let l = super::load_str(toml);
            assert!(
                l.diagnostics.iter().all(|d| d.code == Some("out-of-range")
                    || d.code == Some("poll-interval-range")
                    || d.code == Some("entry-timeout-range")),
                "{toml}: {:#?}",
                l.diagnostics
            );
            !l.diagnostics.is_empty()
        };
        let ms = |s: &str| -> u128 { s.parse::<Dur>().unwrap().get().as_millis() };
        let mut checked = Vec::new();
        let mut check = |table: &str, extra: &str, key: &str, range: &serde_json::Value| {
            let lo = range[0].as_str().unwrap();
            let hi = range[1].as_str().unwrap();
            let doc = |v: &str| {
                format!(
                    "{table}
{extra}{key} = \"{v}\"
"
                )
            };
            assert!(!warns(&doc(lo)), "{table} {key} = {lo}");
            assert!(!warns(&doc(hi)), "{table} {key} = {hi}");
            assert!(
                warns(&doc(&format!("{}ms", ms(hi) + 1))),
                "{table} {key} above {hi}"
            );
            if ms(lo) > 0 {
                assert!(
                    warns(&doc(&format!("{}ms", ms(lo) - 1))),
                    "{table} {key} below {lo}"
                );
            }
            checked.push(format!("{table}.{key}"));
        };
        for (section, node) in schema["properties"].as_object().unwrap() {
            let Some(def) = target(node) else { continue };
            let extra = if section == "vault" {
                "url = \"https://vault.example.internal\"
token = \"env:SCRY_VAULT_TOKEN\"
"
            } else {
                ""
            };
            for (key, prop) in defs[&def]["properties"].as_object().unwrap() {
                if let Some(range) = prop.get("x-range") {
                    check(&format!("[{section}]"), extra, key, range);
                }
            }
        }
        // The fields every integration shares, here on a web application.
        let common = &defs["ServiceConfig"]["properties"];
        for key in ["poll_interval", "timeout"] {
            check(
                "[[integrations.services]]",
                "name = \"photos\"
url = \"https://photos.example.internal\"
",
                key,
                &common[key]["x-range"],
            );
        }
        assert_eq!(checked.len(), 9, "{checked:?}");
    }

    /// The example in the repository loads without any diagnostic.
    #[test]
    fn example_config_is_valid() {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/scry.example.toml");
        let loaded = super::load_file(&path).unwrap();
        assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
        assert_eq!(loaded.config.integrations.services.len(), 3);
        assert!(loaded.config.vault.is_some());
    }

    #[test]
    fn default_config_round_trips_through_toml() {
        let c = super::Config::default();
        let text = toml::to_string(&c).unwrap();
        let l = super::load_str(&text);
        assert!(l.diagnostics.is_empty(), "{:?}", l.diagnostics);
        assert_eq!(l.config, c);
    }
}
