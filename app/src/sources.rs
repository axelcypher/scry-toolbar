//! The local sources (calculator, web search, applications, Obsidian, …) for the current
//! configuration.
//!
//! Sources with a background index (Obsidian notes, the application list) are expensive to
//! start, so they are kept across reloads and only rebuilt when their own settings or the
//! language change; a theme change does not re-index a vault. Reloading on request (`>reload`,
//! the tray) rebuilds them as well: new vaults and programs are found then.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use scry_config::Config;
use scry_core::Provider;
use scry_local::calc::Locale;
use scry_local::{
    AppsProvider, CalcProvider, EverythingIndex, FilesProvider, ObsidianProvider, SwitcherProvider,
    SystemProvider, WinSystem, WinWindows, web_providers,
};

/// A value built for a key, reused while the key stays the same.
#[derive(Debug)]
pub struct Cached<K, V> {
    slot: Option<(K, V)>,
}

impl<K: PartialEq, V: Clone> Cached<K, V> {
    pub const fn new() -> Self {
        Self { slot: None }
    }

    /// The value for `key`, built with `make` if the key changed.
    pub fn get(&mut self, key: K, make: impl FnOnce() -> V) -> V {
        match &self.slot {
            Some((k, v)) if *k == key => v.clone(),
            _ => {
                let v = make();
                self.slot = Some((key, v.clone()));
                v
            }
        }
    }

    /// Forgets the value: the next [`Cached::get`] builds it again.
    pub fn clear(&mut self) {
        self.slot = None;
    }

    /// The value built last, if any.
    pub fn current(&self) -> Option<&V> {
        self.slot.as_ref().map(|(_, v)| v)
    }
}

impl<K: PartialEq, V: Clone> Default for Cached<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

/// Long-lived local sources.
#[derive(Default)]
pub struct LocalSources {
    obsidian: Cached<(scry_config::Obsidian, bool), Arc<ObsidianProvider>>,
    apps: Cached<(scry_config::Apps, bool), Arc<AppsProvider>>,
    /// The connection to Everything (its reply thread) outlives reloads.
    everything: Option<Arc<EverythingIndex>>,
}

impl LocalSources {
    /// Drops the indexes, so the next reload reads vaults and programs again (the connection to
    /// Everything stays).
    pub fn forget(&mut self) {
        self.obsidian.clear();
        self.apps.clear();
    }

    /// The running indexes (for [`status`], which then works without the lock).
    pub fn indexes(&self) -> (Option<Arc<ObsidianProvider>>, Option<Arc<AppsProvider>>) {
        (
            self.obsidian.current().cloned(),
            self.apps.current().cloned(),
        )
    }
}

/// What the local sources found, for the "local sources" page of the settings.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LocalStatus {
    pub everything: EverythingStatus,
    pub obsidian: ObsidianStatus,
    pub apps: AppsStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct EverythingStatus {
    pub running: bool,
    /// The Everything.exe Scry would start, if one was found.
    pub program: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ObsidianStatus {
    /// The vaults are still being read for the first time.
    pub indexing: bool,
    pub vaults: Vec<VaultStatus>,
    /// Vault folders that cannot be reached (tried again every minute).
    pub unreachable: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct VaultStatus {
    pub name: String,
    pub path: String,
    pub notes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AppsStatus {
    /// The list is still being read for the first time.
    pub reading: bool,
    pub count: usize,
}

/// The status of the local sources; `running` says whether Everything answers.
pub fn status(
    obsidian: Option<&ObsidianProvider>,
    apps: Option<&AppsProvider>,
    running: bool,
    everything: Option<&Path>,
) -> LocalStatus {
    let apps_count = apps.and_then(AppsProvider::count);
    LocalStatus {
        everything: EverythingStatus {
            running,
            program: everything.map(|p| p.display().to_string()),
        },
        obsidian: ObsidianStatus {
            indexing: obsidian.is_some_and(|o| !o.is_ready()),
            vaults: obsidian
                .map(ObsidianProvider::vaults)
                .unwrap_or_default()
                .into_iter()
                .map(|(name, path, notes)| VaultStatus {
                    name,
                    path: path.display().to_string(),
                    notes,
                })
                .collect(),
            unreachable: obsidian
                .map(ObsidianProvider::missing)
                .unwrap_or_default()
                .iter()
                .map(|p| p.display().to_string())
                .collect(),
        },
        apps: AppsStatus {
            reading: apps.is_some() && apps_count.is_none(),
            count: apps_count.unwrap_or(0),
        },
    }
}

impl std::fmt::Debug for LocalSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalSources").finish_non_exhaustive()
    }
}

/// The local providers for `config` in `language` (`de` or `en`).
pub fn local_providers(
    cache: &Mutex<LocalSources>,
    copies: &Arc<scry_local::CopyLog>,
    platform: &Arc<dyn scry_core::Platform>,
    config: &Config,
    language: &str,
) -> Vec<Arc<dyn Provider>> {
    let german = language == "de";
    let mut out: Vec<Arc<dyn Provider>> = vec![Arc::new(CalcProvider::new(if german {
        Locale::De
    } else {
        Locale::En
    }))];
    out.extend(web_providers(&config.web.engines, german));
    let mut cache = cache.lock();
    let obsidian = cache.obsidian.get((config.obsidian.clone(), german), || {
        ObsidianProvider::start(
            &config.obsidian,
            std::env::var_os("APPDATA").map(PathBuf::from),
            german,
        )
    });
    out.push(obsidian);
    let apps = cache.apps.get((config.apps.clone(), german), || {
        AppsProvider::start(Arc::new(scry_local::WinApps), &config.apps, german)
    });
    out.push(apps);
    scry_win::everything::set_instance(config.files.instance.as_deref());
    let everything = cache
        .everything
        .get_or_insert_with(|| Arc::new(EverythingIndex::new()))
        .clone();
    // An Everything query may take as long as the engine waits for the file search, no longer.
    everything.set_timeout(config.search.timeout.get());
    out.push(Arc::new(FilesProvider::new(
        everything,
        &config.files,
        german,
    )));
    out.push(Arc::new(SystemProvider::new(Arc::new(WinSystem), german)));
    out.push(Arc::new(SwitcherProvider::new(
        Arc::new(WinWindows),
        german,
    )));
    out.push(Arc::new(scry_local::ClipboardProvider::new(
        copies.clone(),
        german,
    )));
    // PowerShell and cmd commands, run in a new tab of Warp.
    let warp: Arc<dyn scry_local::Terminal> = Arc::new(scry_local::Warp::new(platform.clone()));
    for shell in [scry_local::Shell::PowerShell, scry_local::Shell::Cmd] {
        out.push(Arc::new(scry_local::ShellProvider::new(
            shell,
            warp.clone(),
            german,
        )));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_of_the_local_sources() {
        let vault = scry_local::obsidian::VaultIndex {
            name: "Notes".into(),
            path: PathBuf::from(r"C:\Notes"),
            notes: vec![],
        };
        let obsidian = ObsidianProvider::from_index(vec![vault], true, true);
        let apps = AppsProvider::with_apps(vec![], &scry_config::Apps::default(), true);
        let s = status(
            Some(&obsidian),
            Some(&apps),
            false,
            Some(Path::new(r"C:\Everything\Everything.exe")),
        );
        assert!(!s.everything.running);
        assert_eq!(
            s.everything.program.as_deref(),
            Some(r"C:\Everything\Everything.exe")
        );
        assert!(!s.obsidian.indexing);
        assert_eq!(s.obsidian.vaults[0].name, "Notes");
        assert_eq!(s.obsidian.vaults[0].notes, 0);
        assert!(s.obsidian.unreachable.is_empty());
        assert_eq!((s.apps.reading, s.apps.count), (false, 0));
        let none = status(None, None, true, None);
        assert!(none.everything.running && none.obsidian.vaults.is_empty() && !none.apps.reading);
    }

    #[test]
    fn cached_values_survive_unrelated_changes() {
        let mut c: Cached<u32, Arc<String>> = Cached::new();
        let mut built = 0;
        let a = c.get(1, || {
            built += 1;
            Arc::new("a".into())
        });
        let b = c.get(1, || {
            built += 1;
            Arc::new("b".into())
        });
        assert!(Arc::ptr_eq(&a, &b));
        let fresh = c.get(2, || {
            built += 1;
            Arc::new("c".into())
        });
        assert_eq!(*fresh, "c");
        assert_eq!(built, 2);
        // Forgotten values are built again, even for the same key.
        c.clear();
        let again = c.get(2, || {
            built += 1;
            Arc::new("d".into())
        });
        assert_eq!(*again, "d");
        assert_eq!(built, 3);
    }
}
