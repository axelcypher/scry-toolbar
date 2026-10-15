//! The Obsidian search provider with a background index that follows changes in the vaults.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::{Mutex, RwLock};
use scry_config::Obsidian;
use scry_core::{
    Action, ActionKind, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderInfo, Query,
    Risk, Tone, async_trait,
};

use super::index::{Note, VaultIndex, apply, detect_vaults, index_vault, read_changes, vault_name};
use crate::web::encode;

/// Results of one query at most.
const MAX_RESULTS: usize = 200;
/// Notes listed for an empty query.
const RECENT: usize = 25;
/// More changed paths than this are not worth reading one by one: the vault is read again.
const MAX_INCREMENTAL: usize = 200;
/// Pause after the last file change before a vault is indexed again.
const SETTLE: Duration = Duration::from_millis(1500);

#[derive(Debug, Default)]
struct State {
    vaults: Vec<VaultIndex>,
    /// The first indexing pass is still running.
    loading: bool,
}

/// Searches notes of the configured and detected vaults.
pub struct ObsidianProvider {
    state: Arc<RwLock<State>>,
    german: bool,
    full_text: bool,
    configured: usize,
    _watchers: Mutex<Vec<RecommendedWatcher>>,
}

impl std::fmt::Debug for ObsidianProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ObsidianProvider")
            .field("vaults", &self.configured)
            .finish_non_exhaustive()
    }
}

impl ObsidianProvider {
    /// Starts indexing in the background. `appdata` is `%APPDATA%` (for vault detection).
    pub fn start(settings: &Obsidian, appdata: Option<PathBuf>, german: bool) -> Arc<Self> {
        let mut vaults: Vec<(String, PathBuf)> = settings
            .vaults
            .iter()
            .filter(|v| v.path.is_dir())
            .map(|v| {
                (
                    v.name.clone().unwrap_or_else(|| vault_name(&v.path)),
                    v.path.clone(),
                )
            })
            .collect();
        if settings.auto_detect
            && let Some(appdata) = appdata
        {
            for detected in detect_vaults(&appdata) {
                if !vaults.iter().any(|(_, p)| *p == detected.1) {
                    vaults.push(detected);
                }
            }
        }
        let state = Arc::new(RwLock::new(State {
            vaults: Vec::new(),
            loading: !vaults.is_empty(),
        }));
        let (tx, rx) = mpsc::channel::<(usize, Vec<PathBuf>)>();
        let mut watchers = Vec::new();
        for (i, (_, path)) in vaults.iter().enumerate() {
            let tx = tx.clone();
            let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                // Folder events count as well (a deleted or renamed folder takes its notes
                // along); Obsidian's own folders change all the time and never do.
                if let Ok(e) = res
                    && !matches!(e.kind, notify::EventKind::Access(_))
                {
                    let paths: Vec<PathBuf> = e
                        .paths
                        .into_iter()
                        .filter(|p| {
                            !p.components().any(|c| {
                                let c = c.as_os_str().to_string_lossy();
                                c == ".obsidian" || c == ".trash" || c == ".git"
                            })
                        })
                        .collect();
                    if !paths.is_empty() {
                        let _ = tx.send((i, paths));
                    }
                }
            })
            .and_then(|mut w| w.watch(path, RecursiveMode::Recursive).map(|()| w));
            match watcher {
                Ok(w) => watchers.push(w),
                Err(e) => {
                    tracing::warn!(vault = %path.display(), error = %e, "cannot watch the vault; changes appear after a restart")
                }
            }
        }
        drop(tx);
        let worker_state = state.clone();
        let exclude = settings.exclude_folders.clone();
        let full_text = settings.full_text;
        let configured = vaults.len();
        let spawned = std::thread::Builder::new()
            .name("scry-obsidian".to_owned())
            .spawn(move || {
                let started = Instant::now();
                let indexed: Vec<VaultIndex> = vaults
                    .iter()
                    .map(|(name, path)| index_vault(name, path, &exclude, full_text))
                    .collect();
                let notes: usize = indexed.iter().map(|v| v.notes.len()).sum();
                tracing::info!(
                    vaults = indexed.len(),
                    notes,
                    ms = started.elapsed().as_millis() as u64,
                    "Obsidian indexed"
                );
                {
                    let mut s = worker_state.write();
                    s.vaults = indexed;
                    s.loading = false;
                }
                // Once the files stop changing, read the changed notes again (the whole vault
                // only when folders changed or very many files did).
                while let Ok(first) = rx.recv() {
                    let mut dirty: Vec<(usize, Vec<PathBuf>)> = vec![first];
                    while let Ok((i, paths)) = rx.recv_timeout(SETTLE) {
                        match dirty.iter_mut().find(|(v, _)| *v == i) {
                            Some((_, all)) => all.extend(paths),
                            None => dirty.push((i, paths)),
                        }
                    }
                    for (i, paths) in dirty {
                        let Some((name, path)) = vaults.get(i) else {
                            continue;
                        };
                        let changes = (paths.len() <= MAX_INCREMENTAL)
                            .then(|| read_changes(path, &paths, &exclude, full_text))
                            .flatten();
                        match changes {
                            Some(changes) => {
                                if let Some(slot) = worker_state.write().vaults.get_mut(i) {
                                    apply(slot, changes);
                                }
                            }
                            None => {
                                let fresh = index_vault(name, path, &exclude, full_text);
                                if let Some(slot) = worker_state.write().vaults.get_mut(i) {
                                    *slot = fresh;
                                }
                            }
                        }
                    }
                }
            });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "cannot start the Obsidian indexer");
            state.write().loading = false;
        }
        Arc::new(Self {
            state,
            german,
            full_text,
            configured,
            _watchers: Mutex::new(watchers),
        })
    }

    /// For tests: a provider over a ready index.
    pub fn from_index(vaults: Vec<VaultIndex>, german: bool, full_text: bool) -> Self {
        let configured = vaults.len();
        Self {
            state: Arc::new(RwLock::new(State {
                vaults,
                loading: false,
            })),
            german,
            full_text,
            configured,
            _watchers: Mutex::new(Vec::new()),
        }
    }

    fn item(
        &self,
        vault: &VaultIndex,
        note: &Note,
        snippet: Option<String>,
        relevance: Option<f32>,
    ) -> Item {
        let de = self.german;
        let file = vault
            .path
            .join(note.rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        let without_ext = note.rel.strip_suffix(".md").unwrap_or(&note.rel);
        let uri = format!(
            "obsidian://open?vault={}&file={}",
            encode(&vault.name),
            encode(without_ext)
        );
        let location = if note.folder().is_empty() {
            vault.name.clone()
        } else {
            format!("{} › {}", vault.name, note.folder().replace('/', " › "))
        };
        let mut item = Item::new(format!("{}/{}", vault.name, note.rel), note.title.clone())
            .subtitle(snippet.unwrap_or(location))
            .icon(Icon::Builtin("note".to_owned()))
            .action(Action::new(
                "open",
                if de {
                    "In Obsidian öffnen"
                } else {
                    "Open in Obsidian"
                },
                Risk::Safe,
                ActionKind::Open { target: uri },
            ))
            .action(Action::copy(
                "copy-link",
                if de { "Link kopieren" } else { "Copy link" },
                format!(
                    "[[{}]]",
                    without_ext.rsplit('/').next().unwrap_or(without_ext)
                ),
            ))
            .action(Action::new(
                "reveal",
                if de {
                    "Im Explorer zeigen"
                } else {
                    "Show in Explorer"
                },
                Risk::Safe,
                ActionKind::Reveal { path: file.clone() },
            ))
            .action(Action::copy(
                "copy-path",
                if de { "Pfad kopieren" } else { "Copy path" },
                file.display().to_string(),
            ));
        for tag in note.tags.iter().take(3) {
            item = item.badge(Badge::new(format!("#{tag}"), Tone::Neutral));
        }
        item.keywords = note
            .aliases
            .iter()
            .cloned()
            .chain(note.tags.iter().map(|t| format!("#{t}")))
            .collect();
        if !note.body.is_empty() {
            item = item.preview(Preview::Markdown(note.body.chars().take(4000).collect()));
        }
        if let Some(r) = relevance {
            item = item.relevance(r);
        }
        item
    }
}

fn lower_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

/// A short excerpt of `body` around the first word found.
fn snippet(body: &str, word: &str) -> Option<String> {
    let lower = body.to_lowercase();
    let at = lower.find(word)?;
    // Map the byte offset of the lower-case text back to characters of the original.
    let char_at = lower[..at].chars().count();
    let chars: Vec<char> = body.chars().collect();
    let start = char_at.saturating_sub(40);
    let end = (char_at + word.chars().count() + 60).min(chars.len());
    let text: String = chars[start..end]
        .iter()
        .map(|c| if c.is_whitespace() { ' ' } else { *c })
        .collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        text,
        if end < chars.len() { "…" } else { "" }
    ))
}

#[async_trait]
impl Provider for ObsidianProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local("obsidian", "Obsidian")
            .keyword("o")
            .icon(Icon::Builtin("note".to_owned()))
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        let state = self.state.read();
        if state.vaults.is_empty() && !state.loading {
            if self.configured == 0 && query.keyword.is_some() {
                let msg = if self.german {
                    "Kein Obsidian-Vault gefunden: in den Einstellungen unter obsidian.vaults eintragen"
                } else {
                    "No Obsidian vault found: add one under obsidian.vaults in the settings"
                };
                return Err(ProviderError::config(msg));
            }
            return Ok(Vec::new());
        }
        let words = lower_words(&query.text);
        let mut out = Vec::new();
        if words.is_empty() {
            let mut recent: Vec<(&VaultIndex, &Note)> = state
                .vaults
                .iter()
                .flat_map(|v| v.notes.iter().map(move |n| (v, n)))
                .collect();
            recent.sort_by_key(|n| std::cmp::Reverse(n.1.modified));
            for (i, (v, n)) in recent.into_iter().take(RECENT).enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let r = 1.0 - i as f32 / 100.0;
                out.push(self.item(v, n, None, Some(r)));
            }
            return Ok(out);
        }
        for vault in &state.vaults {
            for note in &vault.notes {
                if out.len() >= MAX_RESULTS {
                    break;
                }
                let haystack = format!(
                    "{} {} {} {}",
                    note.title.to_lowercase(),
                    note.aliases.join(" ").to_lowercase(),
                    note.tags.join(" ").to_lowercase(),
                    note.rel.to_lowercase()
                );
                if words
                    .iter()
                    .all(|w| haystack.contains(w.trim_start_matches('#')))
                {
                    // Title, alias or tag match: the engine ranks it by fuzzy matching.
                    out.push(self.item(vault, note, None, None));
                } else if self.full_text && !note.body.is_empty() {
                    let body = note.body.to_lowercase();
                    if words.iter().all(|w| body.contains(w.as_str())) {
                        let excerpt = words.first().and_then(|w| snippet(&note.body, w));
                        out.push(self.item(vault, note, excerpt, Some(0.4)));
                    }
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn note(rel: &str, title: &str, body: &str, secs: u64) -> Note {
        Note {
            rel: rel.into(),
            title: title.into(),
            aliases: vec!["Scry".into()],
            tags: vec!["idee".into()],
            headings: vec![],
            body: body.into(),
            modified: UNIX_EPOCH + Duration::from_secs(secs),
        }
    }

    fn provider() -> ObsidianProvider {
        let vault = VaultIndex {
            name: "my vault".into(),
            path: PathBuf::from("C:/vault"),
            notes: vec![
                note(
                    "Ideen/Launcher.md",
                    "Launcher",
                    "Ein eigener Launcher für Windows mit Proxmox",
                    10,
                ),
                note(
                    "Homelab/Komodo.md",
                    "Komodo",
                    "Docker GitOps mit Proxmox und vm-docker-01",
                    20,
                ),
            ],
        };
        ObsidianProvider::from_index(vec![vault], true, true)
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("o {text}"),
            text: text.into(),
            keyword: Some("o".into()),
            generation: 1,
        }
    }

    #[tokio::test]
    async fn title_alias_tag_and_full_text_matches() {
        let p = provider();
        let titles = |items: &[Item]| items.iter().map(|i| i.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&p.search(&q("launch")).await.unwrap()), ["Launcher"]);
        assert_eq!(p.search(&q("scry")).await.unwrap().len(), 2, "alias");
        assert_eq!(p.search(&q("#idee")).await.unwrap().len(), 2, "tag");
        let full = p.search(&q("gitops")).await.unwrap();
        assert_eq!(titles(&full), ["Komodo"]);
        assert_eq!(full[0].relevance, Some(0.4));
        assert!(
            full[0].subtitle.as_deref().unwrap().contains("GitOps"),
            "{:?}",
            full[0].subtitle
        );
    }

    #[tokio::test]
    async fn empty_query_lists_recent_notes_first() {
        let items = provider().search(&q("")).await.unwrap();
        assert_eq!(items[0].title, "Komodo");
    }

    #[tokio::test]
    async fn actions_and_links() {
        let items = provider().search(&q("launcher")).await.unwrap();
        let it = &items[0];
        assert_eq!(it.id, "my vault/Ideen/Launcher.md");
        assert_eq!(
            it.actions[0].kind,
            ActionKind::Open {
                target: "obsidian://open?vault=my%20vault&file=Ideen%2FLauncher".into()
            }
        );
        assert_eq!(
            it.actions[1].kind,
            ActionKind::Copy {
                text: "[[Launcher]]".into()
            }
        );
        assert!(matches!(&it.preview, Some(Preview::Markdown(m)) if m.contains("Proxmox")));
        assert_eq!(it.subtitle.as_deref(), Some("my vault › Ideen"));
    }

    #[tokio::test]
    async fn no_vault_explains_itself_when_asked_directly() {
        let p = ObsidianProvider::from_index(vec![], false, true);
        assert!(p.search(&q("x")).await.is_err());
        let global = Query::new("x", 1);
        assert!(p.search(&global).await.unwrap().is_empty());
    }

    #[test]
    fn snippets() {
        assert_eq!(
            snippet("short text here", "text").as_deref(),
            Some("short text here")
        );
        let long = format!("{} Ziel {}", "a ".repeat(60), "b ".repeat(60));
        let s = snippet(&long, "ziel").unwrap();
        assert!(
            s.starts_with('…') && s.ends_with('…') && s.contains("Ziel"),
            "{s}"
        );
    }
}
