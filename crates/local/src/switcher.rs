//! The window switcher (`w`): the open windows, front to back, to switch to or close.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use scry_core::{
    Action, ActionOutcome, Icon, Item, Provider, ProviderError, ProviderInfo, Query, Risk,
    async_trait,
};
use serde_json::{Value, json};

use crate::system::{has_words, haystack};

/// Relevance step that keeps the Z order for an empty query.
const LIST_STEP: f32 = 0.001;

/// An application window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowEntry {
    /// The window handle as integer.
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    /// Program file of the process.
    pub exe: Option<PathBuf>,
    pub minimized: bool,
}

/// The error of [`WindowSource::switch_to`] and [`WindowSource::close`] for a window that closed
/// meanwhile (its handle no longer belongs to the process); the provider words it.
pub const WINDOW_GONE: &str = "window-gone";

/// The open windows; `WinWindows` on Windows, a fake in tests. Every call blocks.
pub trait WindowSource: Send + Sync {
    /// The windows the user can switch to, front to back.
    fn list(&self) -> Result<Vec<WindowEntry>, String>;

    /// Brings a window to the front; fails if `hwnd` no longer belongs to `pid`.
    fn switch_to(&self, hwnd: isize, pid: u32) -> Result<(), String>;

    /// Asks a window to close (the program may ask to save first).
    fn close(&self, hwnd: isize, pid: u32) -> Result<(), String>;
}

/// The file name of `exe` without extension, for Windows and Unix separators alike.
fn program_name(exe: &Path) -> Option<String> {
    let path = exe.to_string_lossy();
    let file = path.rsplit(['\\', '/']).next().unwrap_or(&path);
    let stem = match file.rfind('.') {
        Some(dot) if dot > 0 => &file[..dot],
        _ => file,
    };
    (!stem.trim().is_empty()).then(|| stem.to_owned())
}

/// The window an action is meant for, from its arguments.
fn target(args: &Value) -> Result<(isize, u32), ProviderError> {
    let hwnd = args
        .get("hwnd")
        .and_then(Value::as_i64)
        .and_then(|h| isize::try_from(h).ok())
        .filter(|h| *h != 0);
    let pid = args
        .get("pid")
        .and_then(Value::as_u64)
        .and_then(|p| u32::try_from(p).ok())
        .filter(|p| *p != 0);
    match (hwnd, pid) {
        (Some(hwnd), Some(pid)) => Ok((hwnd, pid)),
        _ => Err(ProviderError::invalid(
            "window actions need the window handle (hwnd) and process id (pid) as numbers",
        )),
    }
}

fn window_id(hwnd: isize, pid: u32) -> String {
    format!("{hwnd}-{pid}")
}

/// Switches between and closes the open windows.
pub struct SwitcherProvider {
    source: Arc<dyn WindowSource>,
    german: bool,
}

impl std::fmt::Debug for SwitcherProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SwitcherProvider")
            .field("german", &self.german)
            .finish_non_exhaustive()
    }
}

impl SwitcherProvider {
    pub fn new(source: Arc<dyn WindowSource>, german: bool) -> Self {
        Self { source, german }
    }

    fn item(&self, w: &WindowEntry) -> Item {
        let de = self.german;
        let program = w.exe.as_deref().and_then(program_name);
        let name = program
            .clone()
            .unwrap_or_else(|| if de { "Unbekannt" } else { "Unknown" }.to_owned());
        let subtitle = if w.minimized {
            format!("{name} · {}", if de { "minimiert" } else { "minimised" })
        } else {
            name
        };
        let args = json!({ "hwnd": w.hwnd, "pid": w.pid });
        let mut item = Item::new(window_id(w.hwnd, w.pid), w.title.clone())
            .subtitle(subtitle)
            .icon(
                w.exe
                    .clone()
                    .map_or_else(|| Icon::Builtin("window".to_owned()), Icon::File),
            )
            .action(Action::invoke(
                "window.switch",
                if de { "Wechseln" } else { "Switch to" },
                Risk::Safe,
                args.clone(),
            ))
            .action(Action::invoke(
                "window.close",
                if de {
                    "Fenster schließen"
                } else {
                    "Close window"
                },
                Risk::Change,
                args,
            ));
        if let Some(program) = program {
            item = item.keyword(program);
        }
        if let Some(exe) = &w.exe {
            item = item.keyword(exe.display().to_string());
        }
        item
    }

    /// Runs a blocking call of the source on the blocking pool.
    async fn blocking<T: Send + 'static>(
        &self,
        call: impl FnOnce(&dyn WindowSource) -> Result<T, String> + Send + 'static,
    ) -> Result<T, ProviderError> {
        let source = Arc::clone(&self.source);
        let de = self.german;
        tokio::task::spawn_blocking(move || call(source.as_ref()))
            .await
            .map_err(|e| ProviderError::failed(e.to_string()).with_code("crashed"))?
            .map_err(|e| {
                if e == WINDOW_GONE {
                    let text = if de {
                        "Das Fenster ist inzwischen geschlossen"
                    } else {
                        "The window has been closed in the meantime"
                    };
                    ProviderError::failed(text).with_code(WINDOW_GONE)
                } else {
                    ProviderError::failed(e)
                }
            })
    }
}

#[async_trait]
impl Provider for SwitcherProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local("windows", if self.german { "Fenster" } else { "Windows" })
            .changes(true)
            .keyword("w")
            .global(true)
            .weight(1.1)
            .icon(Icon::Builtin("window".to_owned()))
            .transient()
            .unaudited()
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        let listing = query.is_empty();
        if listing && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let windows = self.blocking(|s| s.list()).await?;
        let items = windows.iter().map(|w| self.item(w));
        if !listing {
            // The engine ranks by fuzzy matching over title, program and path; without the
            // keyword only windows containing every word take part.
            let scoped = query.keyword.is_some();
            return Ok(items
                .filter(|item| scoped || has_words(&haystack(item), &query.text))
                .collect());
        }
        // Without text the windows keep their Z order, the front one first.
        Ok(items
            .enumerate()
            .map(|(i, item)| {
                #[allow(clippy::cast_precision_loss)]
                let r = 1.0 - i as f32 * LIST_STEP;
                item.relevance(r)
            })
            .collect())
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let close = match command {
            "window.switch" => false,
            "window.close" => true,
            _ => {
                return Err(ProviderError::invalid(format!(
                    "unknown window action {command:?}"
                )));
            }
        };
        let (hwnd, pid) = target(args)?;
        if item_id != window_id(hwnd, pid) {
            return Err(ProviderError::invalid(format!(
                "the arguments do not belong to the window {item_id:?}"
            )));
        }
        if close {
            self.blocking(move |s| s.close(hwnd, pid)).await?;
            let text = if self.german {
                "Fenster wird geschlossen"
            } else {
                "Closing the window"
            };
            // The launcher stays open and shows the remaining windows.
            Ok(ActionOutcome::message(text).refreshed())
        } else {
            self.blocking(move |s| s.switch_to(hwnd, pid)).await?;
            Ok(ActionOutcome::closed())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;
    use scry_core::rank::QueryMatcher;
    use scry_core::{ActionKind, Engine, EngineConfig, History, ProviderErrorKind};
    use std::time::Duration;

    #[derive(Default)]
    struct Fake {
        windows: Mutex<Vec<WindowEntry>>,
        fail: Option<String>,
        calls: Mutex<Vec<(&'static str, isize, u32)>>,
    }

    impl Fake {
        fn result(&self) -> Result<(), String> {
            self.fail.clone().map_or(Ok(()), Err)
        }
    }

    impl WindowSource for Fake {
        fn list(&self) -> Result<Vec<WindowEntry>, String> {
            self.calls.lock().push(("list", 0, 0));
            self.result()?;
            Ok(self.windows.lock().clone())
        }

        fn switch_to(&self, hwnd: isize, pid: u32) -> Result<(), String> {
            self.calls.lock().push(("switch", hwnd, pid));
            self.result()
        }

        fn close(&self, hwnd: isize, pid: u32) -> Result<(), String> {
            self.calls.lock().push(("close", hwnd, pid));
            self.result()?;
            self.windows
                .lock()
                .retain(|w| !(w.hwnd == hwnd && w.pid == pid));
            Ok(())
        }
    }

    fn window(
        hwnd: isize,
        pid: u32,
        title: &str,
        exe: Option<&str>,
        minimized: bool,
    ) -> WindowEntry {
        WindowEntry {
            hwnd,
            pid,
            title: title.into(),
            exe: exe.map(PathBuf::from),
            minimized,
        }
    }

    /// Front to back: editor, terminal (minimised), a window of an unknown program.
    fn fake() -> Arc<Fake> {
        Arc::new(Fake {
            windows: Mutex::new(vec![
                window(
                    0x1_0001,
                    100,
                    "notes.md - Visual Studio Code",
                    Some(r"C:\Program Files\Microsoft VS Code\Code.exe"),
                    false,
                ),
                window(
                    0x2_0002,
                    200,
                    "PowerShell",
                    Some(
                        r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal\WindowsTerminal.exe",
                    ),
                    true,
                ),
                window(0x3_0003, 300, "Elevated thing", None, false),
            ]),
            ..Fake::default()
        })
    }

    fn scoped(text: &str) -> Query {
        Query {
            raw: format!("w {text}"),
            text: text.into(),
            keyword: Some("w".into()),
            generation: 1,
        }
    }

    fn args(hwnd: isize, pid: u32) -> Value {
        json!({ "hwnd": hwnd, "pid": pid })
    }

    #[test]
    fn info() {
        let de = SwitcherProvider::new(fake(), true).info();
        assert_eq!(de.id, "windows");
        assert_eq!(de.name, "Fenster");
        assert_eq!(de.keyword.as_deref(), Some("w"));
        assert!(de.global && de.transient && !de.audit && !de.remote);
        assert!((de.weight - 1.1).abs() < f32::EPSILON);
        assert_eq!(de.icon, Some(Icon::Builtin("window".into())));
        assert_eq!(SwitcherProvider::new(fake(), false).info().name, "Windows");
    }

    #[test]
    fn program_names() {
        let name = |p: &str| program_name(Path::new(p));
        assert_eq!(
            name(r"C:\Windows\explorer.exe").as_deref(),
            Some("explorer")
        );
        assert_eq!(name("/usr/bin/foot").as_deref(), Some("foot"));
        assert_eq!(name(r"C:\x\archive.tar.gz").as_deref(), Some("archive.tar"));
        assert_eq!(name(r"C:\x\.hidden").as_deref(), Some(".hidden"));
        assert_eq!(name(r"C:\x\").as_deref(), None);
        assert_eq!(name("").as_deref(), None);
    }

    #[tokio::test]
    async fn items_describe_the_windows() {
        let items = SwitcherProvider::new(fake(), true)
            .search(&scoped("code"))
            .await
            .unwrap();
        assert_eq!(items.len(), 3);
        let code = &items[0];
        assert_eq!(code.id, format!("{}-100", 0x1_0001));
        assert_eq!(code.title, "notes.md - Visual Studio Code");
        assert_eq!(code.subtitle.as_deref(), Some("Code"));
        assert_eq!(
            code.icon,
            Some(Icon::File(PathBuf::from(
                r"C:\Program Files\Microsoft VS Code\Code.exe"
            )))
        );
        assert_eq!(
            code.keywords,
            ["Code", r"C:\Program Files\Microsoft VS Code\Code.exe"]
        );
        assert_eq!(code.relevance, None);
        assert_eq!(code.actions.len(), 2);
        let switch = &code.actions[0];
        assert_eq!(switch.id, "window.switch");
        assert_eq!(switch.title, "Wechseln");
        assert_eq!(switch.risk, Risk::Safe);
        assert_eq!(
            switch.kind,
            ActionKind::Invoke {
                command: "window.switch".into(),
                args: args(0x1_0001, 100)
            }
        );
        let close = &code.actions[1];
        assert_eq!(close.id, "window.close");
        assert_eq!(close.title, "Fenster schließen");
        assert_eq!(close.risk, Risk::Change);
        assert_eq!(
            close.kind,
            ActionKind::Invoke {
                command: "window.close".into(),
                args: args(0x1_0001, 100)
            }
        );

        assert_eq!(
            items[1].subtitle.as_deref(),
            Some("WindowsTerminal · minimiert")
        );
        let unknown = &items[2];
        assert_eq!(unknown.subtitle.as_deref(), Some("Unbekannt"));
        assert_eq!(unknown.icon, Some(Icon::Builtin("window".into())));
        assert!(unknown.keywords.is_empty());

        let en = SwitcherProvider::new(fake(), false)
            .search(&scoped("x"))
            .await
            .unwrap();
        assert_eq!(
            en[1].subtitle.as_deref(),
            Some("WindowsTerminal · minimised")
        );
        assert_eq!(en[2].subtitle.as_deref(), Some("Unknown"));
        assert_eq!(en[0].actions[0].title, "Switch to");
        assert_eq!(en[0].actions[1].title, "Close window");
    }

    #[tokio::test]
    async fn fuzzy_matching_uses_title_program_and_path() {
        let items = SwitcherProvider::new(fake(), true)
            .search(&scoped("x"))
            .await
            .unwrap();
        // The best match of a query, as the engine ranks it.
        let best = |text: &str| {
            let mut m = QueryMatcher::new(text);
            items
                .iter()
                .filter_map(|i| m.match_quality(i).map(|q| (q, i.id.clone())))
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, id)| id)
        };
        assert_eq!(best("notes"), Some(format!("{}-100", 0x1_0001)));
        assert_eq!(best("code"), Some(format!("{}-100", 0x1_0001)));
        assert_eq!(best("windowsterminal"), Some(format!("{}-200", 0x2_0002)));
        assert_eq!(best("windowsapps"), Some(format!("{}-200", 0x2_0002)));
        assert_eq!(best("elevated"), Some(format!("{}-300", 0x3_0003)));
        assert_eq!(best("qqqzzz"), None);
    }

    #[tokio::test]
    async fn global_search_needs_every_word() {
        let p = SwitcherProvider::new(fake(), true);
        let titles = |items: Vec<Item>| items.into_iter().map(|i| i.title).collect::<Vec<_>>();
        let global = |text: &str| Query::new(text, 1);
        assert_eq!(
            titles(p.search(&global("studio code")).await.unwrap()),
            ["notes.md - Visual Studio Code"]
        );
        assert_eq!(
            titles(p.search(&global("terminal")).await.unwrap()),
            ["PowerShell"]
        );
        assert_eq!(
            titles(p.search(&global("minimiert")).await.unwrap()),
            ["PowerShell"]
        );
        assert!(p.search(&global("rust")).await.unwrap().is_empty());
        assert!(p.search(&global("vsc")).await.unwrap().is_empty());
        // Scoped by the keyword, the engine's fuzzy matching decides about every window.
        assert_eq!(p.search(&scoped("vsc")).await.unwrap().len(), 3);
    }

    #[tokio::test]
    async fn empty_query_keeps_the_z_order() {
        let source = fake();
        let p = SwitcherProvider::new(source.clone(), true);
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
        assert!(
            source.calls.lock().is_empty(),
            "no listing without the keyword"
        );
        let items = p.search(&scoped("")).await.unwrap();
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "notes.md - Visual Studio Code",
                "PowerShell",
                "Elevated thing"
            ]
        );
        assert_eq!(items[0].relevance, Some(1.0));
        assert!(items.windows(2).all(|w| w[0].relevance > w[1].relevance));
        // Every query lists the windows anew.
        p.search(&scoped("")).await.unwrap();
        p.search(&Query::new("code", 2)).await.unwrap();
        assert_eq!(source.calls.lock().len(), 3);
    }

    #[tokio::test]
    async fn listing_failures_are_reported() {
        let source = Arc::new(Fake {
            fail: Some("access denied".into()),
            ..Fake::default()
        });
        let e = SwitcherProvider::new(source, true)
            .search(&scoped(""))
            .await
            .unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::Failed);
        assert_eq!(e.message, "access denied");
    }

    #[tokio::test]
    async fn switch_closes_the_launcher() {
        let source = fake();
        let p = SwitcherProvider::new(source.clone(), true);
        let id = format!("{}-100", 0x1_0001);
        let out = p
            .execute(&id, "window.switch", &args(0x1_0001, 100))
            .await
            .unwrap();
        assert_eq!(out, ActionOutcome::closed());
        assert_eq!(*source.calls.lock(), [("switch", 0x1_0001, 100)]);
    }

    #[tokio::test]
    async fn close_keeps_the_launcher_open_and_refreshes() {
        for (german, text) in [
            (true, "Fenster wird geschlossen"),
            (false, "Closing the window"),
        ] {
            let source = fake();
            let p = SwitcherProvider::new(source.clone(), german);
            let id = format!("{}-200", 0x2_0002);
            let out = p
                .execute(&id, "window.close", &args(0x2_0002, 200))
                .await
                .unwrap();
            assert!(!out.close);
            assert!(out.refresh);
            assert_eq!(out.message.as_deref(), Some(text));
            assert_eq!(source.calls.lock()[0], ("close", 0x2_0002, 200));
            let left = p.search(&scoped("")).await.unwrap();
            assert_eq!(left.len(), 2);
        }
    }

    #[tokio::test]
    async fn bad_arguments_are_invalid() {
        let source = fake();
        let p = SwitcherProvider::new(source.clone(), true);
        let id = format!("{}-100", 0x1_0001);
        for bad in [
            Value::Null,
            json!({}),
            json!({ "hwnd": 0x1_0001 }),
            json!({ "pid": 100 }),
            json!({ "hwnd": "65537", "pid": 100 }),
            json!({ "hwnd": 0x1_0001, "pid": -1 }),
            json!({ "hwnd": 0x1_0001, "pid": u64::from(u32::MAX) + 1 }),
            json!({ "hwnd": 0, "pid": 100 }),
            json!({ "hwnd": 0x1_0001, "pid": 0 }),
            json!({ "hwnd": 1.5, "pid": 100 }),
        ] {
            for command in ["window.switch", "window.close"] {
                let e = p.execute(&id, command, &bad).await.unwrap_err();
                assert_eq!(e.kind, ProviderErrorKind::InvalidRequest, "{command} {bad}");
            }
        }
        // Arguments of another window, or an unknown action.
        let e = p
            .execute(&id, "window.close", &args(0x2_0002, 200))
            .await
            .unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::InvalidRequest);
        let e = p
            .execute(&id, "window.minimize", &args(0x1_0001, 100))
            .await
            .unwrap_err();
        assert_eq!(e.kind, ProviderErrorKind::InvalidRequest);
        assert!(source.calls.lock().is_empty());
    }

    #[tokio::test]
    async fn source_failures_are_reported() {
        let source = Arc::new(Fake {
            fail: Some("the window no longer exists".into()),
            ..Fake::default()
        });
        let p = SwitcherProvider::new(source, false);
        for command in ["window.switch", "window.close"] {
            let e = p.execute("7-8", command, &args(7, 8)).await.unwrap_err();
            assert_eq!(e.kind, ProviderErrorKind::Failed);
            assert_eq!(e.message, "the window no longer exists");
        }
    }

    #[tokio::test]
    async fn engine_neither_audits_nor_remembers_window_switches() {
        let history = Arc::new(History::in_memory(Duration::from_secs(86_400)).unwrap());
        let engine = Engine::new(
            Arc::new(scry_core::RecordingPlatform::default()),
            Some(history.clone()),
            EngineConfig {
                audit: true,
                ..EngineConfig::default()
            },
        );
        let source = fake();
        let switcher: Arc<dyn Provider> = Arc::new(SwitcherProvider::new(source.clone(), true));
        engine.set_providers(vec![switcher], &scry_config::Config::default().providers);
        let mut rx = engine.search("w ");
        let mut items = Vec::new();
        while let Some(update) = rx.recv().await {
            items = update.items;
            if update.done {
                break;
            }
        }
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].item.title, "notes.md - Visual Studio Code");
        assert_eq!(items[2].item.title, "Elevated thing");
        let id = items[0].item.id.clone();
        assert_eq!(id, format!("windows:{}-100", 0x1_0001));
        engine
            .execute(&id, "window.switch", None, "")
            .await
            .unwrap();
        assert_eq!(source.calls.lock().last(), Some(&("switch", 0x1_0001, 100)));
        assert!(history.audit_entries(10).unwrap().is_empty());
        assert!(history.recent(10).unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_closed_window_is_worded() {
        struct Gone;
        impl WindowSource for Gone {
            fn list(&self) -> Result<Vec<WindowEntry>, String> {
                Ok(Vec::new())
            }
            fn switch_to(&self, _: isize, _: u32) -> Result<(), String> {
                Err(WINDOW_GONE.to_owned())
            }
            fn close(&self, _: isize, _: u32) -> Result<(), String> {
                Err(WINDOW_GONE.to_owned())
            }
        }
        let p = SwitcherProvider::new(Arc::new(Gone), true);
        let e = p
            .execute("5-7", "window.switch", &json!({"hwnd": 5, "pid": 7}))
            .await
            .unwrap_err();
        assert_eq!(e.code.as_deref(), Some(WINDOW_GONE));
        assert_eq!(e.message, "Das Fenster ist inzwischen geschlossen");
    }
}
