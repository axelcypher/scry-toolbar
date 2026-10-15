//! The Everything backend of the file search (Windows).

use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use scry_win::everything::{Everything, EverythingError, Found};

use crate::files::{FileHit, FileIndex, FileIndexError};

/// How long Everything may take to answer a query.
const TIMEOUT: Duration = Duration::from_secs(2);

/// Everything's IPC as a [`FileIndex`]. The reply thread starts with the first query; when it
/// cannot start or stops, the next query starts it again.
#[derive(Debug, Default)]
pub struct EverythingIndex {
    client: Mutex<Option<Arc<Everything>>>,
}

impl EverythingIndex {
    pub fn new() -> Self {
        Self::default()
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
        match client.query(query, max, TIMEOUT) {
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
