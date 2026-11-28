//! Installed applications: Start menu shortcuts and the entries of the Apps folder (Store apps,
//! File Explorer, Control Panel).
//!
//! The list is read in the background when the provider starts, again shortly after something
//! changed in the Start menu folders (a program was installed or removed), and when it is older
//! than [`REFRESH_AFTER`]; searches always use the list at hand, so typing never waits for the
//! disk.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher};
use parking_lot::{Mutex, RwLock};
use scry_config::Apps;
use scry_core::{
    Action, ActionKind, Icon, Item, Provider, ProviderError, ProviderInfo, Query, Risk, async_trait,
};

/// A list older than this is read again (in the background) on the next search.
pub const REFRESH_AFTER: Duration = Duration::from_secs(10 * 60);
/// Pause after the last change in a Start menu folder before the list is read again (installers
/// create several shortcuts one after the other).
const SETTLE: Duration = Duration::from_secs(2);
/// How often the folder watcher looks whether its provider is still in use.
const TICK: Duration = Duration::from_secs(2);
/// The list is read at the latest this long after the first change, even if files keep changing.
const MAX_SETTLE: Duration = Duration::from_secs(10);
/// Files whose changes can change the list (shortcuts and programs).
const LAUNCHABLE: &[&str] = &["lnk", "url", "exe", "appref-ms"];

/// Files that change all the time in program folders and never are applications.
fn noise(p: &Path) -> bool {
    matches!(
        extension(p).as_str(),
        "log" | "tmp" | "txt" | "ini" | "json" | "xml" | "db" | "dat" | "cfg" | "lock"
    )
}

/// Whether a file system event can change the application list: a shortcut or program, or a
/// folder that appeared, vanished or was renamed. Log or settings files of portable programs in
/// an extra folder do not count.
fn relevant(event: &notify::Event) -> bool {
    use notify::EventKind;
    let launchable = |p: &PathBuf| LAUNCHABLE.contains(&extension(p).as_str());
    let structural = matches!(
        event.kind,
        EventKind::Create(_)
            | EventKind::Remove(_)
            | EventKind::Modify(notify::event::ModifyKind::Name(_))
    );
    // A new, removed or renamed folder (also one with a dot in its name, "App 2.1").
    // What is gone cannot be asked: a name without an extension, or with one that is no file
    // type ("App 2.1"), counts as a folder; "tool.dll" or "settings.json.new" do not.
    let folder = |p: &PathBuf| {
        p.is_dir()
            || (!p.exists()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_none_or(|e| e.len() > 5 || e.chars().any(|c| c.is_ascii_digit())))
    };
    event
        .paths
        .iter()
        .any(|p| launchable(p) || (structural && folder(p) && !noise(p)))
}

/// Words that make a name the uninstaller of another program when the name starts or ends with
/// them ("Uninstall Foo", "Foo deinstallieren"); uninstaller tools ("Revo Uninstaller") stay.
const UNINSTALL_WORDS: &[&str] = &["uninstall", "deinstall", "deinstallieren"];
/// Read-me files that installers put into the Start menu.
const README_WORDS: &[&str] = &["readme", "read me", "liesmich", "lies mich"];
/// Shortcut targets that are documents, not programs.
const DOCUMENT_TARGETS: &[&str] = &[
    "txt", "rtf", "pdf", "chm", "htm", "html", "md", "log", "ini",
];

/// A shortcut or program file in a Start menu folder (input of [`merge`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub name: String,
    pub file: PathBuf,
    /// The program a `.lnk` points to, if it could be resolved.
    pub target: Option<PathBuf>,
}

/// An entry of the Apps folder (input of [`merge`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellEntry {
    pub name: String,
    /// Parsing name inside the Apps folder; contains `!` for Store apps.
    pub id: String,
}

/// An application as the provider offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub name: String,
    /// What opening it means: the shortcut or program file, or `shell:AppsFolder\<id>`.
    pub target: String,
    /// The shortcut or program file (absent for Apps folder entries).
    pub file: Option<PathBuf>,
    /// The program a shortcut starts.
    pub program: Option<PathBuf>,
    /// A Store app.
    pub packaged: bool,
}

/// Reads the installed applications (blocking; the app passes the Windows implementation).
pub trait AppCatalog: Send + Sync {
    fn load(&self, extra_folders: &[PathBuf]) -> Vec<App>;

    /// Folders whose changes mean the list is out of date (the Start menu and `extra_folders`).
    fn folders(&self, extra_folders: &[PathBuf]) -> Vec<PathBuf> {
        extra_folders.to_vec()
    }
}

fn extension(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default()
}

/// Uninstallers of other programs and read-me files, which are never offered.
fn built_in_excluded(app: &App) -> bool {
    let name = app.name.to_lowercase();
    let words: Vec<&str> = name.split_whitespace().collect();
    let edge = |w: &&str| words.first() == Some(w) || words.last() == Some(w);
    if UNINSTALL_WORDS.iter().any(edge) || README_WORDS.iter().any(|w| name.contains(w)) {
        return true;
    }
    // Uninstallers by their file name: `unins000.exe` (Inno Setup), `uninst.exe` and
    // `uninstall.exe` (NSIS and others).
    app.program
        .as_deref()
        .and_then(Path::file_stem)
        .map(|s| s.to_string_lossy().to_lowercase())
        .is_some_and(|stem| {
            stem == "uninst"
                || stem == "uninstall"
                || stem
                    .strip_prefix("unins")
                    .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
}

fn excluded(app: &App, exclude: &[String]) -> bool {
    let lower = app.name.to_lowercase();
    built_in_excluded(app)
        || exclude
            .iter()
            .any(|x| !x.trim().is_empty() && lower.contains(&x.trim().to_lowercase()))
}

/// Combines Start menu shortcuts and Apps folder entries into one list, without duplicates
/// (by name; a shortcut wins over the Apps folder entry of the same program), sorted by name.
pub fn merge(shortcuts: Vec<Shortcut>, shell: Vec<ShellEntry>) -> Vec<App> {
    let mut out: Vec<App> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for s in shortcuts {
        if s.target
            .as_deref()
            .is_some_and(|t| DOCUMENT_TARGETS.contains(&extension(t).as_str()))
        {
            continue;
        }
        if !seen.insert(s.name.to_lowercase()) {
            continue;
        }
        let program = s
            .target
            .or_else(|| (extension(&s.file) == "exe").then(|| s.file.clone()));
        out.push(App {
            name: s.name,
            target: s.file.display().to_string(),
            file: Some(s.file),
            program,
            packaged: false,
        });
    }
    for e in shell {
        if e.name.trim().is_empty() || !seen.insert(e.name.to_lowercase()) {
            continue;
        }
        out.push(App {
            name: e.name,
            packaged: e.id.contains('!'),
            target: format!(r"shell:AppsFolder\{}", e.id),
            file: None,
            program: None,
        });
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

#[derive(Debug, Default)]
struct State {
    apps: Arc<Vec<App>>,
    loaded_at: Option<Instant>,
}

/// What the provider shares with its background threads.
struct Shared {
    catalog: Arc<dyn AppCatalog>,
    state: RwLock<State>,
    /// A reading pass is running.
    loading: AtomicBool,
    /// Serialises starting refreshes.
    refresh: Mutex<()>,
    extra: Vec<PathBuf>,
}

impl Shared {
    fn refresh_in_background(self: &Arc<Self>) {
        let _one_at_a_time = self.refresh.lock();
        if self.loading.swap(true, Ordering::SeqCst) {
            return;
        }
        let shared = self.clone();
        let spawned = std::thread::Builder::new()
            .name("scry-apps".to_owned())
            .spawn(move || {
                let started = Instant::now();
                let apps = shared.catalog.load(&shared.extra);
                tracing::info!(
                    apps = apps.len(),
                    ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                    "applications read"
                );
                *shared.state.write() = State {
                    apps: Arc::new(apps),
                    loaded_at: Some(Instant::now()),
                };
                shared.loading.store(false, Ordering::SeqCst);
            });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "cannot read the applications");
            self.loading.store(false, Ordering::SeqCst);
        }
    }
}

/// Reads the list again shortly after something changed in `folders`; ends when the provider is
/// dropped.
fn watch_folders(shared: Weak<Shared>, folders: Vec<PathBuf>) {
    let (tx, rx) = mpsc::channel::<()>();
    let mut watchers = Vec::new();
    for folder in &folders {
        let tx = tx.clone();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(e) = res
                && !matches!(e.kind, notify::EventKind::Access(_))
                && relevant(&e)
            {
                let _ = tx.send(());
            }
        })
        .and_then(|mut w| w.watch(folder, RecursiveMode::Recursive).map(|()| w));
        match watcher {
            Ok(w) => watchers.push(w),
            Err(e) => {
                tracing::debug!(folder = %folder.display(), error = %e, "cannot watch the folder for new programs");
            }
        }
    }
    drop(tx);
    if watchers.is_empty() {
        return;
    }
    loop {
        match rx.recv_timeout(TICK) {
            Ok(()) => {
                let first = Instant::now();
                while first.elapsed() < MAX_SETTLE && rx.recv_timeout(SETTLE).is_ok() {}
                match shared.upgrade() {
                    Some(s) => s.refresh_in_background(),
                    None => return,
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) if shared.strong_count() > 0 => {}
            Err(_) => return,
        }
    }
}

/// Searches the installed applications.
pub struct AppsProvider {
    shared: Arc<Shared>,
    exclude: Vec<String>,
    german: bool,
}

impl std::fmt::Debug for AppsProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppsProvider")
            .field("apps", &self.shared.state.read().apps.len())
            .finish_non_exhaustive()
    }
}

impl AppsProvider {
    /// Starts reading the applications in the background and follows changes of the Start menu.
    pub fn start(catalog: Arc<dyn AppCatalog>, settings: &Apps, german: bool) -> Arc<Self> {
        let p = Arc::new(Self::new(catalog, State::default(), settings, german));
        p.shared.refresh_in_background();
        let folders = p.shared.catalog.folders(&settings.extra_folders);
        let shared = Arc::downgrade(&p.shared);
        // Setting up the watchers touches the folders (an extra folder may be on a share).
        let spawned = std::thread::Builder::new()
            .name("scry-apps-watch".to_owned())
            .spawn(move || watch_folders(shared, folders));
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "cannot watch the Start menu; new programs appear later");
        }
        p
    }

    fn new(catalog: Arc<dyn AppCatalog>, state: State, settings: &Apps, german: bool) -> Self {
        Self {
            shared: Arc::new(Shared {
                catalog,
                state: RwLock::new(state),
                loading: AtomicBool::new(false),
                refresh: Mutex::new(()),
                extra: settings.extra_folders.clone(),
            }),
            exclude: settings.exclude.clone(),
            german,
        }
    }

    /// The number of applications found; `None` before the first reading is done.
    pub fn count(&self) -> Option<usize> {
        let s = self.shared.state.read();
        s.loaded_at.map(|_| s.apps.len())
    }

    /// For tests: a provider over a fixed list.
    pub fn with_apps(apps: Vec<App>, settings: &Apps, german: bool) -> Self {
        struct Fixed(Vec<App>);
        impl AppCatalog for Fixed {
            fn load(&self, _: &[PathBuf]) -> Vec<App> {
                self.0.clone()
            }
        }
        let state = State {
            apps: Arc::new(apps.clone()),
            loaded_at: Some(Instant::now()),
        };
        Self::new(Arc::new(Fixed(apps)), state, settings, german)
    }

    fn item(&self, app: &App) -> Item {
        let de = self.german;
        let subtitle = if app.packaged {
            (if de {
                "App aus dem Microsoft Store"
            } else {
                "Microsoft Store app"
            })
            .to_owned()
        } else if let Some(p) = &app.program {
            p.display().to_string()
        } else {
            (if de { "Anwendung" } else { "Application" }).to_owned()
        };
        let mut item = Item::new(app.target.to_lowercase(), app.name.clone())
            .subtitle(subtitle)
            .icon(Icon::File(PathBuf::from(&app.target)))
            .action(Action::new(
                "open",
                if de { "Öffnen" } else { "Open" },
                Risk::Safe,
                ActionKind::Open {
                    target: app.target.clone(),
                },
            ));
        if let Some(stem) = app.program.as_deref().and_then(Path::file_stem) {
            item = item.keyword(stem.to_string_lossy().into_owned());
        }
        // Elevation works for programs and their shortcuts, not for Store apps or web links.
        if let Some(file) = app
            .file
            .as_ref()
            .filter(|f| matches!(extension(f).as_str(), "lnk" | "exe"))
        {
            item = item.action(
                Action::new(
                    "run-as-admin",
                    if de {
                        "Als Administrator ausführen"
                    } else {
                        "Run as administrator"
                    },
                    Risk::Safe,
                    ActionKind::Launch {
                        program: file.clone(),
                        args: Vec::new(),
                        cwd: None,
                        elevated: true,
                    },
                )
                .with_shortcut("Ctrl+Shift+Enter"),
            );
        }
        let location = app.program.clone().or_else(|| app.file.clone());
        if let Some(path) = location {
            item = item
                .action(Action::new(
                    "reveal",
                    if de {
                        "Dateispeicherort öffnen"
                    } else {
                        "Open file location"
                    },
                    Risk::Safe,
                    ActionKind::Reveal { path: path.clone() },
                ))
                .action(Action::copy(
                    "copy-path",
                    if de { "Pfad kopieren" } else { "Copy path" },
                    path.display().to_string(),
                ));
        }
        item
    }
}

#[async_trait]
impl Provider for AppsProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local(
            "apps",
            if self.german {
                "Anwendungen"
            } else {
                "Applications"
            },
        )
        .weight(1.3)
        .icon(Icon::Builtin("apps".to_owned()))
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        let (apps, stale) = {
            let s = self.shared.state.read();
            (
                s.apps.clone(),
                s.loaded_at.is_none_or(|t| t.elapsed() > REFRESH_AFTER),
            )
        };
        if stale && !self.shared.loading.load(Ordering::SeqCst) {
            self.shared.refresh_in_background();
        }
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        Ok(apps
            .iter()
            .filter(|a| !excluded(a, &self.exclude))
            .map(|a| self.item(a))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A full Windows path, or on other platforms the same path without the drive and with `/` (the shortcut files and
    /// programs are Windows paths, which `Path` splits only on Windows).
    fn win(path: &str) -> String {
        if cfg!(windows) {
            path.to_owned()
        } else {
            // Drop the drive (`C:`, `D:`, ...), so the path stays absolute.
            let rest = match path.as_bytes() {
                [drive, b':', ..] if drive.is_ascii_alphabetic() => &path[2..],
                _ => path,
            };
            rest.replace('\\', "/")
        }
    }

    fn shortcut(name: &str, file: &str, target: Option<&str>) -> Shortcut {
        Shortcut {
            name: name.into(),
            file: win(file).into(),
            target: target.map(|t| PathBuf::from(win(t))),
        }
    }

    fn shell(name: &str, id: &str) -> ShellEntry {
        ShellEntry {
            name: name.into(),
            id: id.into(),
        }
    }

    fn sample() -> Vec<App> {
        merge(
            vec![
                shortcut(
                    "Visual Studio Code",
                    r"C:\SM\Visual Studio Code.lnk",
                    Some(r"C:\Code\Code.exe"),
                ),
                shortcut(
                    "visual studio code",
                    r"C:\User SM\Visual Studio Code.lnk",
                    Some(r"C:\Code\Code.exe"),
                ),
                shortcut(
                    "Uninstall Tool",
                    r"C:\SM\Uninstall Tool.lnk",
                    Some(r"C:\Tool\unins000.exe"),
                ),
                shortcut("Read me", r"C:\SM\Read me.lnk", Some(r"C:\Tool\readme.txt")),
                shortcut("Steam Game", r"C:\SM\Steam Game.url", None),
                shortcut("Portable", r"C:\Tools\portable.exe", None),
            ],
            vec![
                shell("Rechner", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
                shell(
                    "Visual Studio Code",
                    r"{6D809377-6AF0-444B-8957-A3773F02200E}\Code\Code.exe",
                ),
                shell("Datei-Explorer", "Microsoft.Windows.Explorer"),
            ],
        )
    }

    #[test]
    fn merging_dedupes_and_drops_documents() {
        let apps = sample();
        let names: Vec<_> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Datei-Explorer",
                "Portable",
                "Rechner",
                "Steam Game",
                "Uninstall Tool",
                "Visual Studio Code"
            ]
        );
        let code = apps
            .iter()
            .find(|a| a.name == "Visual Studio Code")
            .unwrap();
        assert_eq!(
            code.target,
            win(r"C:\SM\Visual Studio Code.lnk"),
            "the shortcut wins"
        );
        assert_eq!(
            code.program.as_deref(),
            Some(Path::new(&win(r"C:\Code\Code.exe")))
        );
        let calc = apps.iter().find(|a| a.name == "Rechner").unwrap();
        assert!(calc.packaged);
        assert_eq!(
            calc.target,
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        );
        let portable = apps.iter().find(|a| a.name == "Portable").unwrap();
        assert_eq!(
            portable.program.as_deref(),
            Some(Path::new(&win(r"C:\Tools\portable.exe")))
        );
    }

    fn q(text: &str, keyword: Option<&str>) -> Query {
        Query {
            raw: text.into(),
            text: text.into(),
            keyword: keyword.map(str::to_owned),
            generation: 1,
        }
    }

    #[tokio::test]
    async fn items_and_actions() {
        let p = AppsProvider::with_apps(sample(), &Apps::default(), true);
        let items = p.search(&q("code", None)).await.unwrap();
        assert!(
            items.iter().all(|i| !i.title.contains("Uninstall")),
            "uninstallers are left out"
        );
        let code = items
            .iter()
            .find(|i| i.title == "Visual Studio Code")
            .unwrap();
        assert_eq!(code.keywords, ["Code"]);
        assert_eq!(
            code.icon,
            Some(Icon::File(win(r"C:\SM\Visual Studio Code.lnk").into()))
        );
        let ids: Vec<_> = code.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["open", "run-as-admin", "reveal", "copy-path"]);
        assert_eq!(
            code.actions[2].kind,
            ActionKind::Reveal {
                path: win(r"C:\Code\Code.exe").into()
            }
        );
        assert!(
            matches!(&code.actions[1].kind, ActionKind::Launch { elevated: true, program, .. } if program.ends_with("Visual Studio Code.lnk"))
        );

        let calc = items.iter().find(|i| i.title == "Rechner").unwrap();
        assert_eq!(
            calc.subtitle.as_deref(),
            Some("App aus dem Microsoft Store")
        );
        assert_eq!(calc.actions.len(), 1, "Store apps can only be opened");
        let steam = items.iter().find(|i| i.title == "Steam Game").unwrap();
        assert!(
            steam.find_action("run-as-admin").is_none(),
            "no elevation for web links"
        );
    }

    #[tokio::test]
    async fn exclusions_and_empty_queries() {
        let settings = Apps {
            exclude: vec!["steam".into()],
            ..Apps::default()
        };
        let p = AppsProvider::with_apps(sample(), &settings, false);
        assert!(
            p.search(&q("", None)).await.unwrap().is_empty(),
            "nothing for an empty launcher"
        );
        let all = p.search(&q("", Some("app"))).await.unwrap();
        assert!(all.iter().all(|i| i.title != "Steam Game"));
        assert_eq!(all.len(), 4);
        assert_eq!(p.info().name, "Applications");
    }

    #[test]
    fn only_uninstallers_of_other_programs_are_left_out() {
        let app = |name: &str, program: Option<&str>| App {
            name: name.into(),
            target: String::new(),
            file: None,
            program: program.map(|p| PathBuf::from(win(p))),
            packaged: false,
        };
        for hidden in [
            app("Uninstall Foo", None),
            app("Foo Uninstall", None),
            app("Foo deinstallieren", None),
            app("Foo", Some(r"C:\Foo\unins000.exe")),
            app("Foo entfernen", Some(r"C:\Foo\Uninstall.exe")),
            app("Foo Readme", None),
            app("Lies mich", None),
        ] {
            assert!(excluded(&hidden, &[]), "{}", hidden.name);
        }
        for shown in [
            app("Revo Uninstaller Pro", Some(r"C:\Revo\RevoUninPro.exe")),
            app("Geek Uninstaller", Some(r"C:\Tools\geek.exe")),
            app("Foo", Some(r"C:\Foo\unins.exe")),
        ] {
            assert!(!excluded(&shown, &[]), "{}", shown.name);
        }
    }

    #[test]
    fn only_shortcuts_programs_and_folders_count() {
        use notify::event::{CreateKind, DataChange, ModifyKind};
        let event = |kind, path: &str| notify::Event::new(kind).add_path(PathBuf::from(path));
        let data = notify::EventKind::Modify(ModifyKind::Data(DataChange::Content));
        let create = notify::EventKind::Create(CreateKind::Any);
        assert!(relevant(&event(create, r"C:\SM\New.lnk")));
        assert!(relevant(&event(data, r"D:\Tools\tool.exe")));
        assert!(relevant(&event(create, r"C:\SM\New folder")));
        assert!(!relevant(&event(data, r"D:\Tools\tool.log")));
        assert!(!relevant(&event(create, r"D:\Tools\settings.ini")));
        assert!(!relevant(&event(data, r"D:\Tools\cache")));
        // A removed folder with a dot in its name counts, a removed log file does not.
        let remove = notify::EventKind::Remove(notify::event::RemoveKind::Any);
        assert!(relevant(&event(remove, r"C:\SM\App 2.1")));
        assert!(!relevant(&event(remove, r"D:\Tools\old.log")));
        // A deleted library and a safe save (write "x.new", rename it to "x") are no folders.
        assert!(!relevant(&event(remove, r"D:\Tools\helper.dll")));
        let rename = notify::EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::Any));
        assert!(!relevant(&event(rename, r"D:\Tools\settings.json.new")));
    }

    #[tokio::test]
    async fn a_change_in_the_start_menu_reads_the_list_again() {
        use std::sync::atomic::AtomicUsize;
        struct Watched(AtomicUsize, PathBuf);
        impl AppCatalog for Watched {
            fn load(&self, _: &[PathBuf]) -> Vec<App> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Vec::new()
            }
            fn folders(&self, _: &[PathBuf]) -> Vec<PathBuf> {
                vec![self.1.clone()]
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let catalog = Arc::new(Watched(AtomicUsize::new(0), dir.path().to_path_buf()));
        let _p = AppsProvider::start(catalog.clone(), &Apps::default(), true);
        let wait_for = |n: usize| {
            let deadline = Instant::now() + Duration::from_secs(15);
            while catalog.0.load(Ordering::SeqCst) < n && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            catalog.0.load(Ordering::SeqCst)
        };
        assert_eq!(wait_for(1), 1);
        // The watcher needs a moment to start.
        std::thread::sleep(Duration::from_millis(300));
        std::fs::write(dir.path().join("New program.lnk"), b"").unwrap();
        assert_eq!(wait_for(2), 2, "read again after the change");
    }

    #[tokio::test]
    async fn reads_in_the_background_and_refreshes_when_stale() {
        use std::sync::atomic::AtomicUsize;
        struct Counting(AtomicUsize);
        impl AppCatalog for Counting {
            fn load(&self, _: &[PathBuf]) -> Vec<App> {
                self.0.fetch_add(1, Ordering::SeqCst);
                merge(vec![shortcut("Editor", r"C:\SM\Editor.lnk", None)], vec![])
            }
        }
        let catalog = Arc::new(Counting(AtomicUsize::new(0)));
        let p = AppsProvider::start(catalog.clone(), &Apps::default(), true);
        for _ in 0..100 {
            if !p.search(&q("edi", None)).await.unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(p.search(&q("edi", None)).await.unwrap().len(), 1);
        assert_eq!(
            catalog.0.load(Ordering::SeqCst),
            1,
            "fresh lists are not read again"
        );
        // An old list is read again on the next search.
        p.shared.state.write().loaded_at =
            Some(Instant::now().checked_sub(REFRESH_AFTER * 2).unwrap());
        let _ = p.search(&q("edi", None)).await.unwrap();
        for _ in 0..100 {
            if catalog.0.load(Ordering::SeqCst) == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(catalog.0.load(Ordering::SeqCst), 2);
    }
}
