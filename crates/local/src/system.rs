//! System commands (`sys`): lock, sleep, hibernate, sign out, restart, shut down and emptying the
//! recycle bin, plus the Windows settings pages and the classic administration tools.
//!
//! Item ids are stable: `cmd/<command>`, `settings/<page>` and `tool/<name>`. Titles follow the
//! user's language; the other language and common synonyms are search terms, so "reboot" finds
//! "Neu starten" and "Lautstärke" finds the volume mixer.

use std::sync::Arc;
use std::time::Duration;

use scry_core::{
    Action, ActionOutcome, Icon, Item, Provider, ProviderError, ProviderInfo, Query, Risk,
    async_trait,
};
use serde_json::Value;

/// How long sleep and hibernation are awaited. Windows returns from these calls only after the
/// computer woke up again, so a call still running by then counts as started.
const SUSPEND_GRACE: Duration = Duration::from_secs(2);
/// Relevance step that keeps the listing order for an empty query.
const LIST_STEP: f32 = 0.005;
const HIBERNATE_ID: &str = "cmd/hibernate";

/// A text in German and English.
type Text = (&'static str, &'static str);

fn tr(german: bool, text: Text) -> &'static str {
    if german { text.0 } else { text.1 }
}

/// Lower case without umlaut dots, so "lautstarke" finds "Lautstärke" as in the engine's matcher.
pub(crate) fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ä' => 'a',
            'ö' => 'o',
            'ü' => 'u',
            c => c,
        })
        .collect()
}

/// Everything a search may find an item by, folded.
pub(crate) fn haystack(item: &Item) -> String {
    let mut text = format!(
        "{} {}",
        item.title,
        item.subtitle.as_deref().unwrap_or_default()
    );
    for keyword in &item.keywords {
        text.push(' ');
        text.push_str(keyword);
    }
    fold(&text)
}

/// Whether every word of `text` occurs in `haystack`. Searches without a keyword filter with it,
/// so the fuzzy matcher neither offers "Ruhezustand" for "rust" nor keeps unrelated input from
/// reaching the fallback web search.
pub(crate) fn has_words(haystack: &str, text: &str) -> bool {
    text.split_whitespace().all(|w| haystack.contains(&fold(w)))
}

/// A session or power command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemCommand {
    Lock,
    Sleep,
    Hibernate,
    SignOut,
    Restart,
    ShutDown,
    EmptyRecycleBin,
}

/// What the user sees of a command.
struct Wording {
    title: Text,
    subtitle: Text,
    /// Confirmation after the command ran.
    done: Text,
    terms: &'static [&'static str],
    icon: &'static str,
}

impl SystemCommand {
    /// Every command, in listing order.
    pub const ALL: [Self; 7] = [
        Self::Lock,
        Self::Sleep,
        Self::Hibernate,
        Self::SignOut,
        Self::Restart,
        Self::ShutDown,
        Self::EmptyRecycleBin,
    ];

    /// Stable name: the action id and the last part of the item id (`cmd/<name>`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Lock => "lock",
            Self::Sleep => "sleep",
            Self::Hibernate => "hibernate",
            Self::SignOut => "sign-out",
            Self::Restart => "restart",
            Self::ShutDown => "shut-down",
            Self::EmptyRecycleBin => "empty-recycle-bin",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }

    /// Locking and sleeping are easy to undo; the others end programs or delete files.
    pub fn risk(self) -> Risk {
        match self {
            Self::Lock | Self::Sleep | Self::Hibernate => Risk::Change,
            Self::SignOut | Self::Restart | Self::ShutDown | Self::EmptyRecycleBin => {
                Risk::Dangerous
            }
        }
    }

    /// The call blocks while the computer sleeps.
    fn suspends(self) -> bool {
        matches!(self, Self::Sleep | Self::Hibernate)
    }

    fn wording(self) -> Wording {
        match self {
            Self::Lock => Wording {
                title: ("Sperren", "Lock"),
                subtitle: ("Computer sperren · Win+L", "Lock the computer · Win+L"),
                done: ("Computer gesperrt", "Computer locked"),
                terms: &["Bildschirm sperren", "lock screen", "lock computer"],
                icon: "lock",
            },
            Self::Sleep => Wording {
                title: ("Energie sparen", "Sleep"),
                subtitle: ("Energiesparmodus starten", "Put the computer to sleep"),
                done: ("Energiesparmodus wird gestartet", "Going to sleep"),
                terms: &["Energiesparmodus", "Standby", "suspend", "schlafen"],
                icon: "moon",
            },
            Self::Hibernate => Wording {
                title: ("Ruhezustand", "Hibernate"),
                subtitle: (
                    "Sitzung auf dem Datenträger sichern und ausschalten",
                    "Save the session to disk and power off",
                ),
                done: ("Ruhezustand wird gestartet", "Hibernating"),
                terms: &["hibernation", "suspend to disk"],
                icon: "moon",
            },
            Self::SignOut => Wording {
                title: ("Abmelden", "Sign out"),
                subtitle: (
                    "Alle Programme beenden und abmelden",
                    "Close all programs and sign out",
                ),
                done: ("Abmeldung läuft", "Signing out"),
                terms: &["log off", "logoff", "log out", "sign off"],
                icon: "logout",
            },
            Self::Restart => Wording {
                title: ("Neu starten", "Restart"),
                subtitle: (
                    "Alle Programme beenden und neu starten",
                    "Close all programs and restart",
                ),
                done: ("Neustart läuft", "Restarting"),
                terms: &["Neustart", "reboot"],
                icon: "restart",
            },
            Self::ShutDown => Wording {
                title: ("Herunterfahren", "Shut down"),
                subtitle: (
                    "Alle Programme beenden und ausschalten",
                    "Close all programs and power off",
                ),
                done: ("Computer wird heruntergefahren", "Shutting down"),
                terms: &["shutdown", "power off", "ausschalten"],
                icon: "power",
            },
            Self::EmptyRecycleBin => Wording {
                title: ("Papierkorb leeren", "Empty recycle bin"),
                subtitle: (
                    "Gelöschte Dateien endgültig entfernen",
                    "Permanently delete the files in the recycle bin",
                ),
                done: ("Papierkorb geleert", "Recycle bin emptied"),
                terms: &["Papierkorb", "recycle bin", "trash", "Mülleimer"],
                icon: "trash",
            },
        }
    }
}

fn command_id(command: SystemCommand) -> String {
    format!("cmd/{}", command.name())
}

/// How a command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    /// The command ran.
    Done,
    /// There was nothing to do (the recycle bin was already empty).
    NothingToDo,
}

/// Runs system commands; `WinSystem` on Windows, a fake in tests.
pub trait SystemControl: Send + Sync {
    /// Runs a command. Blocks until Windows took it on; sleep and hibernation return only after
    /// the computer woke up.
    fn run(&self, command: SystemCommand) -> Result<Completion, String>;

    /// Whether hibernation is turned on.
    fn hibernate_available(&self) -> bool;
}

/// A settings page or a tool.
struct Entry {
    /// Last part of the item id.
    id: &'static str,
    /// `ms-settings:` address, or the file name of the tool in `System32`.
    target: &'static str,
    title: Text,
    /// Synonyms in both languages; the title in the other language is added automatically.
    terms: &'static [&'static str],
    icon: &'static str,
}

const fn entry(
    id: &'static str,
    target: &'static str,
    title: Text,
    terms: &'static [&'static str],
    icon: &'static str,
) -> Entry {
    Entry {
        id,
        target,
        title,
        terms,
        icon,
    }
}

/// Settings pages, the most used first.
const SETTINGS: &[Entry] = &[
    entry(
        "home",
        "ms-settings:",
        ("Windows-Einstellungen", "Windows Settings"),
        &[
            "Einstellungen",
            "Settings",
            "Systemeinstellungen",
            "system settings",
        ],
        "settings",
    ),
    entry(
        "display",
        "ms-settings:display",
        ("Anzeige", "Display"),
        &[
            "Bildschirm",
            "screen",
            "Monitor",
            "Auflösung",
            "resolution",
            "Skalierung",
            "scaling",
            "Helligkeit",
            "brightness",
        ],
        "monitor",
    ),
    entry(
        "sound",
        "ms-settings:sound",
        ("Sound", "Sound"),
        &[
            "Audio",
            "Ton",
            "Lautsprecher",
            "speakers",
            "Mikrofon",
            "microphone",
            "Ausgabegerät",
            "output device",
        ],
        "volume",
    ),
    entry(
        "apps-volume",
        "ms-settings:apps-volume",
        ("Lautstärkemixer", "Volume mixer"),
        &[
            "Lautstärke",
            "volume",
            "Mixer",
            "App-Lautstärke",
            "app volume",
        ],
        "volume",
    ),
    entry(
        "bluetooth",
        "ms-settings:bluetooth",
        ("Bluetooth und Geräte", "Bluetooth & devices"),
        &["Bluetooth", "Geräte", "devices", "koppeln", "pair"],
        "bluetooth",
    ),
    entry(
        "network-wifi",
        "ms-settings:network-wifi",
        ("WLAN", "Wi-Fi"),
        &["WiFi", "wireless", "Drahtlosnetzwerk", "wireless network"],
        "wifi",
    ),
    entry(
        "network-status",
        "ms-settings:network-status",
        ("Netzwerk und Internet", "Network & internet"),
        &[
            "Netzwerkstatus",
            "network status",
            "Ethernet",
            "LAN",
            "Internetverbindung",
            "internet connection",
        ],
        "wifi",
    ),
    entry(
        "network-vpn",
        "ms-settings:network-vpn",
        ("VPN", "VPN"),
        &["virtuelles privates Netzwerk", "virtual private network"],
        "wifi",
    ),
    entry(
        "network-proxy",
        "ms-settings:network-proxy",
        ("Proxy", "Proxy"),
        &["Proxyserver", "proxy server"],
        "wifi",
    ),
    entry(
        "windowsupdate",
        "ms-settings:windowsupdate",
        ("Windows Update", "Windows Update"),
        &["Updates", "Aktualisierungen", "patches"],
        "settings",
    ),
    entry(
        "appsfeatures",
        "ms-settings:appsfeatures",
        ("Installierte Apps", "Installed apps"),
        &[
            "Apps und Features",
            "apps & features",
            "Programme deinstallieren",
            "uninstall programs",
            "Software",
        ],
        "settings",
    ),
    entry(
        "defaultapps",
        "ms-settings:defaultapps",
        ("Standard-Apps", "Default apps"),
        &[
            "Standardprogramme",
            "default programs",
            "Dateizuordnung",
            "file associations",
            "öffnen mit",
            "open with",
        ],
        "settings",
    ),
    entry(
        "optionalfeatures",
        "ms-settings:optionalfeatures",
        ("Optionale Features", "Optional features"),
        &[
            "Windows-Features",
            "Windows features",
            "Features hinzufügen",
            "add features",
        ],
        "settings",
    ),
    entry(
        "startupapps",
        "ms-settings:startupapps",
        ("Autostart-Apps", "Startup apps"),
        &["Autostart", "startup", "Systemstart"],
        "settings",
    ),
    entry(
        "powersleep",
        "ms-settings:powersleep",
        ("Energie und Akku", "Power & battery"),
        &[
            "Energieoptionen",
            "power options",
            "Akku",
            "battery",
            "Energiesparplan",
            "power plan",
            "Bildschirm ausschalten",
            "screen timeout",
        ],
        "power",
    ),
    entry(
        "storagesense",
        "ms-settings:storagesense",
        ("Speicher", "Storage"),
        &[
            "Speicheroptimierung",
            "storage sense",
            "Speicherplatz",
            "disk space",
            "Festplatte",
            "aufräumen",
            "cleanup",
        ],
        "settings",
    ),
    entry(
        "personalization",
        "ms-settings:personalization",
        ("Personalisierung", "Personalization"),
        &[
            "Design",
            "theme",
            "Aussehen",
            "appearance",
            "personalisation",
        ],
        "settings",
    ),
    entry(
        "personalization-background",
        "ms-settings:personalization-background",
        ("Hintergrund", "Background"),
        &[
            "Hintergrundbild",
            "wallpaper",
            "Desktophintergrund",
            "desktop background",
        ],
        "monitor",
    ),
    entry(
        "colors",
        "ms-settings:colors",
        ("Farben", "Colors"),
        &[
            "dunkler Modus",
            "dark mode",
            "heller Modus",
            "light mode",
            "Akzentfarbe",
            "accent color",
            "colours",
        ],
        "settings",
    ),
    entry(
        "nightlight",
        "ms-settings:nightlight",
        ("Nachtmodus", "Night light"),
        &["Blaulichtfilter", "blue light"],
        "monitor",
    ),
    entry(
        "taskbar",
        "ms-settings:taskbar",
        ("Taskleiste", "Taskbar"),
        &[
            "Infobereich",
            "system tray",
            "Taskleistensymbole",
            "taskbar icons",
        ],
        "settings",
    ),
    entry(
        "notifications",
        "ms-settings:notifications",
        ("Benachrichtigungen", "Notifications"),
        &["nicht stören", "do not disturb", "Mitteilungen"],
        "settings",
    ),
    entry(
        "multitasking",
        "ms-settings:multitasking",
        ("Multitasking", "Multitasking"),
        &[
            "Fenster andocken",
            "snap windows",
            "virtuelle Desktops",
            "virtual desktops",
            "Alt+Tab",
        ],
        "settings",
    ),
    entry(
        "privacy",
        "ms-settings:privacy",
        ("Datenschutz und Sicherheit", "Privacy & security"),
        &[
            "Berechtigungen",
            "permissions",
            "Kamera",
            "camera",
            "Standort",
            "location",
        ],
        "shield",
    ),
    entry(
        "windowsdefender",
        "ms-settings:windowsdefender",
        ("Windows-Sicherheit", "Windows Security"),
        &["Virenschutz", "antivirus", "Defender", "Firewall"],
        "shield",
    ),
    entry(
        "signinoptions",
        "ms-settings:signinoptions",
        ("Anmeldeoptionen", "Sign-in options"),
        &[
            "Windows Hello",
            "PIN",
            "Kennwort",
            "Passwort",
            "password",
            "Fingerabdruck",
            "fingerprint",
        ],
        "lock",
    ),
    entry(
        "yourinfo",
        "ms-settings:yourinfo",
        ("Ihre Infos", "Your info"),
        &[
            "Konto",
            "account",
            "Benutzerkonto",
            "user account",
            "Profilbild",
            "profile picture",
        ],
        "settings",
    ),
    entry(
        "dateandtime",
        "ms-settings:dateandtime",
        ("Datum und Uhrzeit", "Date & time"),
        &["Uhrzeit", "clock", "Zeitzone", "time zone"],
        "settings",
    ),
    entry(
        "regionlanguage",
        "ms-settings:regionlanguage",
        ("Sprache und Region", "Language & region"),
        &[
            "Sprache",
            "language",
            "Anzeigesprache",
            "display language",
            "Regionsformat",
            "regional format",
        ],
        "settings",
    ),
    entry(
        "keyboard",
        "ms-settings:keyboard",
        ("Tastatur", "Keyboard"),
        &[
            "Tastaturlayout",
            "keyboard layout",
            "Eingabemethode",
            "input method",
        ],
        "settings",
    ),
    entry(
        "mousetouchpad",
        "ms-settings:mousetouchpad",
        ("Maus und Touchpad", "Mouse & touchpad"),
        &[
            "Maus",
            "mouse",
            "Touchpad",
            "Mauszeiger",
            "pointer",
            "Mausrad",
            "scroll wheel",
        ],
        "settings",
    ),
    entry(
        "printers",
        "ms-settings:printers",
        ("Drucker und Scanner", "Printers & scanners"),
        &["Drucker", "printer", "Scanner", "drucken", "print"],
        "settings",
    ),
    entry(
        "clipboard",
        "ms-settings:clipboard",
        ("Zwischenablage", "Clipboard"),
        &["Zwischenablageverlauf", "clipboard history", "Win+V"],
        "settings",
    ),
    entry(
        "about",
        "ms-settings:about",
        ("Info über diesen PC", "About this PC"),
        &[
            "Info",
            "about",
            "Systeminfo",
            "PC-Name",
            "PC name",
            "Gerätename",
            "device name",
            "Windows-Version",
            "Windows version",
        ],
        "settings",
    ),
    entry(
        "recovery",
        "ms-settings:recovery",
        ("Wiederherstellung", "Recovery"),
        &[
            "Diesen PC zurücksetzen",
            "reset this PC",
            "erweiterter Start",
            "advanced startup",
        ],
        "settings",
    ),
];

/// Classic tools, started by their file in `System32`.
const TOOLS: &[Entry] = &[
    entry(
        "taskmgr",
        "taskmgr.exe",
        ("Task-Manager", "Task Manager"),
        &[
            "Taskmanager",
            "Prozesse",
            "processes",
            "Leistung",
            "performance",
        ],
        "tools",
    ),
    entry(
        "devmgmt",
        "devmgmt.msc",
        ("Geräte-Manager", "Device Manager"),
        &["Gerätemanager", "Treiber", "drivers", "Hardware"],
        "tools",
    ),
    entry(
        "services",
        "services.msc",
        ("Dienste", "Services"),
        &["Windows-Dienste", "Windows services"],
        "tools",
    ),
    entry(
        "eventvwr",
        "eventvwr.msc",
        ("Ereignisanzeige", "Event Viewer"),
        &["Ereignisprotokoll", "event log", "Protokolle", "logs"],
        "tools",
    ),
    entry(
        "diskmgmt",
        "diskmgmt.msc",
        ("Datenträgerverwaltung", "Disk Management"),
        &[
            "Partitionen",
            "partitions",
            "Laufwerke",
            "drives",
            "Festplatten",
            "disks",
        ],
        "tools",
    ),
    entry(
        "control",
        "control.exe",
        ("Systemsteuerung", "Control Panel"),
        &["Control Panel", "Systemsteuerung"],
        "tools",
    ),
    entry(
        "msinfo32",
        "msinfo32.exe",
        ("Systeminformationen", "System Information"),
        &["msinfo", "Hardware", "system summary"],
        "tools",
    ),
    entry(
        "compmgmt",
        "compmgmt.msc",
        ("Computerverwaltung", "Computer Management"),
        &["Verwaltung", "management"],
        "tools",
    ),
    entry(
        "taskschd",
        "taskschd.msc",
        ("Aufgabenplanung", "Task Scheduler"),
        &["geplante Aufgaben", "scheduled tasks"],
        "tools",
    ),
    entry(
        "resmon",
        "resmon.exe",
        ("Ressourcenmonitor", "Resource Monitor"),
        &["Ressourcen", "resources"],
        "tools",
    ),
    entry(
        "ncpa",
        "ncpa.cpl",
        ("Netzwerkverbindungen", "Network Connections"),
        &["Netzwerkadapter", "network adapters"],
        "tools",
    ),
    entry(
        "sysdm",
        "sysdm.cpl",
        ("Systemeigenschaften", "System Properties"),
        &[
            "Umgebungsvariablen",
            "environment variables",
            "Computername",
            "computer name",
            "Remotedesktop",
            "remote desktop",
        ],
        "tools",
    ),
];

/// `%SystemRoot%\System32`. Absolute paths keep the shell from picking up a program of the same
/// name from the current directory.
fn system_dir() -> String {
    let root = std::env::var("SystemRoot")
        .ok()
        .filter(|r| !r.trim().is_empty())
        .unwrap_or_else(|| r"C:\Windows".to_owned());
    format!(r"{}\System32", root.trim_end_matches(['\\', '/']))
}

/// An item titled in the user's language; the other language and the synonyms are search terms.
fn base_item(id: String, title: Text, terms: &[&str], icon: &str, german: bool) -> Item {
    let (own, other) = if german { title } else { (title.1, title.0) };
    let mut item = Item::new(id, own).icon(Icon::Builtin(icon.to_owned()));
    if other != own {
        item = item.keyword(other);
    }
    for term in terms {
        item = item.keyword(*term);
    }
    item
}

fn command_item(command: SystemCommand, german: bool) -> Item {
    let w = command.wording();
    base_item(command_id(command), w.title, w.terms, w.icon, german)
        .subtitle(tr(german, w.subtitle))
        .action(Action::invoke(
            command.name(),
            tr(german, w.title),
            command.risk(),
            Value::Null,
        ))
}

fn settings_item(e: &Entry, german: bool) -> Item {
    base_item(
        format!("settings/{}", e.id),
        e.title,
        e.terms,
        e.icon,
        german,
    )
    .subtitle(tr(german, ("Einstellungen", "Settings")))
    // "Einstellungen Sound" matches although title and subtitle hold one word each.
    .keyword(format!("Einstellungen {}", e.title.0))
    .keyword(format!("Settings {}", e.title.1))
    .keyword(e.target)
    .action(Action::open(e.target))
}

fn tool_item(e: &Entry, dir: &str, german: bool) -> Item {
    base_item(format!("tool/{}", e.id), e.title, e.terms, e.icon, german)
        .subtitle(format!(
            "{} · {}",
            tr(german, ("Werkzeug", "Tool")),
            e.target
        ))
        .keyword(e.target)
        .action(Action::open(format!(r"{dir}\{}", e.target)))
}

/// Session and power commands, settings pages and administration tools.
pub struct SystemProvider {
    control: Arc<dyn SystemControl>,
    german: bool,
    /// Commands, settings pages and tools in listing order with their [`haystack`]; hibernation
    /// is filtered per query.
    items: Vec<(Item, String)>,
    /// How long sleep and hibernation are awaited ([`SUSPEND_GRACE`]).
    grace: Duration,
}

impl std::fmt::Debug for SystemProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SystemProvider")
            .field("german", &self.german)
            .field("items", &self.items.len())
            .finish_non_exhaustive()
    }
}

impl SystemProvider {
    pub fn new(control: Arc<dyn SystemControl>, german: bool) -> Self {
        let dir = system_dir();
        let items = SystemCommand::ALL
            .into_iter()
            .map(|c| command_item(c, german))
            .chain(SETTINGS.iter().map(|e| settings_item(e, german)))
            .chain(TOOLS.iter().map(|e| tool_item(e, &dir, german)))
            .map(|item| {
                let text = haystack(&item);
                (item, text)
            })
            .collect();
        Self {
            control,
            german,
            items,
            grace: SUSPEND_GRACE,
        }
    }

    fn outcome(&self, command: SystemCommand, completion: Completion) -> ActionOutcome {
        let text = match completion {
            Completion::Done => command.wording().done,
            Completion::NothingToDo if command == SystemCommand::EmptyRecycleBin => (
                "Der Papierkorb ist bereits leer",
                "The recycle bin is already empty",
            ),
            Completion::NothingToDo => ("Nichts zu tun", "Nothing to do"),
        };
        ActionOutcome {
            message: Some(tr(self.german, text).to_owned()),
            ..ActionOutcome::closed()
        }
    }
}

#[async_trait]
impl Provider for SystemProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local("system", "System")
            .changes(true)
            .keyword("sys")
            .global(true)
            .weight(1.0)
            .icon(Icon::Builtin("power".to_owned()))
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        let listing = query.is_empty();
        if listing && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let hibernate = self.control.hibernate_available();
        let visible = self
            .items
            .iter()
            .filter(|(item, _)| hibernate || item.id != HIBERNATE_ID);
        if !listing {
            // The engine ranks by fuzzy matching over titles and search terms; without the
            // keyword only entries containing every word take part.
            let scoped = query.keyword.is_some();
            return Ok(visible
                .filter(|(_, text)| scoped || has_words(text, &query.text))
                .map(|(item, _)| item.clone())
                .collect());
        }
        // Without text the list keeps its order (commands, settings, tools), so the commands
        // stay within the provider's result limit.
        Ok(visible
            .enumerate()
            .map(|(i, (item, _))| {
                #[allow(clippy::cast_precision_loss)]
                let r = 1.0 - i as f32 * LIST_STEP;
                item.clone().relevance(r)
            })
            .collect())
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        _args: &Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let Some(cmd) = SystemCommand::from_name(command) else {
            return Err(ProviderError::invalid(format!(
                "unknown system command {command:?}"
            )));
        };
        if item_id != command_id(cmd) {
            return Err(ProviderError::invalid(format!(
                "{item_id:?} has no command {command:?}"
            )));
        }
        let de = self.german;
        if cmd == SystemCommand::Hibernate && !self.control.hibernate_available() {
            return Err(ProviderError::unsupported(tr(
                de,
                (
                    "Der Ruhezustand ist auf diesem Computer ausgeschaltet",
                    "Hibernation is turned off on this computer",
                ),
            )));
        }
        let title = tr(de, cmd.wording().title);
        let control = Arc::clone(&self.control);
        let mut task = tokio::task::spawn_blocking(move || control.run(cmd));
        let joined = if cmd.suspends() {
            match tokio::time::timeout(self.grace, &mut task).await {
                Ok(joined) => joined,
                Err(_) => {
                    // Still in the call: the computer is going to sleep. A late failure is logged.
                    tokio::spawn(async move {
                        if let Ok(Err(e)) = task.await {
                            tracing::warn!(command = cmd.name(), error = %e, "system command failed");
                        }
                    });
                    return Ok(self.outcome(cmd, Completion::Done));
                }
            }
        } else {
            task.await
        };
        match joined {
            Ok(Ok(completion)) => Ok(self.outcome(cmd, completion)),
            Ok(Err(e)) => Err(ProviderError::failed(format!("{title}: {e}"))),
            Err(e) => Err(ProviderError::failed(format!("{title}: {e}")).with_code("crashed")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;
    use scry_config::ConfirmPolicy;
    use scry_core::rank::QueryMatcher;
    use scry_core::{ActionKind, Engine, EngineConfig, ExecError, History, ProviderErrorKind};
    use std::collections::HashSet;
    use std::sync::mpsc;

    #[derive(Default)]
    struct Fake {
        hibernate: bool,
        empty_bin: bool,
        fail: Option<String>,
        ran: Mutex<Vec<SystemCommand>>,
        /// Makes the next call wait until the sender is dropped (a computer asleep).
        hold: Mutex<Option<mpsc::Receiver<()>>>,
        /// Told when a call starts.
        started: Mutex<Option<mpsc::Sender<()>>>,
    }

    impl SystemControl for Fake {
        fn run(&self, command: SystemCommand) -> Result<Completion, String> {
            self.ran.lock().push(command);
            if let Some(tx) = self.started.lock().take() {
                let _ = tx.send(());
            }
            if let Some(rx) = self.hold.lock().take() {
                let _ = rx.recv_timeout(Duration::from_secs(10));
            }
            if let Some(e) = &self.fail {
                return Err(e.clone());
            }
            if command == SystemCommand::EmptyRecycleBin && self.empty_bin {
                return Ok(Completion::NothingToDo);
            }
            Ok(Completion::Done)
        }

        fn hibernate_available(&self) -> bool {
            self.hibernate
        }
    }

    fn fake(hibernate: bool) -> Arc<Fake> {
        Arc::new(Fake {
            hibernate,
            ..Fake::default()
        })
    }

    fn provider(control: Arc<Fake>, german: bool) -> SystemProvider {
        SystemProvider::new(control, german)
    }

    fn scoped(text: &str) -> Query {
        Query {
            raw: format!("sys {text}"),
            text: text.into(),
            keyword: Some("sys".into()),
            generation: 1,
        }
    }

    fn find<'a>(items: &'a [Item], id: &str) -> &'a Item {
        items
            .iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("{id} missing"))
    }

    /// The ids the engine keeps for a query, in the order of its match quality.
    fn matching(items: &[Item], text: &str) -> Vec<String> {
        let mut m = QueryMatcher::new(text);
        let mut hits: Vec<(f32, String)> = items
            .iter()
            .filter_map(|i| m.match_quality(i).map(|q| (q, i.id.clone())))
            .collect();
        hits.sort_by(|a, b| b.0.total_cmp(&a.0));
        hits.into_iter().map(|(_, id)| id).collect()
    }

    #[test]
    fn info_and_command_names() {
        let info = provider(fake(true), true).info();
        assert_eq!(info.id, "system");
        assert_eq!(info.name, "System");
        assert_eq!(info.keyword.as_deref(), Some("sys"));
        assert!(info.global && info.audit && !info.transient && !info.remote);
        assert!((info.weight - 1.0).abs() < f32::EPSILON);
        assert_eq!(info.icon, Some(Icon::Builtin("power".into())));
        for c in SystemCommand::ALL {
            assert_eq!(SystemCommand::from_name(c.name()), Some(c));
        }
        assert_eq!(SystemCommand::from_name("format-c"), None);
        assert_eq!(command_id(SystemCommand::Hibernate), HIBERNATE_ID);
        let names: Vec<&str> = SystemCommand::ALL.iter().map(|c| c.name()).collect();
        assert_eq!(
            names,
            [
                "lock",
                "sleep",
                "hibernate",
                "sign-out",
                "restart",
                "shut-down",
                "empty-recycle-bin"
            ]
        );
    }

    #[tokio::test]
    async fn lists_everything_only_with_the_keyword() {
        let p = provider(fake(true), true);
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
        let all = p.search(&scoped("")).await.unwrap();
        assert_eq!(
            all.len(),
            SystemCommand::ALL.len() + SETTINGS.len() + TOOLS.len()
        );
        let ids: HashSet<&str> = all.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids.len(), all.len(), "ids are unique");
        // Commands first, in their order, then settings, then tools.
        assert_eq!(all[0].id, "cmd/lock");
        assert_eq!(all[6].id, "cmd/empty-recycle-bin");
        assert_eq!(all[7].id, "settings/home");
        assert!(all.last().unwrap().id.starts_with("tool/"));
        assert!(
            all.windows(2).all(|w| w[0].relevance > w[1].relevance),
            "the listing order survives ranking"
        );
        assert!(all.iter().all(|i| i.relevance.unwrap() > 0.5));
        // With text, the engine ranks by fuzzy matching.
        let some = p.search(&scoped("x")).await.unwrap();
        assert_eq!(some.len(), all.len());
        assert!(some.iter().all(|i| i.relevance.is_none()));
        let global = p.search(&Query::new("sperren", 1)).await.unwrap();
        assert!(global.iter().all(|i| i.relevance.is_none()));
    }

    async fn global_ids(p: &SystemProvider, text: &str) -> Vec<String> {
        let items = p.search(&Query::new(text, 1)).await.unwrap();
        items.into_iter().map(|i| i.id).collect()
    }

    #[tokio::test]
    async fn global_search_needs_every_word() {
        let p = provider(fake(true), true);
        for noise in [
            "rust",
            "git",
            "proxmox",
            "nas",
            "steam",
            "kubernetes",
            "sperren xyz",
        ] {
            let ids = global_ids(&p, noise).await;
            assert!(ids.is_empty(), "{noise}: {ids:?}");
        }
        assert_eq!(global_ids(&p, "neustart").await, ["cmd/restart"]);
        assert_eq!(global_ids(&p, "REBOOT").await, ["cmd/restart"]);
        for (text, id) in [
            ("lautstarke", "settings/apps-volume"),
            ("Lautstärke", "settings/apps-volume"),
            ("einstellungen sound", "settings/sound"),
            ("devmgmt", "tool/devmgmt"),
        ] {
            assert!(
                global_ids(&p, text).await.contains(&id.to_owned()),
                "{text}"
            );
        }
        // Scoped by the keyword, the engine's fuzzy matching decides about everything.
        let all = p.search(&scoped("")).await.unwrap().len();
        assert_eq!(p.search(&scoped("rust")).await.unwrap().len(), all);
    }

    #[test]
    fn folding() {
        assert_eq!(fold("Lautstärke ÖL Übel"), "lautstarke ol ubel");
        let item = Item::new("x", "Größe").subtitle("Sub").keyword("Wort");
        assert_eq!(haystack(&item), "große sub wort");
        assert!(has_words(&haystack(&item), "GRÖßE sub"));
        assert!(!has_words(&haystack(&item), "größe xyz"));
        assert!(has_words(&haystack(&item), ""));
    }

    #[tokio::test]
    async fn hibernation_only_when_available() {
        let with = provider(fake(true), true)
            .search(&scoped(""))
            .await
            .unwrap();
        assert!(with.iter().any(|i| i.id == "cmd/hibernate"));
        let p = provider(fake(false), true);
        for q in [scoped(""), scoped("ruhe"), Query::new("hibernate", 1)] {
            let items = p.search(&q).await.unwrap();
            assert!(items.iter().all(|i| i.id != "cmd/hibernate"), "{q:?}");
        }
        let without = p.search(&scoped("")).await.unwrap();
        assert_eq!(without.len(), with.len() - 1);
    }

    #[tokio::test]
    async fn titles_follow_the_language_and_both_languages_match() {
        let de = provider(fake(true), true)
            .search(&scoped(""))
            .await
            .unwrap();
        let en = provider(fake(true), false)
            .search(&scoped(""))
            .await
            .unwrap();
        let lock_de = find(&de, "cmd/lock");
        let lock_en = find(&en, "cmd/lock");
        assert_eq!(lock_de.title, "Sperren");
        assert_eq!(lock_en.title, "Lock");
        assert!(lock_de.keywords.contains(&"Lock".to_owned()));
        assert!(lock_en.keywords.contains(&"Sperren".to_owned()));
        assert_eq!(find(&de, "settings/apps-volume").title, "Lautstärkemixer");
        assert_eq!(find(&en, "settings/apps-volume").title, "Volume mixer");
        assert_eq!(find(&de, "tool/devmgmt").title, "Geräte-Manager");
        assert_eq!(find(&en, "tool/devmgmt").title, "Device Manager");
        assert_eq!(find(&de, "cmd/restart").actions[0].title, "Neu starten");
        assert_eq!(find(&en, "cmd/restart").actions[0].title, "Restart");
        assert_eq!(
            find(&de, "settings/sound").subtitle.as_deref(),
            Some("Einstellungen")
        );
        assert_eq!(
            find(&en, "settings/sound").subtitle.as_deref(),
            Some("Settings")
        );
        // Same ids in both languages.
        let ids = |items: &[Item]| items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&de), ids(&en));
    }

    #[tokio::test]
    async fn fuzzy_search_over_titles_and_terms() {
        let de = provider(fake(true), true)
            .search(&scoped("x"))
            .await
            .unwrap();
        let en = provider(fake(true), false)
            .search(&scoped("x"))
            .await
            .unwrap();
        let first = |items: &[Item], text: &str| matching(items, text).first().cloned();
        assert_eq!(first(&de, "sperren").as_deref(), Some("cmd/lock"));
        assert_eq!(first(&de, "lock").as_deref(), Some("cmd/lock"));
        assert_eq!(first(&de, "reboot").as_deref(), Some("cmd/restart"));
        assert_eq!(first(&en, "neu starten").as_deref(), Some("cmd/restart"));
        assert_eq!(first(&de, "logoff").as_deref(), Some("cmd/sign-out"));
        assert_eq!(first(&de, "standby").as_deref(), Some("cmd/sleep"));
        assert_eq!(first(&de, "power off").as_deref(), Some("cmd/shut-down"));
        assert_eq!(
            first(&en, "papierkorb").as_deref(),
            Some("cmd/empty-recycle-bin")
        );
        assert_eq!(
            first(&de, "lautstärke").as_deref(),
            Some("settings/apps-volume")
        );
        assert_eq!(first(&en, "wlan").as_deref(), Some("settings/network-wifi"));
        assert_eq!(first(&de, "devmgmt").as_deref(), Some("tool/devmgmt"));
        assert_eq!(first(&en, "task manager").as_deref(), Some("tool/taskmgr"));
        assert!(matching(&de, "einstellungen sound").contains(&"settings/sound".to_owned()));
        assert!(matching(&en, "ms-settings:display").contains(&"settings/display".to_owned()));
        assert!(matching(&de, "qqqzzz").is_empty());
    }

    #[tokio::test]
    async fn risks_actions_and_ids() {
        let items = provider(fake(true), false)
            .search(&scoped(""))
            .await
            .unwrap();
        for c in SystemCommand::ALL {
            let item = find(&items, &format!("cmd/{}", c.name()));
            assert_eq!(item.actions.len(), 1);
            let a = &item.actions[0];
            assert_eq!(a.id, c.name());
            assert_eq!(a.risk, c.risk());
            assert_eq!(
                a.kind,
                ActionKind::Invoke {
                    command: c.name().into(),
                    args: Value::Null
                }
            );
            assert!(matches!(item.icon, Some(Icon::Builtin(_))));
            assert!(item.subtitle.is_some());
        }
        let risk = |id: &str| find(&items, id).actions[0].risk;
        for id in ["cmd/lock", "cmd/sleep", "cmd/hibernate"] {
            assert_eq!(risk(id), Risk::Change, "{id}");
        }
        for id in [
            "cmd/sign-out",
            "cmd/restart",
            "cmd/shut-down",
            "cmd/empty-recycle-bin",
        ] {
            assert_eq!(risk(id), Risk::Dangerous, "{id}");
        }
        for item in items.iter().filter(|i| !i.id.starts_with("cmd/")) {
            assert_eq!(item.actions.len(), 1, "{}", item.id);
            assert_eq!(item.actions[0].risk, Risk::Safe, "{}", item.id);
            assert!(matches!(item.actions[0].kind, ActionKind::Open { .. }));
        }
    }

    #[tokio::test]
    async fn settings_pages_and_tools() {
        let items = provider(fake(true), true)
            .search(&scoped(""))
            .await
            .unwrap();
        let target = |id: &str| match &find(&items, id).actions[0].kind {
            ActionKind::Open { target } => target.clone(),
            other => panic!("{other:?}"),
        };
        for page in [
            "display",
            "sound",
            "bluetooth",
            "network-wifi",
            "network-status",
            "windowsupdate",
            "appsfeatures",
            "defaultapps",
            "powersleep",
            "storagesense",
            "personalization",
            "personalization-background",
            "colors",
            "taskbar",
            "notifications",
            "privacy",
            "dateandtime",
            "regionlanguage",
            "mousetouchpad",
            "keyboard",
            "printers",
            "network-vpn",
            "network-proxy",
            "yourinfo",
            "about",
            "clipboard",
            "optionalfeatures",
            "apps-volume",
        ] {
            assert_eq!(
                target(&format!("settings/{page}")),
                format!("ms-settings:{page}")
            );
        }
        assert_eq!(target("settings/home"), "ms-settings:");
        for (tool, file) in [
            ("taskmgr", "taskmgr.exe"),
            ("devmgmt", "devmgmt.msc"),
            ("services", "services.msc"),
            ("eventvwr", "eventvwr.msc"),
            ("diskmgmt", "diskmgmt.msc"),
            ("control", "control.exe"),
            ("msinfo32", "msinfo32.exe"),
        ] {
            let t = target(&format!("tool/{tool}"));
            assert!(t.ends_with(&format!(r"\System32\{file}")), "{tool}: {t}");
            assert!(t.len() > file.len() + 10, "absolute: {t}");
        }
        let icons: HashSet<String> = items
            .iter()
            .map(|i| match &i.icon {
                Some(Icon::Builtin(name)) => name.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        for name in [
            "lock",
            "moon",
            "power",
            "restart",
            "logout",
            "trash",
            "settings",
            "monitor",
            "volume",
            "bluetooth",
            "wifi",
            "tools",
        ] {
            assert!(icons.contains(name), "{name}");
        }
    }

    #[test]
    fn system_dir_is_absolute() {
        let dir = system_dir();
        assert!(dir.ends_with(r"\System32"), "{dir}");
        assert!(!dir.contains(r"\\System32"), "{dir}");
    }

    #[tokio::test]
    async fn runs_every_command_and_confirms_it() {
        for german in [true, false] {
            let control = fake(true);
            let p = provider(control.clone(), german);
            for c in SystemCommand::ALL {
                let out = p
                    .execute(&command_id(c), c.name(), &Value::Null)
                    .await
                    .unwrap();
                assert!(out.close, "{c:?}");
                assert!(!out.refresh, "{c:?}");
                assert_eq!(out.message.as_deref(), Some(tr(german, c.wording().done)));
            }
            assert_eq!(*control.ran.lock(), SystemCommand::ALL);
        }
        let p = provider(fake(true), true);
        let out = p.execute("cmd/lock", "lock", &Value::Null).await.unwrap();
        assert_eq!(out.message.as_deref(), Some("Computer gesperrt"));
    }

    #[tokio::test]
    async fn rejects_unknown_commands_and_foreign_items() {
        let control = fake(true);
        let p = provider(control.clone(), true);
        for (item, command) in [
            ("cmd/format", "format"),
            ("cmd/lock", "Lock"),
            ("cmd/lock", ""),
            ("cmd/restart", "shut-down"),
            ("settings/display", "lock"),
        ] {
            let e = p.execute(item, command, &Value::Null).await.unwrap_err();
            assert_eq!(
                e.kind,
                ProviderErrorKind::InvalidRequest,
                "{item} {command}"
            );
        }
        assert!(control.ran.lock().is_empty());
    }

    #[tokio::test]
    async fn already_empty_recycle_bin_is_a_success() {
        for (german, text) in [
            (true, "Der Papierkorb ist bereits leer"),
            (false, "The recycle bin is already empty"),
        ] {
            let control = Arc::new(Fake {
                empty_bin: true,
                ..Fake::default()
            });
            let p = provider(control, german);
            let out = p
                .execute("cmd/empty-recycle-bin", "empty-recycle-bin", &Value::Null)
                .await
                .unwrap();
            assert!(out.close);
            assert_eq!(out.message.as_deref(), Some(text));
        }
    }

    #[tokio::test]
    async fn failures_name_the_command() {
        let control = Arc::new(Fake {
            fail: Some("Zugriff verweigert".into()),
            ..Fake::default()
        });
        let p = provider(control, true);
        let e = p
            .execute("cmd/shut-down", "shut-down", &Value::Null)
            .await
            .unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Failed);
        assert_eq!(e.message, "Herunterfahren: Zugriff verweigert");
        // A sleep that fails at once is reported too.
        let e = p
            .execute("cmd/sleep", "sleep", &Value::Null)
            .await
            .unwrap_err();
        assert_eq!(e.message, "Energie sparen: Zugriff verweigert");
    }

    #[tokio::test]
    async fn hibernation_turned_off_is_unsupported() {
        let control = fake(false);
        let p = provider(control.clone(), false);
        let e = p
            .execute("cmd/hibernate", "hibernate", &Value::Null)
            .await
            .unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Unsupported);
        assert_eq!(e.message, "Hibernation is turned off on this computer");
        assert!(control.ran.lock().is_empty());
    }

    #[tokio::test]
    async fn sleep_does_not_wait_for_the_wake_up() {
        let (wake, asleep) = mpsc::channel();
        let (started_tx, started) = mpsc::channel();
        let control = Arc::new(Fake {
            hold: Mutex::new(Some(asleep)),
            started: Mutex::new(Some(started_tx)),
            ..Fake::default()
        });
        let mut p = provider(control.clone(), false);
        p.grace = Duration::from_millis(50);
        let out = p.execute("cmd/sleep", "sleep", &Value::Null).await.unwrap();
        assert!(out.close);
        assert_eq!(out.message.as_deref(), Some("Going to sleep"));
        started.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(*control.ran.lock(), [SystemCommand::Sleep]);
        drop(wake);
    }

    async fn final_items(engine: &Engine, raw: &str) -> Vec<scry_core::Ranked> {
        let mut rx = engine.search(raw);
        let mut items = Vec::new();
        while let Some(update) = rx.recv().await {
            items = update.items;
            if update.done {
                break;
            }
        }
        items
    }

    #[tokio::test]
    async fn engine_asks_before_dangerous_commands_and_audits_them() {
        let control = fake(true);
        let history = Arc::new(History::in_memory(Duration::from_secs(86_400)).unwrap());
        let engine = Engine::new(
            Arc::new(scry_core::RecordingPlatform::default()),
            Some(history.clone()),
            EngineConfig {
                confirm: ConfirmPolicy::Dangerous,
                audit: true,
                ..EngineConfig::default()
            },
        );
        let system: Arc<dyn Provider> = Arc::new(provider(control.clone(), true));
        engine.set_providers(vec![system], &scry_config::Config::default().providers);

        let items = final_items(&engine, "sys neu starten").await;
        assert_eq!(items[0].item.id, "system:cmd/restart");
        assert!(items[0].confirm_default);
        let Err(ExecError::ConfirmationRequired { token, risk, .. }) = engine
            .execute("system:cmd/restart", "restart", None, "neu starten")
            .await
        else {
            panic!("restart must ask first");
        };
        assert_eq!(risk, Risk::Dangerous);
        assert!(control.ran.lock().is_empty());
        let out = engine
            .execute("system:cmd/restart", "restart", Some(&token), "neu starten")
            .await
            .unwrap();
        assert!(out.close);
        assert_eq!(*control.ran.lock(), [SystemCommand::Restart]);
        let audit = history.audit_entries(10).unwrap();
        assert_eq!(audit.len(), 1);
        assert_eq!(audit[0].item_id, "system:cmd/restart");

        // Locking changes something easy to undo: no question under the default policy.
        let items = final_items(&engine, "sys sperren").await;
        assert_eq!(items[0].item.id, "system:cmd/lock");
        assert!(!items[0].confirm_default);
        engine
            .execute("system:cmd/lock", "lock", None, "sperren")
            .await
            .unwrap();
        assert_eq!(
            *control.ran.lock(),
            [SystemCommand::Restart, SystemCommand::Lock]
        );
    }
}
