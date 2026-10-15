//! Settings of the local sources: web search, files, applications, Obsidian.

use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A web search shortcut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WebEngine {
    /// Keyword that searches with this engine ("g", "ddg").
    pub keyword: String,
    /// Display name ("Google").
    pub name: String,
    /// Address with `{query}` where the search text goes, e.g.
    /// "https://duckduckgo.com/?q={query}".
    pub url: String,
    /// Also offer this engine in searches without a keyword (as a last result).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub global: bool,
}

fn engine(keyword: &str, name: &str, url: &str) -> WebEngine {
    WebEngine {
        keyword: keyword.to_owned(),
        name: name.to_owned(),
        url: url.to_owned(),
        global: false,
    }
}

/// The engines used when `[web]` lists none.
pub fn default_engines() -> Vec<WebEngine> {
    vec![
        engine("g", "Google", "https://www.google.com/search?q={query}"),
        engine("ddg", "DuckDuckGo", "https://duckduckgo.com/?q={query}"),
        engine(
            "gh",
            "GitHub",
            "https://github.com/search?q={query}&type=repositories",
        ),
        engine(
            "yt",
            "YouTube",
            "https://www.youtube.com/results?search_query={query}",
        ),
        engine(
            "wiki",
            "Wikipedia",
            "https://de.wikipedia.org/w/index.php?search={query}",
        ),
        engine(
            "maps",
            "Google Maps",
            "https://www.google.com/maps/search/{query}",
        ),
    ]
}

/// Web search shortcuts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Web {
    /// The engines; this list replaces the built-in one (Google, DuckDuckGo, GitHub, YouTube,
    /// Wikipedia, Google Maps).
    pub engines: Vec<WebEngine>,
}

impl Default for Web {
    fn default() -> Self {
        Self {
            engines: default_engines(),
        }
    }
}

/// File search through Everything (voidtools).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Files {
    /// Path of Everything.exe, to start it when it is not running; found automatically when
    /// unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-path" = "program"))]
    pub everything: Option<PathBuf>,
    /// Name of the Everything instance (its `-instance` option); unset: the default instance, and
    /// Everything 1.5's "1.5a".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    /// Folders whose files are left out (prefix match, e.g. "C:\\Windows").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("x-path" = "folder"))]
    pub exclude: Vec<String>,
    /// Show the beginning of small text files in the preview.
    pub preview_text: bool,
}

impl Default for Files {
    fn default() -> Self {
        Self {
            everything: None,
            instance: None,
            exclude: Vec::new(),
            preview_text: true,
        }
    }
}

/// Installed applications.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Apps {
    /// Additional folders with shortcuts (`.lnk`) or programs to offer as applications.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("x-path" = "folder"))]
    pub extra_folders: Vec<PathBuf>,
    /// Applications whose name contains one of these texts are left out (e.g. "Uninstall").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
}

/// An Obsidian vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ObsidianVault {
    /// Folder of the vault.
    #[schemars(extend("x-path" = "folder"))]
    pub path: PathBuf,
    /// Vault name as Obsidian knows it; the folder name when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Obsidian notes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Obsidian {
    /// Find the vaults Obsidian knows (from its settings in %APPDATA%\obsidian).
    pub auto_detect: bool,
    /// Additional vaults.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vaults: Vec<ObsidianVault>,
    /// Search the text of notes, not only titles, aliases and tags.
    pub full_text: bool,
    /// Folders inside a vault that are left out (".trash" and ".obsidian" always are).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("x-path" = "relative"))]
    pub exclude_folders: Vec<String>,
}

impl Default for Obsidian {
    fn default() -> Self {
        Self {
            auto_detect: true,
            vaults: Vec::new(),
            full_text: true,
            exclude_folders: Vec::new(),
        }
    }
}

/// Checks a web search address: http(s) and a `{query}` placeholder.
pub fn check_engine_url(url: &str) -> Result<(), String> {
    if !url.contains("{query}") {
        return Err("the address needs a {query} placeholder".to_owned());
    }
    let sample = url.replace("{query}", "test");
    match url::Url::parse(&sample) {
        Ok(u) if matches!(u.scheme(), "http" | "https") => Ok(()),
        Ok(_) => Err("only http:// and https:// addresses are supported".to_owned()),
        Err(e) => Err(format!("not a valid address: {e}")),
    }
}
