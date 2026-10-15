//! The local sources (calculator, web search, applications, Obsidian, …) for the current
//! configuration.
//!
//! Sources with a background index (Obsidian notes, the application list) are expensive to
//! start, so they are kept across reloads and only rebuilt when their own settings or the
//! language change; a theme change does not re-index a vault. Reloading on request (`>reload`,
//! the tray) rebuilds them as well: new vaults and programs are found then.

use std::path::PathBuf;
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
    let everything = cache
        .everything
        .get_or_insert_with(|| Arc::new(EverythingIndex::new()))
        .clone();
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
