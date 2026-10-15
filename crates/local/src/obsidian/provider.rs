//! The Obsidian search provider with a background index that follows changes in the vaults.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::RwLock;
use scry_config::Obsidian;
use scry_core::{
    Action, ActionKind, Badge, Icon, Item, Preview, Provider, ProviderError, ProviderErrorKind,
    ProviderInfo, Query, Risk, Tone, async_trait,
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
/// How often vault folders that could not be reached (a share that is offline) are tried again.
const RETRY: Duration = Duration::from_secs(60);
/// How often the indexer looks whether its provider is still in use.
const TICK: Duration = Duration::from_secs(2);
/// Notes searched between two looks at whether a newer query replaced this one.
const CHECK_EVERY: usize = 512;

#[derive(Debug, Default)]
struct State {
    vaults: Vec<VaultIndex>,
    /// The vaults are still being looked for and read for the first time.
    loading: bool,
    /// Vault folders that could not be reached; tried again every minute.
    missing: Vec<PathBuf>,
}

/// Searches notes of the configured and detected vaults.
pub struct ObsidianProvider {
    state: Arc<RwLock<State>>,
    german: bool,
    full_text: bool,
    /// Generation of the newest query: a search of an older one stops early.
    latest: Arc<AtomicU64>,
}

impl std::fmt::Debug for ObsidianProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ObsidianProvider")
            .field("vaults", &self.state.read().vaults.len())
            .finish_non_exhaustive()
    }
}

impl ObsidianProvider {
    /// Starts indexing in the background and returns at once. `appdata` is `%APPDATA%` (for vault
    /// detection).
    ///
    /// Everything that touches the file system runs on the indexer's thread: checking a folder on
    /// a share that is offline takes about 20 seconds.
    pub fn start(settings: &Obsidian, appdata: Option<PathBuf>, german: bool) -> Arc<Self> {
        let state = Arc::new(RwLock::new(State {
            loading: true,
            ..State::default()
        }));
        let indexer = Indexer {
            state: Arc::downgrade(&state),
            configured: settings
                .vaults
                .iter()
                .map(|v| {
                    (
                        v.name.clone().unwrap_or_else(|| vault_name(&v.path)),
                        v.path.clone(),
                    )
                })
                .collect(),
            appdata: appdata.filter(|_| settings.auto_detect),
            exclude: settings.exclude_folders.clone(),
            full_text: settings.full_text,
        };
        let spawned = std::thread::Builder::new()
            .name("scry-obsidian".to_owned())
            .spawn(move || indexer.run());
        if let Err(e) = spawned {
            tracing::error!(error = %e, "cannot start the Obsidian indexer");
            state.write().loading = false;
        }
        Arc::new(Self {
            state,
            german,
            full_text: settings.full_text,
            latest: Arc::default(),
        })
    }

    /// For tests: a provider over a ready index.
    pub fn from_index(vaults: Vec<VaultIndex>, german: bool, full_text: bool) -> Self {
        Self {
            state: Arc::new(RwLock::new(State {
                vaults,
                ..State::default()
            })),
            german,
            full_text,
            latest: Arc::default(),
        }
    }

    /// Whether the first indexing pass is done (for tests and status displays).
    pub fn is_ready(&self) -> bool {
        !self.state.read().loading
    }

    /// Vault folders that could not be reached and are tried again.
    pub fn missing(&self) -> Vec<PathBuf> {
        self.state.read().missing.clone()
    }

    /// The indexed vaults: name, folder and number of notes.
    pub fn vaults(&self) -> Vec<(String, PathBuf, usize)> {
        self.state
            .read()
            .vaults
            .iter()
            .map(|v| (v.name.clone(), v.path.clone(), v.notes.len()))
            .collect()
    }
}

/// The indexer thread: finds the vaults, reads them, follows their changes and tries unreachable
/// ones again. It ends when the provider is dropped.
///
/// Whether a vault folder can be reached is asked on a short-lived thread per vault, which reports
/// back through the same channel as the file watchers: a share that is offline (about 20 seconds
/// until Windows gives up) holds up neither the other vaults nor the following of changes.
struct Indexer {
    state: Weak<RwLock<State>>,
    configured: Vec<(String, PathBuf)>,
    appdata: Option<PathBuf>,
    exclude: Vec<String>,
    full_text: bool,
}

/// What the indexer thread waits for.
#[derive(Debug)]
enum Event {
    /// Paths that changed in the vault with this root.
    Changed(PathBuf, Vec<PathBuf>),
    /// The answer whether a vault folder can be reached.
    Checked {
        name: String,
        path: PathBuf,
        reachable: bool,
    },
}

/// Changes are applied at the latest this long after the first one, even if files keep changing.
const MAX_SETTLE: Duration = Duration::from_secs(10);

/// What the indexer thread keeps between events.
#[derive(Default)]
struct Run {
    /// Vaults that are indexed and watched.
    active: Vec<(String, PathBuf)>,
    /// Vaults that could not be reached; tried again every minute.
    missing: Vec<(String, PathBuf)>,
    /// Folders whose check is running.
    checking: Vec<PathBuf>,
    /// The first round of checks is still running.
    first_round: bool,
    /// The watchers live as long as the thread.
    watchers: Vec<RecommendedWatcher>,
    /// Changes not read yet, per vault root, and when the first and last of them came.
    dirty: Vec<(PathBuf, Vec<PathBuf>)>,
    dirty_since: Option<(Instant, Instant)>,
}

impl Indexer {
    fn run(self) {
        let started = Instant::now();
        // Each folder once, whether configured twice or also detected (Windows paths compare
        // without case).
        let mut wanted: Vec<(String, PathBuf)> = Vec::new();
        let detected = self
            .appdata
            .as_deref()
            .map(detect_vaults)
            .unwrap_or_default();
        for (name, path) in self.configured.iter().cloned().chain(detected) {
            if !wanted.iter().any(|(_, p)| same_folder(p, &path)) {
                wanted.push((name, path));
            }
        }
        let (tx, rx) = mpsc::channel::<Event>();
        let mut run = Run {
            first_round: true,
            ..Run::default()
        };
        for (name, path) in wanted {
            check(name, path, &tx, &mut run.checking);
        }
        self.publish(&mut run);
        let mut next_retry = Instant::now() + RETRY;
        loop {
            match rx.recv_timeout(TICK) {
                Ok(Event::Changed(root, paths)) => {
                    match run.dirty.iter_mut().find(|(r, _)| *r == root) {
                        Some((_, all)) => all.extend(paths),
                        None => run.dirty.push((root, paths)),
                    }
                    let now = Instant::now();
                    let first = run.dirty_since.map_or(now, |(first, _)| first);
                    run.dirty_since = Some((first, now));
                }
                Ok(Event::Checked {
                    name,
                    path,
                    reachable,
                }) => {
                    run.checking.retain(|p| *p != path);
                    run.missing.retain(|(_, p)| *p != path);
                    if reachable {
                        if let Some(w) = watch(&path, tx.clone()) {
                            run.watchers.push(w);
                        }
                        let index = index_vault(&name, &path, &self.exclude, self.full_text);
                        match self.state.upgrade() {
                            Some(state) => state.write().vaults.push(index),
                            None => return,
                        }
                        run.active.push((name, path));
                    } else {
                        run.missing.push((name, path));
                    }
                    if run.first_round && run.checking.is_empty() {
                        run.first_round = false;
                        tracing::info!(
                            vaults = run.active.len(),
                            unreachable = run.missing.len(),
                            ms = started.elapsed().as_millis() as u64,
                            "Obsidian indexed"
                        );
                    }
                    self.publish(&mut run);
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
            }
            if run.dirty_since.is_some_and(|(first, last)| {
                last.elapsed() >= SETTLE || first.elapsed() >= MAX_SETTLE
            }) {
                run.dirty_since = None;
                if !self.follow(std::mem::take(&mut run.dirty), &run.active) {
                    return;
                }
            }
            if self.state.strong_count() == 0 {
                return;
            }
            if !run.missing.is_empty() && run.checking.is_empty() && Instant::now() >= next_retry {
                tracing::debug!(
                    vaults = run.missing.len(),
                    "trying unreachable vaults again"
                );
                for (name, path) in run.missing.clone() {
                    check(name, path, &tx, &mut run.checking);
                }
                next_retry = Instant::now() + RETRY;
            }
        }
    }

    /// Shows the unreachable vaults and whether the first round is still running.
    fn publish(&self, run: &mut Run) {
        if let Some(state) = self.state.upgrade() {
            let mut s = state.write();
            s.missing = run.missing.iter().map(|(_, p)| p.clone()).collect();
            s.loading = run.first_round && !run.checking.is_empty();
            if s.loading {
                return;
            }
            run.first_round = false;
        }
    }

    /// Reads the changed notes again (the whole vault only when folders appeared or very many
    /// files changed). `false` when the provider is gone.
    fn follow(&self, dirty: Vec<(PathBuf, Vec<PathBuf>)>, active: &[(String, PathBuf)]) -> bool {
        for (root, paths) in dirty {
            let Some((name, path)) = active.iter().find(|(_, p)| *p == root) else {
                continue;
            };
            // Reading happens before the index is locked; putting it in is quick.
            let changes = (paths.len() <= MAX_INCREMENTAL)
                .then(|| read_changes(path, &paths, &self.exclude, self.full_text))
                .flatten()
                .ok_or_else(|| index_vault(name, path, &self.exclude, self.full_text));
            let Some(state) = self.state.upgrade() else {
                return false;
            };
            let mut s = state.write();
            let Some(slot) = s.vaults.iter_mut().find(|v| v.path == root) else {
                continue;
            };
            match changes {
                Ok(changes) => apply(slot, changes),
                Err(fresh) => *slot = fresh,
            }
        }
        true
    }
}

/// Whether two paths name the same folder: Windows compares without case, and a trailing
/// separator does not count.
fn same_folder(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// Asks on a thread of its own whether `path` can be reached; the answer comes as
/// [`Event::Checked`].
fn check(name: String, path: PathBuf, tx: &Sender<Event>, checking: &mut Vec<PathBuf>) {
    checking.push(path.clone());
    let reply = tx.clone();
    let (n, p) = (name.clone(), path.clone());
    let spawned = std::thread::Builder::new()
        .name("scry-obsidian-check".to_owned())
        .spawn(move || {
            let reachable = p.is_dir();
            let _ = reply.send(Event::Checked {
                name: n,
                path: p,
                reachable,
            });
        });
    if spawned.is_err() {
        let _ = tx.send(Event::Checked {
            name,
            path,
            reachable: false,
        });
    }
}

/// Watches a vault; events are sent with the vault's root.
fn watch(root: &Path, tx: Sender<Event>) -> Option<RecommendedWatcher> {
    let vault = root.to_path_buf();
    let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        // Folder events count as well (a deleted or renamed folder takes its notes along);
        // Obsidian's own folders change all the time and never do.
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
                let _ = tx.send(Event::Changed(vault.clone(), paths));
            }
        }
    })
    .and_then(|mut w| w.watch(root, RecursiveMode::Recursive).map(|()| w));
    match watcher {
        Ok(w) => Some(w),
        Err(e) => {
            tracing::warn!(vault = %root.display(), error = %e, "cannot watch the vault; changes appear after a restart");
            None
        }
    }
}

fn item(
    vault: &VaultIndex,
    note: &Note,
    snippet: Option<String>,
    relevance: Option<f32>,
    de: bool,
) -> Item {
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

fn lower_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

/// A short excerpt of `body` around the first place of `word` in `lower` (the lower-case body).
fn snippet(body: &str, lower: &str, word: &str) -> Option<String> {
    let at = lower.find(word)?;
    // Lower-casing can make a character longer ("İ" becomes two), so the position is counted
    // again over the original characters.
    let chars: Vec<char> = body.chars().collect();
    let mut offset = 0;
    let char_at = chars
        .iter()
        .position(|c| {
            let here = offset;
            offset += c.to_lowercase().map(char::len_utf8).sum::<usize>();
            here >= at
        })
        .unwrap_or(chars.len());
    let start = char_at.saturating_sub(40);
    let end = (char_at + word.chars().count() + 60)
        .min(chars.len())
        .max(start);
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

fn unreachable(missing: &[PathBuf], de: bool) -> ProviderError {
    let list = missing
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let msg = if de {
        format!("Vault nicht erreichbar: {list} (wird jede Minute erneut versucht)")
    } else {
        format!("Vault not reachable: {list} (tried again every minute)")
    };
    ProviderError::new(ProviderErrorKind::Unavailable, msg).with_code("vault-unreachable")
}

fn indexing(de: bool) -> ProviderError {
    let msg = if de {
        "Obsidian-Vaults werden noch indexiert …"
    } else {
        "Obsidian vaults are still being indexed …"
    };
    ProviderError::new(ProviderErrorKind::Unavailable, msg).with_code("indexing")
}

/// The search itself, on a blocking thread: with full text it goes over every note.
fn search_notes(
    state: &State,
    query: &Query,
    de: bool,
    full_text: bool,
    latest: &AtomicU64,
) -> Result<Vec<Item>, ProviderError> {
    let asked = query.keyword.is_some();
    if state.vaults.is_empty() {
        if !asked {
            return Ok(Vec::new());
        }
        if state.loading {
            return Err(indexing(de));
        }
        if !state.missing.is_empty() {
            return Err(unreachable(&state.missing, de));
        }
        let msg = if de {
            "Kein Obsidian-Vault gefunden: in den Einstellungen unter obsidian.vaults eintragen"
        } else {
            "No Obsidian vault found: add one under obsidian.vaults in the settings"
        };
        return Err(ProviderError::config(msg));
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
            out.push(item(v, n, None, Some(r), de));
        }
        return Ok(out);
    }
    let notes = state
        .vaults
        .iter()
        .flat_map(|v| v.notes.iter().map(move |n| (v, n)));
    for (i, (vault, note)) in notes.enumerate() {
        if out.len() >= MAX_RESULTS {
            break;
        }
        if i % CHECK_EVERY == 0 && latest.load(Ordering::Relaxed) > query.generation {
            // The user typed on; nobody waits for these results any more.
            return Ok(Vec::new());
        }
        let lower = note.lower();
        if words
            .iter()
            .all(|w| lower.meta.contains(w.trim_start_matches('#')))
        {
            // Title, alias or tag match: the engine ranks it by fuzzy matching.
            out.push(item(vault, note, None, None, de));
        } else if full_text
            && !lower.body.is_empty()
            && words.iter().all(|w| lower.body.contains(w.as_str()))
        {
            let excerpt = words
                .first()
                .and_then(|w| snippet(&note.body, &lower.body, w));
            out.push(item(vault, note, excerpt, Some(0.4), de));
        }
    }
    if out.is_empty() && asked && !state.missing.is_empty() {
        return Err(unreachable(&state.missing, de));
    }
    if out.is_empty() && asked && state.loading {
        // Other vaults (a share that answers slowly) are still being looked at.
        return Err(indexing(de));
    }
    Ok(out)
}

#[async_trait]
impl Provider for ObsidianProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local("obsidian", "Obsidian")
            .keyword("o")
            .icon(Icon::Builtin("note".to_owned()))
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        self.latest.fetch_max(query.generation, Ordering::Relaxed);
        let state = self.state.clone();
        let latest = self.latest.clone();
        let query = query.clone();
        let (de, full_text) = (self.german, self.full_text);
        tokio::task::spawn_blocking(move || {
            search_notes(&state.read(), &query, de, full_text, &latest)
        })
        .await
        .map_err(|e| ProviderError::failed(format!("Obsidian search failed: {e}")))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn note(rel: &str, title: &str, body: &str, secs: u64) -> Note {
        Note::new(
            rel.into(),
            title.into(),
            vec!["Scry".into()],
            vec!["idee".into()],
            vec![],
            body.into(),
            UNIX_EPOCH + Duration::from_secs(secs),
        )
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

    #[tokio::test]
    async fn a_newer_query_stops_an_older_search() {
        let p = provider();
        p.latest.store(5, Ordering::Relaxed);
        assert!(p.search(&q("launcher")).await.unwrap().is_empty());
        let newer = Query {
            generation: 6,
            ..q("launcher")
        };
        assert_eq!(p.search(&newer).await.unwrap().len(), 1);
    }

    #[test]
    fn the_same_folder_in_other_spellings() {
        assert!(same_folder(
            Path::new(r"C:\Notes\Vault"),
            Path::new("c:/notes/vault/")
        ));
        assert!(!same_folder(
            Path::new(r"C:\Notes\Vault"),
            Path::new(r"C:\Notes\Vault 2")
        ));
    }

    #[tokio::test]
    async fn the_search_says_when_vaults_are_still_being_read() {
        let p = ObsidianProvider::from_index(vec![], true, true);
        p.state.write().loading = true;
        let err = p.search(&q("x")).await.unwrap_err();
        assert_eq!(err.code.as_deref(), Some("indexing"));
        // Some vaults are there already: the hint comes when nothing of them matches.
        let p = provider();
        p.state.write().loading = true;
        assert_eq!(p.search(&q("launcher")).await.unwrap().len(), 1);
        let err = p.search(&q("nothing-like-this")).await.unwrap_err();
        assert_eq!(err.code.as_deref(), Some("indexing"));
    }

    #[test]
    fn snippets() {
        let s = |body: &str, word: &str| snippet(body, &body.to_lowercase(), word);
        assert_eq!(
            s("short text here", "text").as_deref(),
            Some("short text here")
        );
        let long = format!("{} Ziel {}", "a ".repeat(60), "b ".repeat(60));
        let x = s(&long, "ziel").unwrap();
        assert!(
            x.starts_with('…') && x.ends_with('…') && x.contains("Ziel"),
            "{x}"
        );
        // Characters that grow when lower-cased keep the excerpt in place.
        let grown = format!("{} Ziel", "İ".repeat(100));
        let x = s(&grown, "ziel").unwrap();
        assert!(x.ends_with("Ziel"), "{x}");
    }

    #[test]
    fn an_unreachable_vault_neither_blocks_the_start_nor_stays_silent() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Obsidian {
            auto_detect: false,
            vaults: vec![scry_config::ObsidianVault {
                path: dir.path().join("not there yet"),
                name: None,
            }],
            ..Obsidian::default()
        };
        let p = ObsidianProvider::start(&settings, None, false);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !p.is_ready() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(p.missing(), [dir.path().join("not there yet")]);
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let err = rt.block_on(p.search(&q("x"))).unwrap_err();
        assert_eq!(err.code.as_deref(), Some("vault-unreachable"));
        assert!(err.message.contains("not there yet"), "{}", err.message);
    }
}
