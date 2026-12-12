//! The configuration model (`scry.toml`).
//!
//! Every section has defaults, so an empty file is a valid configuration. Field documentation
//! is the source of the JSON schema and of the help texts in the settings window.

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ai::Ai;
use crate::duration::Dur;
use crate::hotkey::Hotkey;
use crate::integrations::Integrations;
use crate::local::{Apps, Files, Obsidian, Web};
use crate::secret_ref::SecretRef;
use crate::types::{Color, HttpUrl, Tls};
use crate::update::Update;

/// Current version of the configuration format.
pub const CONFIG_VERSION: u32 = 1;

/// The complete configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Version of the configuration format. Written by Scry; leave it unchanged.
    #[serde(default = "version")]
    pub version: u32,
    #[serde(default)]
    pub general: General,
    #[serde(default)]
    pub appearance: Appearance,
    #[serde(default)]
    pub search: Search,
    #[serde(default)]
    pub actions: Actions,
    /// HashiCorp Vault as an optional secret source for `vault:` references.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault: Option<Vault>,
    /// Web search shortcuts.
    #[serde(default)]
    pub web: Web,
    /// File search (Everything).
    #[serde(default)]
    pub files: Files,
    /// Installed applications.
    #[serde(default)]
    pub apps: Apps,
    /// Obsidian notes.
    #[serde(default)]
    pub obsidian: Obsidian,
    /// Claude Code and Codex through their command line programs.
    #[serde(default)]
    pub ai: Ai,
    /// Per-provider overrides, keyed by provider id (e.g. `files`, `apps`, `calc`).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub providers: IndexMap<String, ProviderSettings>,
    /// Connections to homelab systems.
    #[serde(default)]
    pub integrations: Integrations,
    /// Automatic updates.
    #[serde(default)]
    pub update: Update,
}

fn version() -> u32 {
    CONFIG_VERSION
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            general: General::default(),
            appearance: Appearance::default(),
            search: Search::default(),
            actions: Actions::default(),
            vault: None,
            web: Web::default(),
            files: Files::default(),
            apps: Apps::default(),
            obsidian: Obsidian::default(),
            ai: Ai::default(),
            providers: IndexMap::new(),
            integrations: Integrations::default(),
            update: Update::default(),
        }
    }
}

/// Language of the user interface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    /// Follow the Windows display language (German or English).
    #[default]
    System,
    De,
    En,
}

/// Monitor on which the launcher opens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WindowPosition {
    /// The monitor under the mouse cursor.
    #[default]
    CursorMonitor,
    /// The monitor of the focused window.
    FocusedMonitor,
    /// The primary monitor.
    Primary,
}

/// Behaviour of the hotkey while a fullscreen application (game, video) is in front.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FullscreenPolicy {
    /// Ignore the hotkey, so games are never interrupted.
    #[default]
    Ignore,
    /// Open the launcher on a monitor without a fullscreen application, if there is one.
    OtherMonitor,
    /// Open the launcher anyway.
    Show,
}

/// General behaviour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct General {
    pub language: Language,
    /// Global hotkey that opens and closes the launcher.
    pub hotkey: Hotkey,
    /// Start Scry when signing in to Windows.
    pub autostart: bool,
    /// Hide the launcher when it loses the focus.
    pub hide_on_blur: bool,
    pub position: WindowPosition,
    pub fullscreen: FullscreenPolicy,
    /// Log filter, e.g. "info" or "scry_core=debug,info". `SCRY_LOG` overrides it.
    pub log_level: String,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Language::System,
            hotkey: Hotkey::default(),
            autostart: true,
            hide_on_blur: true,
            position: WindowPosition::CursorMonitor,
            fullscreen: FullscreenPolicy::Ignore,
            log_level: "info".to_owned(),
        }
    }
}

/// Colour scheme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    /// Follow the Windows app mode.
    #[default]
    System,
    Dark,
    Light,
}

/// Material behind the launcher window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Backdrop {
    /// Opaque background.
    None,
    /// Windows 11 Mica (falls back to acrylic, then opaque).
    #[default]
    Mica,
    /// Acrylic blur with noise.
    Acrylic,
    /// Plain blur.
    Blur,
}

/// Look of the launcher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Appearance {
    pub theme: Theme,
    /// Accent colour; `None` uses the monochrome default (white, near-black in the light theme).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<Color>,
    pub backdrop: Backdrop,
    /// Width of the launcher in logical pixels (480–1600).
    #[schemars(range(min = 480, max = 1600))]
    pub width: u32,
    /// Number of result rows visible without scrolling (3–20).
    #[schemars(range(min = 3, max = 20))]
    pub visible_results: u8,
    /// Scale of all text (0.8–1.5).
    #[schemars(range(min = 0.8, max = 1.5))]
    pub font_scale: f32,
    /// Short transitions inside the windows (selection, action panel, spinner). Windows'
    /// "animation effects" setting is respected as well.
    pub animations: bool,
    /// Show a line with the homelab health summary under the search box.
    pub status_line: bool,
    /// Show a preview panel for the selected result when the window is wide enough.
    pub preview: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            accent: None,
            backdrop: Backdrop::Mica,
            width: 760,
            visible_results: 8,
            font_scale: 1.0,
            animations: true,
            status_line: true,
            preview: true,
        }
    }
}

/// Search behaviour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Search {
    /// Time a provider has to answer before its results are dropped (100ms–30s).
    #[schemars(extend("x-range" = ["100ms", "30s"]))]
    pub timeout: Dur,
    /// Pause after the last keystroke before remote providers are queried (0–1s). Local
    /// providers answer on every keystroke.
    #[schemars(extend("x-range" = ["0ms", "1s"]))]
    pub remote_debounce: Dur,
    /// Maximum number of results kept for one query (10–500).
    #[schemars(range(min = 10, max = 500))]
    pub max_results: u16,
    /// Rank results by how often and how recently they were chosen.
    pub frecency: bool,
    /// Age at which a past choice counts half (1d–365d).
    #[schemars(extend("x-range" = ["1d", "365d"]))]
    pub frecency_half_life: Dur,
    /// Show recently used results while the search box is empty.
    pub recent: bool,
    /// Shortcut of the web search used when nothing matches (see the web search provider);
    /// empty disables the fallback.
    #[schemars(extend("x-empty-disables" = true))]
    pub fallback: String,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            timeout: Dur::millis(1500),
            remote_debounce: Dur::millis(120),
            max_results: 100,
            frecency: true,
            frecency_half_life: Dur::secs(14 * 86_400),
            recent: true,
            fallback: "g".to_owned(),
        }
    }
}

/// Which actions ask for confirmation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ConfirmPolicy {
    /// Only dangerous actions (stop, reboot, delete).
    #[default]
    Dangerous,
    /// Every action that changes something (start, deploy, toggle) and dangerous ones.
    Changes,
    /// Never ask. Not recommended.
    Never,
}

/// Action execution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Actions {
    pub confirm: ConfirmPolicy,
    /// Record every action that changes a remote system in the audit log.
    pub audit_log: bool,
    /// How long audit entries are kept (1d–3650d).
    #[schemars(extend("x-range" = ["1d", "3650d"]))]
    pub audit_retention: Dur,
}

impl Default for Actions {
    fn default() -> Self {
        Self {
            confirm: ConfirmPolicy::Dangerous,
            audit_log: true,
            audit_retention: Dur::secs(90 * 86_400),
        }
    }
}

/// How Scry signs in to Vault.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum VaultAuthMethod {
    /// A Vault token (field `token`).
    #[default]
    Token,
    /// AppRole (fields `role_id` and `secret_id`).
    Approle,
}

/// Connection to HashiCorp Vault.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Vault {
    /// Address of Vault, e.g. "https://vault.example.internal".
    pub url: HttpUrl,
    #[serde(default)]
    pub auth: VaultAuthMethod,
    /// Token for `auth = "token"`. Must not be a `vault:` reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<SecretRef>,
    /// Role id for `auth = "approle"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_id: Option<String>,
    /// Secret id for `auth = "approle"`. Must not be a `vault:` reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_id: Option<SecretRef>,
    /// Mount path of the AppRole auth method.
    #[serde(default = "approle_mount")]
    pub approle_mount: String,
    /// Vault Enterprise namespace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    /// How long resolved secrets are kept in memory (0s–24h).
    #[serde(default = "vault_cache_ttl")]
    #[schemars(extend("x-range" = ["0s", "24h"]))]
    pub cache_ttl: Dur,
    /// Request timeout (1s–60s).
    #[serde(default = "vault_timeout")]
    #[schemars(extend("x-range" = ["1s", "60s"]))]
    pub timeout: Dur,
    #[serde(default, skip_serializing_if = "is_default_tls")]
    pub tls: Tls,
}

fn approle_mount() -> String {
    "approle".to_owned()
}

fn vault_cache_ttl() -> Dur {
    Dur::secs(600)
}

fn vault_timeout() -> Dur {
    Dur::secs(10)
}

pub(crate) fn is_default_tls(tls: &Tls) -> bool {
    *tls == Tls::default()
}

/// Overrides for one provider.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProviderSettings {
    /// Switch the provider off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Keyword that limits a search to this provider, e.g. "f" for files ("f report").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
    /// Take part in searches without a keyword.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global: Option<bool>,
    /// Ranking weight (0.1–3.0); 1.0 is neutral.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.1, max = 3.0))]
    pub weight: Option<f32>,
    /// Maximum number of results of this provider per query (1–200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 200))]
    pub max_results: Option<u16>,
    /// "read-only" hides and refuses every action that changes something, whatever the
    /// provider itself declares. "full" cannot lift a read-only mode set elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<crate::integrations::AccessMode>,
}
