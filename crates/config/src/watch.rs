//! Live reload of the configuration file.
//!
//! The parent directory is watched (editors often replace the file instead of writing it), and
//! events for the configuration file are debounced. A reload that cannot parse the file at all
//! is reported but does not replace the last good configuration.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::load::{Loaded, load_file};

/// What the watcher reports.
#[derive(Debug)]
pub enum ReloadEvent {
    /// The file was loaded (possibly with non-fatal diagnostics).
    Loaded(Box<Loaded>),
    /// The file changed but could not be used; the previous configuration stays active.
    Rejected(Box<Loaded>),
    /// The file could not be read.
    ReadFailed(String),
}

/// Error starting the watcher.
#[derive(Debug, thiserror::Error)]
#[error("cannot watch {path}: {source}")]
pub struct WatchError {
    path: String,
    source: notify::Error,
}

/// Keeps watching while alive.
#[derive(Debug)]
pub struct ConfigWatcher {
    _watcher: RecommendedWatcher,
}

/// Starts watching `file`. `on_event` runs on a background thread after each change, at most
/// once per `debounce`.
pub fn watch(
    file: &Path,
    debounce: Duration,
    on_event: impl Fn(ReloadEvent) + Send + 'static,
) -> Result<ConfigWatcher, WatchError> {
    let file: PathBuf = file.to_path_buf();
    let dir = file
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let name = file.file_name().map(|n| n.to_os_string());
    let (tx, rx) = mpsc::channel::<()>();

    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(event) = res else { return };
        let relevant = event
            .paths
            .iter()
            .any(|p| p.file_name().map(|n| n.to_os_string()) == name);
        if relevant && !matches!(event.kind, notify::EventKind::Access(_)) {
            let _ = tx.send(());
        }
    })
    .map_err(|source| WatchError {
        path: dir.display().to_string(),
        source,
    })?;
    watcher
        .watch(&dir, RecursiveMode::NonRecursive)
        .map_err(|source| WatchError {
            path: dir.display().to_string(),
            source,
        })?;

    let worker_file = file.clone();
    thread::Builder::new()
        .name("scry-config-watch".to_owned())
        .spawn(move || {
            // Ends when the watcher (and with it the sender) is dropped.
            while rx.recv().is_ok() {
                // Collect the burst of events an editor produces while saving.
                while rx.recv_timeout(debounce).is_ok() {}
                let event = match load_file(&worker_file) {
                    Ok(loaded) if loaded.fatal => ReloadEvent::Rejected(Box::new(loaded)),
                    Ok(loaded) => ReloadEvent::Loaded(Box::new(loaded)),
                    Err(e) => ReloadEvent::ReadFailed(e.to_string()),
                };
                on_event(event);
            }
        })
        .map_err(|e| WatchError {
            path: file.display().to_string(),
            source: notify::Error::io(e),
        })?;

    Ok(ConfigWatcher { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    fn wait_for(events: &Arc<Mutex<Vec<ReloadEvent>>>, n: usize) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if events.lock().unwrap().len() >= n {
                return true;
            }
            thread::sleep(Duration::from_millis(25));
        }
        false
    }

    #[test]
    fn reports_changes_and_rejects_broken_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("scry.toml");
        std::fs::write(&file, "").unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let _w = watch(&file, Duration::from_millis(100), move |e| {
            sink.lock().unwrap().push(e)
        })
        .unwrap();

        std::fs::write(&file, "[appearance]\nwidth = 900\n").unwrap();
        assert!(wait_for(&events, 1), "no reload event");
        match &events.lock().unwrap()[0] {
            ReloadEvent::Loaded(l) => assert_eq!(l.config.appearance.width, 900),
            other => panic!("unexpected {other:?}"),
        }

        std::fs::write(&file, "[appearance\n").unwrap();
        assert!(wait_for(&events, 2), "no event for the broken file");
        assert!(matches!(
            events.lock().unwrap().last(),
            Some(ReloadEvent::Rejected(_))
        ));
    }

    #[test]
    fn ignores_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("scry.toml");
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let _w = watch(&file, Duration::from_millis(50), move |e| {
            sink.lock().unwrap().push(e)
        })
        .unwrap();
        std::fs::write(dir.path().join("other.toml"), "x = 1").unwrap();
        thread::sleep(Duration::from_millis(400));
        assert!(events.lock().unwrap().is_empty());
    }
}
