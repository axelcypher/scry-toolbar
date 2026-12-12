//! Built-in providers: Scry's own commands (`>`) and the keyword help (`?`).

use std::sync::Arc;

use parking_lot::RwLock;
use scry_core::{
    Action, ActionKind, ActionOutcome, Icon, Item, Provider, ProviderError, ProviderInfo,
    ProviderSummary, Query, Risk, async_trait,
};

use crate::commands_app::AppCommand;

/// Runs an application command (the app passes `run_app_command`; tests record the calls).
pub type Runner = Box<dyn Fn(AppCommand) -> Result<ActionOutcome, String> + Send + Sync>;

/// German or English text.
fn tr(lang: &str, de: &'static str, en: &'static str) -> &'static str {
    if lang == "de" { de } else { en }
}

/// Scry's own commands: settings, reload, folders, history, quit. They change no system, so they
/// are not recorded in the audit log.
pub struct CommandsProvider {
    run: Runner,
    language: &'static str,
    config_file: String,
    log_dir: String,
    config_dir: String,
}

impl CommandsProvider {
    pub fn new(run: Runner, language: &'static str, paths: &scry_common::Paths) -> Self {
        Self {
            run,
            language,
            config_file: paths.config_file().display().to_string(),
            log_dir: paths.log_dir.display().to_string(),
            config_dir: paths.config_dir.display().to_string(),
        }
    }

    fn items(&self) -> Vec<Item> {
        let l = self.language;
        let invoke = |id: &str, title: &str, risk: Risk| {
            Action::new(
                "run",
                title.to_owned(),
                risk,
                ActionKind::Invoke {
                    command: id.to_owned(),
                    args: serde_json::Value::Null,
                },
            )
        };
        let item = |id: &str, title: &str, subtitle: &str, icon: &str, keywords: &[&str]| {
            let mut it = Item::new(id, title)
                .subtitle(subtitle)
                .icon(Icon::Builtin(icon.to_owned()));
            it.keywords = keywords.iter().map(|k| (*k).to_owned()).collect();
            it
        };
        vec![
            item(
                "settings",
                tr(l, "Einstellungen", "Settings"),
                tr(l, "Scry konfigurieren", "Configure Scry"),
                "settings",
                &["settings", "einstellungen", "preferences", "options"],
            )
            .action(invoke("settings", tr(l, "Öffnen", "Open"), Risk::Safe)),
            item(
                "reload",
                tr(l, "Konfiguration neu laden", "Reload configuration"),
                "scry.toml",
                "refresh",
                &["reload", "neu laden"],
            )
            .action(invoke("reload", tr(l, "Neu laden", "Reload"), Risk::Safe)),
            item(
                "config-file",
                tr(l, "Konfigurationsdatei öffnen", "Open configuration file"),
                &self.config_file,
                "file",
                &["config", "toml"],
            )
            .action(Action::open(self.config_file.clone()))
            .action(Action::new(
                "reveal",
                tr(l, "Im Explorer zeigen", "Show in Explorer"),
                Risk::Safe,
                ActionKind::Reveal {
                    path: self.config_file.clone().into(),
                },
            )),
            item(
                "config-folder",
                tr(
                    l,
                    "Konfigurationsordner öffnen",
                    "Open configuration folder",
                ),
                &self.config_dir,
                "folder",
                &["config"],
            )
            .action(Action::open(self.config_dir.clone())),
            item(
                "logs",
                tr(l, "Protokolle öffnen", "Open logs"),
                &self.log_dir,
                "folder",
                &["logs", "protokolle"],
            )
            .action(Action::open(self.log_dir.clone())),
            item(
                "audit",
                tr(l, "Audit-Log anzeigen", "Show audit log"),
                tr(l, "Ausgeführte Aktionen", "Actions that changed systems"),
                "list",
                &["audit", "log"],
            )
            .action(invoke("audit", tr(l, "Öffnen", "Open"), Risk::Safe)),
            item(
                "clear-history",
                tr(l, "Verlauf löschen", "Clear history"),
                tr(
                    l,
                    "Zuletzt verwendet und Rangfolge zurücksetzen",
                    "Reset recent results and ranking",
                ),
                "trash",
                &["history", "verlauf"],
            )
            .action(invoke(
                "clear-history",
                tr(l, "Löschen", "Clear"),
                Risk::Change,
            )),
            item(
                "quit",
                tr(l, "Scry beenden", "Quit Scry"),
                tr(
                    l,
                    "Hotkey und Statusanzeige stoppen",
                    "Stops the hotkey and status updates",
                ),
                "power",
                &["quit", "exit", "beenden"],
            )
            .action(invoke("quit", tr(l, "Beenden", "Quit"), Risk::Change)),
        ]
    }
}

#[async_trait]
impl Provider for CommandsProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local("scry", "Scry")
            .changes(true)
            .keyword(">")
            .weight(0.9)
            .icon(Icon::Builtin("scry".to_owned()))
            .unaudited()
    }

    async fn search(&self, _query: &Query) -> Result<Vec<Item>, ProviderError> {
        Ok(self.items())
    }

    async fn execute(
        &self,
        _item: &str,
        command: &str,
        _args: &serde_json::Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let cmd = match command {
            "settings" => AppCommand::Settings(None),
            "audit" => AppCommand::Settings(Some("audit".to_owned())),
            "reload" => AppCommand::Reload,
            "clear-history" => AppCommand::ClearHistory,
            "quit" => AppCommand::Quit,
            other => return Err(ProviderError::invalid(format!("unknown command {other:?}"))),
        };
        (self.run)(cmd).map_err(ProviderError::failed)
    }
}

/// Lists the keywords of every provider (`?`).
pub struct HelpProvider {
    providers: Arc<RwLock<Vec<ProviderSummary>>>,
    language: &'static str,
}

impl HelpProvider {
    pub fn new(providers: Arc<RwLock<Vec<ProviderSummary>>>, language: &'static str) -> Self {
        Self {
            providers,
            language,
        }
    }
}

#[async_trait]
impl Provider for HelpProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local("help", tr(self.language, "Hilfe", "Help"))
            .keyword("?")
            .global(false)
    }

    async fn search(&self, _query: &Query) -> Result<Vec<Item>, ProviderError> {
        let l = self.language;
        let mut items: Vec<Item> = self
            .providers
            .read()
            .iter()
            .filter(|p| p.enabled && p.info.id != "help")
            .filter_map(|p| {
                let keyword = p.keyword.clone()?;
                let fill = if scry_core::query::is_symbol_keyword(&keyword) {
                    keyword.clone()
                } else {
                    format!("{keyword} ")
                };
                let scope = if p.global {
                    tr(l, "auch ohne Keyword", "also without keyword")
                } else {
                    tr(l, "nur mit Keyword", "keyword only")
                };
                Some(
                    Item::new(
                        format!("kw/{}", p.info.id),
                        format!("{keyword}  {}", p.info.name),
                    )
                    .subtitle(scope)
                    .keyword(p.info.name.clone())
                    .icon(
                        p.info
                            .icon
                            .clone()
                            .unwrap_or(Icon::Builtin("search".to_owned())),
                    )
                    .action(Action::new(
                        "use",
                        tr(l, "Verwenden", "Use"),
                        Risk::Safe,
                        ActionKind::SetQuery { text: fill },
                    )),
                )
            })
            .collect();
        items.sort_by(|a, b| a.title.cmp(&b.title));
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;
    use scry_core::ProviderInfo;

    fn paths() -> scry_common::Paths {
        scry_common::Paths {
            config_dir: "C:/cfg".into(),
            data_dir: "C:/data".into(),
            cache_dir: "C:/cache".into(),
            log_dir: "C:/logs".into(),
            credentials_dir: "C:/cred".into(),
        }
    }

    fn commands(lang: &'static str) -> (CommandsProvider, Arc<Mutex<Vec<AppCommand>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = seen.clone();
        let p = CommandsProvider::new(
            Box::new(move |cmd| {
                record.lock().push(cmd);
                Ok(ActionOutcome::closed())
            }),
            lang,
            &paths(),
        );
        (p, seen)
    }

    #[tokio::test]
    async fn commands_map_to_application_commands() {
        let (p, seen) = commands("de");
        assert!(!p.info().audit, "own commands stay out of the audit log");
        let items = p.search(&Query::new("", 1)).await.unwrap();
        assert!(items.iter().any(|i| i.title == "Einstellungen"));
        for (cmd, expected) in [
            ("settings", AppCommand::Settings(None)),
            ("audit", AppCommand::Settings(Some("audit".into()))),
            ("reload", AppCommand::Reload),
            ("clear-history", AppCommand::ClearHistory),
            ("quit", AppCommand::Quit),
        ] {
            p.execute("x", cmd, &serde_json::Value::Null).await.unwrap();
            assert_eq!(seen.lock().last(), Some(&expected));
        }
        assert!(
            p.execute("x", "format-c", &serde_json::Value::Null)
                .await
                .is_err()
        );
        let (en, _) = commands("en");
        let items = en.search(&Query::new("", 1)).await.unwrap();
        assert!(items.iter().any(|i| i.title == "Settings"));
        // Every item can be run.
        assert!(items.iter().all(|i| !i.actions.is_empty()));
    }

    fn summary(id: &str, keyword: Option<&str>, enabled: bool, global: bool) -> ProviderSummary {
        ProviderSummary {
            info: ProviderInfo::local(id, id.to_uppercase()),
            enabled,
            global,
            keyword: keyword.map(str::to_owned),
            weight: 1.0,
            max_results: 50,
        }
    }

    #[tokio::test]
    async fn help_lists_keywords_of_enabled_providers() {
        let list = Arc::new(RwLock::new(vec![
            summary("px", Some("px"), true, true),
            summary("calc", Some("="), true, false),
            summary("off", Some("off"), false, true),
            summary("nokw", None, true, true),
            summary("help", Some("?"), true, false),
        ]));
        let help = HelpProvider::new(list, "en");
        let items = help.search(&Query::new("", 1)).await.unwrap();
        let titles: Vec<_> = items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["=  CALC", "px  PX"]);
        // Word keywords get a space, symbols do not.
        assert_eq!(
            items[0].actions[0].kind,
            ActionKind::SetQuery { text: "=".into() }
        );
        assert_eq!(
            items[1].actions[0].kind,
            ActionKind::SetQuery { text: "px ".into() }
        );
        assert_eq!(items[0].subtitle.as_deref(), Some("keyword only"));
    }
}
