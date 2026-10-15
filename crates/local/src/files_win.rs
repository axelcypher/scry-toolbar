//! The Everything backend of the file search (Windows).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use scry_win::everything::{Everything, EverythingError, Found};

use crate::files::{FileHit, FileIndex, FileIndexError};

/// Everything's IPC as a [`FileIndex`]. The reply thread starts with the first query; when it
/// cannot start or stops, the next query starts it again.
///
/// **Time limit.** A query may take as long as the engine waits for the file search, the
/// search time limit (`search.timeout`, 1.5 s by default), and no longer: an answer after that
/// would never be shown, and the Everything thread would stay busy with it while the next
/// query waits. The app passes the configured limit with [`EverythingIndex::set_timeout`];
/// [`EverythingIndex::new`] starts with the default. Sending the query and waiting for the
/// answer share that one limit (see [`Everything::query`]).
#[derive(Debug)]
pub struct EverythingIndex {
    client: Mutex<Option<Arc<Everything>>>,
    /// The time limit of a query, in milliseconds.
    timeout_ms: AtomicU64,
}

impl Default for EverythingIndex {
    fn default() -> Self {
        Self::new()
    }
}

/// The default time limit of a query: the default of `search.timeout`.
fn default_timeout() -> Duration {
    scry_config::Search::default().timeout.get()
}

impl EverythingIndex {
    pub fn new() -> Self {
        let index = Self {
            client: Mutex::new(None),
            timeout_ms: AtomicU64::new(0),
        };
        index.set_timeout(default_timeout());
        index
    }

    /// Sets the time limit of a query: the engine's search time limit (`search.timeout`).
    pub fn set_timeout(&self, timeout: Duration) {
        let ms = u64::try_from(timeout.as_millis())
            .unwrap_or(u64::MAX)
            .max(1);
        self.timeout_ms.store(ms, Ordering::Relaxed);
    }

    /// The time limit of a query.
    pub fn timeout(&self) -> Duration {
        Duration::from_millis(self.timeout_ms.load(Ordering::Relaxed))
    }

    fn client(&self) -> Result<Arc<Everything>, FileIndexError> {
        let mut slot = self.client.lock();
        if let Some(client) = slot.as_ref() {
            return Ok(client.clone());
        }
        let client = Arc::new(Everything::start().map_err(FileIndexError::Failed)?);
        *slot = Some(client.clone());
        Ok(client)
    }
}

fn hit(found: Found) -> FileHit {
    FileHit {
        path: found.path,
        folder: found.folder,
        size: found.size,
        modified: found.modified,
    }
}

fn index_error(e: EverythingError) -> FileIndexError {
    match e {
        EverythingError::NotRunning => FileIndexError::NotRunning,
        EverythingError::Timeout => FileIndexError::Timeout,
        other @ (EverythingError::BadReply | EverythingError::Unavailable(_)) => {
            FileIndexError::Failed(other.to_string())
        }
    }
}

impl FileIndex for EverythingIndex {
    fn search(&self, query: &str, max: u32) -> Result<Vec<FileHit>, FileIndexError> {
        let client = self.client()?;
        match client.query(query, max, self.timeout()) {
            Ok(found) => Ok(found.into_iter().map(hit).collect()),
            Err(e) => {
                if matches!(e, EverythingError::Unavailable(_)) {
                    // The reply thread is gone: the next query starts a new one.
                    let mut slot = self.client.lock();
                    if slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, &client)) {
                        *slot = None;
                    }
                }
                Err(index_error(e))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::FilesProvider;
    use scry_core::{Provider, Query};

    #[test]
    fn errors() {
        assert_eq!(
            index_error(EverythingError::NotRunning),
            FileIndexError::NotRunning
        );
        assert_eq!(
            index_error(EverythingError::Timeout),
            FileIndexError::Timeout
        );
        assert!(matches!(
            index_error(EverythingError::BadReply),
            FileIndexError::Failed(_)
        ));
        assert!(matches!(
            index_error(EverythingError::Unavailable("thread stopped".into())),
            FileIndexError::Failed(m) if m.contains("thread stopped")
        ));
    }

    #[test]
    fn a_query_gets_the_search_time_limit() {
        let index = EverythingIndex::new();
        assert_eq!(
            index.timeout(),
            scry_config::Search::default().timeout.get()
        );
        assert_eq!(index.timeout(), Duration::from_millis(1500));
        index.set_timeout(Duration::from_millis(800));
        assert_eq!(index.timeout(), Duration::from_millis(800));
        index.set_timeout(Duration::ZERO);
        assert_eq!(
            index.timeout(),
            Duration::from_millis(1),
            "never no time at all"
        );
    }

    /// The tests that talk to Everything run one after the other: a real Everything answers a
    /// query at a time, and two test clients at once made one of them wait past its limit.
    fn one_at_a_time() -> parking_lot::MutexGuard<'static, ()> {
        static EVERYTHING: Mutex<()> = Mutex::new(());
        EVERYTHING.lock()
    }

    #[test]
    fn starts_the_reply_thread_on_the_first_query() {
        let _serial = one_at_a_time();
        let index = EverythingIndex::new();
        assert!(index.client.lock().is_none());
        // Answers or reports that Everything is not there; either way the thread runs.
        let result = index.search("scry-files-test-that-matches-nothing", 1);
        assert!(
            !matches!(result, Err(FileIndexError::Failed(_))),
            "{result:?}"
        );
        assert!(index.client.lock().is_some());
    }

    /// Runs against a real Everything when it is running (skipped otherwise).
    #[test]
    #[ignore = "needs a running Everything that is not busy (it may be indexing a build); run with --ignored"]
    fn live_search_when_available() {
        if !scry_win::everything::is_running() {
            return;
        }
        let _serial = one_at_a_time();
        let index = Arc::new(EverythingIndex::new());
        // Everything may be busy updating its index: one more try before the test fails.
        let hits = match index.search("ext:exe explorer", 5) {
            Err(FileIndexError::Timeout) => index.search("ext:exe explorer", 5),
            other => other,
        }
        .unwrap();
        assert!(!hits.is_empty(), "Everything knows explorer.exe");
        assert!(hits.len() <= 5);
        assert!(hits.iter().all(|h| h.path.is_absolute()));
        let provider = FilesProvider::new(index, &scry_config::Files::default(), false);
        let query = Query {
            raw: "f explorer.exe".into(),
            text: "explorer.exe".into(),
            keyword: Some("f".into()),
            generation: 1,
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let items = rt.block_on(provider.search(&query)).unwrap();
        assert!(
            items
                .iter()
                .all(|i| i.id != "everything-not-running" && !i.actions.is_empty()),
            "{items:?}"
        );
    }
}
