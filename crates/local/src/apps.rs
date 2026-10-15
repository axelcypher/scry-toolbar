//! Installed applications: Start menu shortcuts and the entries of the Apps folder (Store apps,
//! File Explorer, Control Panel).
//!
//! The list is read in the background when the provider starts and again when it is older than
//! [`REFRESH_AFTER`]; searches always use the list at hand, so typing never waits for the disk.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::{Mutex, RwLock};
use scry_config::Apps;
use scry_core::{
    Action, ActionKind, Icon, Item, Provider, ProviderError, ProviderInfo, Query, Risk, async_trait,
};

/// A list older than this is read again (in the background) on the next search.
pub const REFRESH_AFTER: Duration = Duration::from_secs(10 * 60);

/// Names that are never offered (uninstallers, read-me files of installers).
const DEFAULT_EXCLUDE: &[&str] = &["uninstall", "deinstall", "uninst", "readme", "liesmich"];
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
}

fn extension(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default()
}

fn excluded(name: &str, exclude: &[String]) -> bool {
    let lower = name.to_lowercase();
    DEFAULT_EXCLUDE.iter().any(|x| lower.contains(x))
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

/// Searches the installed applications.
pub struct AppsProvider {
    catalog: Arc<dyn AppCatalog>,
    state: Arc<RwLock<State>>,
    loading: Arc<AtomicBool>,
    extra: Vec<PathBuf>,
    exclude: Vec<String>,
    german: bool,
    /// Serialises refreshes started by searches.
    refresh: Mutex<()>,
}

impl std::fmt::Debug for AppsProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppsProvider")
            .field("apps", &self.state.read().apps.len())
            .finish_non_exhaustive()
    }
}

impl AppsProvider {
    /// Starts reading the applications in the background.
    pub fn start(catalog: Arc<dyn AppCatalog>, settings: &Apps, german: bool) -> Arc<Self> {
        let p = Arc::new(Self {
            catalog,
            state: Arc::new(RwLock::new(State::default())),
            loading: Arc::new(AtomicBool::new(false)),
            extra: settings.extra_folders.clone(),
            exclude: settings.exclude.clone(),
            german,
            refresh: Mutex::new(()),
        });
        p.refresh_in_background();
        p
    }

    /// For tests: a provider over a fixed list.
    pub fn with_apps(apps: Vec<App>, settings: &Apps, german: bool) -> Self {
        struct Fixed(Vec<App>);
        impl AppCatalog for Fixed {
            fn load(&self, _: &[PathBuf]) -> Vec<App> {
                self.0.clone()
            }
        }
        Self {
            catalog: Arc::new(Fixed(apps.clone())),
            state: Arc::new(RwLock::new(State {
                apps: Arc::new(apps),
                loaded_at: Some(Instant::now()),
            })),
            loading: Arc::new(AtomicBool::new(false)),
            extra: settings.extra_folders.clone(),
            exclude: settings.exclude.clone(),
            german,
            refresh: Mutex::new(()),
        }
    }

    fn refresh_in_background(&self) {
        let _one_at_a_time = self.refresh.lock();
        if self.loading.swap(true, Ordering::SeqCst) {
            return;
        }
        let catalog = self.catalog.clone();
        let state = self.state.clone();
        let loading = self.loading.clone();
        let extra = self.extra.clone();
        let spawned = std::thread::Builder::new()
            .name("scry-apps".to_owned())
            .spawn(move || {
                let started = Instant::now();
                let apps = catalog.load(&extra);
                tracing::info!(
                    apps = apps.len(),
                    ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                    "applications read"
                );
                *state.write() = State {
                    apps: Arc::new(apps),
                    loaded_at: Some(Instant::now()),
                };
                loading.store(false, Ordering::SeqCst);
            });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "cannot read the applications");
            self.loading.store(false, Ordering::SeqCst);
        }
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
            let s = self.state.read();
            (
                s.apps.clone(),
                s.loaded_at.is_none_or(|t| t.elapsed() > REFRESH_AFTER),
            )
        };
        if stale && !self.loading.load(Ordering::SeqCst) {
            self.refresh_in_background();
        }
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        Ok(apps
            .iter()
            .filter(|a| !excluded(&a.name, &self.exclude))
            .map(|a| self.item(a))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(name: &str, file: &str, target: Option<&str>) -> Shortcut {
        Shortcut {
            name: name.into(),
            file: file.into(),
            target: target.map(PathBuf::from),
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
            code.target, r"C:\SM\Visual Studio Code.lnk",
            "the shortcut wins"
        );
        assert_eq!(
            code.program.as_deref(),
            Some(Path::new(r"C:\Code\Code.exe"))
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
            Some(Path::new(r"C:\Tools\portable.exe"))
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
            Some(Icon::File(r"C:\SM\Visual Studio Code.lnk".into()))
        );
        let ids: Vec<_> = code.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["open", "run-as-admin", "reveal", "copy-path"]);
        assert_eq!(
            code.actions[2].kind,
            ActionKind::Reveal {
                path: r"C:\Code\Code.exe".into()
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
        p.state.write().loaded_at = Some(Instant::now().checked_sub(REFRESH_AFTER * 2).unwrap());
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
