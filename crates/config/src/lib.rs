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
pub mod types;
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
pub use validate::{check_keyword, validate_config};
pub use watch::{ConfigWatcher, ReloadEvent, watch};

/// The JSON schema of `scry.toml` (draft 2020-12), used by editors and the settings window.
pub fn json_schema() -> serde_json::Value {
    let schema = schemars::schema_for!(model::Config);
    schema.to_value()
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
