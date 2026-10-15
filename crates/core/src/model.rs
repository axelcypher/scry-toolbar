//! Results and the actions they offer.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Stable id of a result: `<provider id>:<native id>`, e.g. `proxmox.cluster:vm/100`.
pub type ItemId = String;

/// Icon of a result or action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "kebab-case")]
pub enum Icon {
    /// One of the icons shipped with the user interface (`server`, `container`, `light`, …).
    Builtin(String),
    /// The shell icon of a file or program.
    File(PathBuf),
    /// An image URL (only `https:` and `data:image/` are rendered).
    Url(String),
    /// A single character or emoji.
    Glyph(String),
}

/// Colour role of a badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    Neutral,
    Info,
    Ok,
    Warning,
    Error,
}

/// A small label next to the title ("running", "3 updates").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Badge {
    pub text: String,
    pub tone: Tone,
}

impl Badge {
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
        }
    }
}

/// Details shown in the preview panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "kebab-case")]
pub enum Preview {
    /// Key-value rows.
    Table(Vec<(String, String)>),
    /// Markdown text (rendered without raw HTML).
    Markdown(String),
    /// Plain text in a monospace font.
    Text(String),
    /// A local image file.
    Image(PathBuf),
}

/// How dangerous an action is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Risk {
    /// Opens or copies something; changes nothing.
    Safe,
    /// Changes something that is easy to undo (start a VM, toggle a light, deploy a stack).
    Change,
    /// Interrupts or destroys something (stop, reboot, delete).
    Dangerous,
}

/// What an action does. The engine runs the first four itself through the platform layer;
/// `Invoke` is handed back to the provider that created the item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ActionKind {
    /// Opens a URL, file or folder with its default program.
    Open { target: String },
    /// Starts a program.
    Launch {
        program: PathBuf,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        cwd: Option<PathBuf>,
        #[serde(default)]
        elevated: bool,
    },
    /// Copies text to the clipboard.
    Copy { text: String },
    /// Shows a file or folder in Explorer.
    Reveal { path: PathBuf },
    /// Replaces the launcher's query (drill-down, e.g. "px vm-100 ").
    SetQuery { text: String },
    /// A provider-specific operation (`vm.start`, `stack.deploy`, …).
    Invoke {
        command: String,
        #[serde(default)]
        args: serde_json::Value,
    },
}

/// One action of a result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    /// Stable within the item (`open`, `copy-url`, `vm.stop`); the UI translates known ids.
    pub id: String,
    /// English label, used when the UI has no translation for the id.
    pub title: String,
    pub risk: Risk,
    pub kind: ActionKind,
    /// Optional shortcut shown in the action panel ("Ctrl+C").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
}

impl Action {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        risk: Risk,
        kind: ActionKind,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            risk,
            kind,
            shortcut: None,
            icon: None,
        }
    }

    pub fn open(target: impl Into<String>) -> Self {
        Self::new(
            "open",
            "Open",
            Risk::Safe,
            ActionKind::Open {
                target: target.into(),
            },
        )
    }

    pub fn copy(id: impl Into<String>, title: impl Into<String>, text: impl Into<String>) -> Self {
        Self::new(
            id,
            title,
            Risk::Safe,
            ActionKind::Copy { text: text.into() },
        )
        .with_shortcut("Ctrl+C")
    }

    pub fn invoke(
        id: impl Into<String>,
        title: impl Into<String>,
        risk: Risk,
        args: serde_json::Value,
    ) -> Self {
        let id = id.into();
        Self::new(
            id.clone(),
            title,
            risk,
            ActionKind::Invoke { command: id, args },
        )
    }

    pub fn with_shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn with_icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// A search result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Unique per provider; the engine prefixes it with the provider id.
    pub id: ItemId,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub badges: Vec<Badge>,
    /// Additional terms the query is matched against (aliases, IP addresses, tags).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    /// The first action is the default (Enter).
    pub actions: Vec<Action>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<Preview>,
    /// Relevance decided by the provider itself (0–1), for results that match by other means
    /// than their title (file content, calculator). `None` uses fuzzy matching, which also
    /// drops results that do not match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relevance: Option<f32>,
}

impl Item {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            icon: None,
            badges: Vec::new(),
            keywords: Vec::new(),
            actions: Vec::new(),
            preview: None,
            relevance: None,
        }
    }

    pub fn subtitle(mut self, s: impl Into<String>) -> Self {
        self.subtitle = Some(s.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn badge(mut self, badge: Badge) -> Self {
        self.badges.push(badge);
        self
    }

    pub fn keyword(mut self, k: impl Into<String>) -> Self {
        self.keywords.push(k.into());
        self
    }

    pub fn action(mut self, a: Action) -> Self {
        self.actions.push(a);
        self
    }

    pub fn preview(mut self, p: Preview) -> Self {
        self.preview = Some(p);
        self
    }

    pub fn relevance(mut self, r: f32) -> Self {
        self.relevance = Some(if r.is_finite() {
            r.clamp(0.0, 1.0)
        } else {
            0.0
        });
        self
    }

    pub fn find_action(&self, id: &str) -> Option<&Action> {
        self.actions.iter().find(|a| a.id == id)
    }
}
