//! Usage history (frecency, recent results) and the audit log, stored in SQLite.
//!
//! The database lives in the data directory (`history.sqlite3`). Usage is also kept in memory
//! so ranking never touches the disk. A database that cannot be opened is moved aside
//! (`history.sqlite3.corrupt-<time>`) and recreated: losing the history must not keep the
//! launcher from starting.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::{Mutex, RwLock};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::model::{Item, Risk};

/// Uses kept per result.
const USES_PER_ITEM: usize = 50;
/// Results kept for the "recent" list.
const RECENT_LIMIT: usize = 200;
const SCHEMA_VERSION: i32 = 1;

/// Error of the history database.
#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error("history database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("history database: {0}")]
    Io(#[from] std::io::Error),
    #[error("history database: {0}")]
    Json(#[from] serde_json::Error),
    #[error("history database was written by a newer Scry (schema {0})")]
    NewerSchema(i32),
}

#[derive(Debug, Clone)]
struct Use {
    query: String,
    at: i64,
}

/// Outcome of an action in the audit log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuditOutcome {
    /// The action was started; replaced by the result when it finishes. An entry that stays
    /// `started` means the process ended during the action.
    Started,
    Ok,
    Failed,
    Refused,
}

/// One entry of the audit log.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AuditEntry {
    /// Unix time in seconds.
    pub at: i64,
    pub provider: String,
    pub item_id: String,
    pub item_title: String,
    pub action_id: String,
    pub action_title: String,
    pub risk: Risk,
    pub outcome: AuditOutcome,
    /// Result or error message (never secrets: provider errors are redacted at the source).
    pub message: Option<String>,
}

/// Usage history and audit log.
#[derive(Debug)]
pub struct History {
    conn: Mutex<Connection>,
    uses: RwLock<HashMap<String, Vec<Use>>>,
    /// Frecency half-life in seconds, stored as `f64` bits so it can change at run time.
    half_life_secs: AtomicU64,
}

pub(crate) fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn normalise_query(q: &str) -> String {
    q.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl History {
    /// Opens (or creates) the database at `path`, recreating it if it is unreadable.
    pub fn open(path: &Path, half_life: Duration) -> Result<Self, HistoryError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        match Self::open_inner(path, half_life) {
            Ok(h) => Ok(h),
            Err(HistoryError::NewerSchema(v)) => Err(HistoryError::NewerSchema(v)),
            Err(e) => {
                let aside = corrupt_name(path);
                tracing::warn!(error = %e, moved_to = %aside.display(), "history database unusable; starting a new one");
                std::fs::rename(path, &aside)?;
                for suffix in ["-wal", "-shm"] {
                    let side = PathBuf::from(format!("{}{suffix}", path.display()));
                    let _ = std::fs::remove_file(side);
                }
                Self::open_inner(path, half_life)
            }
        }
    }

    /// A database in memory (tests, or when the data directory is not writable).
    pub fn in_memory(half_life: Duration) -> Result<Self, HistoryError> {
        Self::from_connection(Connection::open_in_memory()?, half_life)
    }

    fn open_inner(path: &Path, half_life: Duration) -> Result<Self, HistoryError> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::from_connection(conn, half_life)
    }

    fn from_connection(conn: Connection, half_life: Duration) -> Result<Self, HistoryError> {
        migrate(&conn)?;
        let mut uses: HashMap<String, Vec<Use>> = HashMap::new();
        {
            let mut stmt = conn.prepare("SELECT item_id, query, at FROM uses ORDER BY at")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?;
            for row in rows {
                let (id, query, at) = row?;
                uses.entry(id).or_default().push(Use { query, at });
            }
        }
        Ok(Self {
            conn: Mutex::new(conn),
            uses: RwLock::new(uses),
            half_life_secs: AtomicU64::new(half_life.as_secs_f64().max(3600.0).to_bits()),
        })
    }

    /// Records that `item` was chosen after typing `query`. A snapshot for the "recent" list is
    /// kept only for results whose default action is safe to repeat; it keeps only safe actions.
    pub fn record(&self, item: &Item, query: &str) -> Result<(), HistoryError> {
        self.record_at(item, query, now_unix())
    }

    pub(crate) fn record_at(&self, item: &Item, query: &str, at: i64) -> Result<(), HistoryError> {
        let query = normalise_query(query);
        {
            let mut uses = self.uses.write();
            let list = uses.entry(item.id.clone()).or_default();
            list.push(Use {
                query: query.clone(),
                at,
            });
            if list.len() > USES_PER_ITEM {
                let excess = list.len() - USES_PER_ITEM;
                list.drain(..excess);
            }
        }
        let snapshot = item
            .actions
            .first()
            .filter(|a| a.risk == Risk::Safe)
            .map(|_| {
                let mut s = item.clone();
                s.actions.retain(|a| a.risk == Risk::Safe);
                s.preview = None;
                s.relevance = None;
                s
            });
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO uses (item_id, query, at) VALUES (?1, ?2, ?3)",
            params![item.id, query, at],
        )?;
        conn.execute(
            "DELETE FROM uses WHERE item_id = ?1 AND rowid NOT IN \
             (SELECT rowid FROM uses WHERE item_id = ?1 ORDER BY at DESC LIMIT ?2)",
            params![item.id, USES_PER_ITEM as i64],
        )?;
        if let Some(s) = snapshot {
            conn.execute(
                "INSERT INTO recent (item_id, snapshot, last_used) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(item_id) DO UPDATE SET snapshot = excluded.snapshot, last_used = excluded.last_used",
                params![item.id, serde_json::to_string(&s)?, at],
            )?;
            conn.execute(
                "DELETE FROM recent WHERE item_id NOT IN \
                 (SELECT item_id FROM recent ORDER BY last_used DESC LIMIT ?1)",
                params![RECENT_LIMIT as i64],
            )?;
        }
        Ok(())
    }

    /// Frecency of `item_id` for the query `query` (0–1).
    pub fn frecency(&self, item_id: &str, query: &str) -> f32 {
        self.frecency_at(item_id, query, now_unix())
    }

    pub(crate) fn frecency_at(&self, item_id: &str, query: &str, now: i64) -> f32 {
        let uses = self.uses.read();
        let Some(list) = uses.get(item_id) else {
            return 0.0;
        };
        let query = normalise_query(query);
        let half_life = self.half_life();
        let mut overall = 0.0f64;
        let mut for_query = 0.0f64;
        for u in list {
            #[allow(clippy::cast_precision_loss)]
            let age = (now - u.at).max(0) as f64;
            let decay = 0.5f64.powf(age / half_life);
            overall += decay;
            let related = !query.is_empty()
                && !u.query.is_empty()
                && (u.query.starts_with(&query) || query.starts_with(&u.query));
            if related {
                for_query += decay;
            }
        }
        let raw = 0.25 * overall + for_query;
        #[allow(clippy::cast_possible_truncation)]
        let f = (1.0 - (-raw).exp()) as f32;
        f
    }

    /// Recently chosen results, newest first.
    pub fn recent(&self, limit: usize) -> Result<Vec<Item>, HistoryError> {
        let conn = self.conn.lock();
        let mut stmt =
            conn.prepare("SELECT snapshot FROM recent ORDER BY last_used DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit as i64], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            match serde_json::from_str::<Item>(&row?) {
                Ok(item) => out.push(item),
                // A snapshot of an older format: skip it rather than fail the list.
                Err(e) => tracing::debug!(error = %e, "skipping unreadable history snapshot"),
            }
        }
        Ok(out)
    }

    /// Forgets one result (context menu "remove from history").
    pub fn forget(&self, item_id: &str) -> Result<(), HistoryError> {
        self.uses.write().remove(item_id);
        let conn = self.conn.lock();
        conn.execute("DELETE FROM uses WHERE item_id = ?1", params![item_id])?;
        conn.execute("DELETE FROM recent WHERE item_id = ?1", params![item_id])?;
        Ok(())
    }

    /// Clears the usage history (not the audit log).
    pub fn clear(&self) -> Result<(), HistoryError> {
        self.uses.write().clear();
        let conn = self.conn.lock();
        conn.execute_batch("DELETE FROM uses; DELETE FROM recent;")?;
        Ok(())
    }

    /// Removes uses that no longer matter (older than ten half-lives) and old audit entries.
    pub fn prune(&self, audit_retention: Duration) -> Result<(), HistoryError> {
        let now = now_unix();
        #[allow(clippy::cast_possible_truncation)]
        let horizon = now - (self.half_life() * 10.0) as i64;
        let audit_horizon = now - i64::try_from(audit_retention.as_secs()).unwrap_or(i64::MAX / 2);
        {
            let mut uses = self.uses.write();
            uses.retain(|_, list| {
                list.retain(|u| u.at >= horizon);
                !list.is_empty()
            });
        }
        let conn = self.conn.lock();
        conn.execute("DELETE FROM uses WHERE at < ?1", params![horizon])?;
        conn.execute("DELETE FROM audit WHERE at < ?1", params![audit_horizon])?;
        Ok(())
    }

    /// Appends an entry to the audit log and returns its id (for [`History::audit_finish`]).
    pub fn audit(&self, e: &AuditEntry) -> Result<i64, HistoryError> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO audit (at, provider, item_id, item_title, action_id, action_title, risk, outcome, message) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                e.at,
                e.provider,
                e.item_id,
                e.item_title,
                e.action_id,
                e.action_title,
                enum_text(&e.risk)?,
                enum_text(&e.outcome)?,
                e.message
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Records the result of an action whose start was logged with [`History::audit`].
    pub fn audit_finish(
        &self,
        id: i64,
        outcome: AuditOutcome,
        message: Option<&str>,
    ) -> Result<(), HistoryError> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE audit SET outcome = ?2, message = ?3 WHERE id = ?1",
            params![id, enum_text(&outcome)?, message],
        )?;
        Ok(())
    }

    /// Changes the frecency half-life (live reload of `search.frecency_half_life`).
    pub fn set_half_life(&self, half_life: Duration) {
        self.half_life_secs.store(
            half_life.as_secs_f64().max(3600.0).to_bits(),
            Ordering::Relaxed,
        );
    }

    fn half_life(&self) -> f64 {
        f64::from_bits(self.half_life_secs.load(Ordering::Relaxed))
    }

    /// The newest audit entries.
    pub fn audit_entries(&self, limit: usize) -> Result<Vec<AuditEntry>, HistoryError> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT at, provider, item_id, item_title, action_id, action_title, risk, outcome, message \
             FROM audit ORDER BY at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, Option<String>>(8)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
                at,
                provider,
                item_id,
                item_title,
                action_id,
                action_title,
                risk,
                outcome,
                message,
            ) = row?;
            out.push(AuditEntry {
                at,
                provider,
                item_id,
                item_title,
                action_id,
                action_title,
                risk: parse_enum(&risk).unwrap_or(Risk::Dangerous),
                outcome: parse_enum(&outcome).unwrap_or(AuditOutcome::Failed),
                message,
            });
        }
        Ok(out)
    }
}

fn enum_text<T: Serialize>(v: &T) -> Result<String, HistoryError> {
    Ok(serde_json::to_value(v)?
        .as_str()
        .unwrap_or_default()
        .to_owned())
}

fn parse_enum<T: serde::de::DeserializeOwned>(s: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(s.to_owned())).ok()
}

fn corrupt_name(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.corrupt-{}", path.display(), now_unix()))
}

fn migrate(conn: &Connection) -> Result<(), HistoryError> {
    let version: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(HistoryError::NewerSchema(version));
    }
    if version < 1 {
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE IF NOT EXISTS uses (item_id TEXT NOT NULL, query TEXT NOT NULL, at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS uses_item ON uses (item_id, at);
             CREATE TABLE IF NOT EXISTS recent (item_id TEXT PRIMARY KEY, snapshot TEXT NOT NULL, last_used INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS audit (
                 id INTEGER PRIMARY KEY, at INTEGER NOT NULL, provider TEXT NOT NULL, item_id TEXT NOT NULL,
                 item_title TEXT NOT NULL, action_id TEXT NOT NULL, action_title TEXT NOT NULL,
                 risk TEXT NOT NULL, outcome TEXT NOT NULL, message TEXT);
             CREATE INDEX IF NOT EXISTS audit_at ON audit (at);
             PRAGMA user_version = 1;
             COMMIT;",
        )?;
    }
    // Sanity check that the expected tables exist (a foreign file with user_version 1).
    let ok: Option<String> = conn
        .query_row(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'audit'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if ok.is_none() {
        return Err(HistoryError::Sqlite(rusqlite::Error::InvalidQuery));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, ActionKind};

    const DAY: i64 = 86_400;

    fn h() -> History {
        History::in_memory(Duration::from_secs(14 * DAY as u64)).unwrap()
    }

    fn item(id: &str, risk: Risk) -> Item {
        Item::new(id, id).action(Action::new(
            "a",
            "A",
            risk,
            ActionKind::Copy { text: "x".into() },
        ))
    }

    #[test]
    fn frecency_grows_with_use_and_decays_with_age() {
        let h = h();
        let now = 1_000_000_000;
        assert_eq!(h.frecency_at("x", "", now), 0.0);
        h.record_at(&item("x", Risk::Safe), "", now).unwrap();
        let once = h.frecency_at("x", "", now);
        h.record_at(&item("x", Risk::Safe), "", now).unwrap();
        let twice = h.frecency_at("x", "", now);
        assert!(twice > once && once > 0.0);
        let later = h.frecency_at("x", "", now + 28 * DAY);
        assert!(
            later < twice / 3.0,
            "two half-lives later: {later} vs {twice}"
        );
    }

    #[test]
    fn half_life_can_change_at_run_time() {
        let h = h();
        let now = 1_000_000_000;
        h.record_at(&item("x", Risk::Safe), "", now - 10 * DAY)
            .unwrap();
        let long = h.frecency_at("x", "", now);
        h.set_half_life(Duration::from_secs(DAY as u64));
        let short = h.frecency_at("x", "", now);
        assert!(short < long / 10.0, "{short} vs {long}");
    }
    #[test]
    fn query_association_dominates() {
        let h = h();
        let now = 1_000_000_000;
        h.record_at(&item("a", Risk::Safe), "doc", now).unwrap();
        h.record_at(&item("b", Risk::Safe), "web", now).unwrap();
        assert!(h.frecency_at("a", "docker", now) > h.frecency_at("b", "docker", now) * 2.0);
        assert!(h.frecency_at("a", "do", now) > h.frecency_at("b", "do", now));
    }

    #[test]
    fn recent_keeps_only_safe_snapshots() {
        let h = h();
        h.record(&item("safe", Risk::Safe), "s").unwrap();
        h.record(&item("risky", Risk::Dangerous), "r").unwrap();
        let mixed = Item::new("mixed", "m")
            .action(Action::open("https://x.example"))
            .action(Action::new(
                "stop",
                "Stop",
                Risk::Dangerous,
                ActionKind::Invoke {
                    command: "stop".into(),
                    args: serde_json::Value::Null,
                },
            ));
        h.record(&mixed, "m").unwrap();
        let recent = h.recent(10).unwrap();
        let ids: Vec<_> = recent.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&"safe") && ids.contains(&"mixed"));
        let m = recent.iter().find(|i| i.id == "mixed").unwrap();
        assert_eq!(m.actions.len(), 1, "dangerous actions are not stored");
    }

    #[test]
    fn forget_clear_and_prune() {
        let h = h();
        h.record_at(&item("old", Risk::Safe), "", 0).unwrap();
        h.record(&item("new", Risk::Safe), "").unwrap();
        h.prune(Duration::from_secs(90 * DAY as u64)).unwrap();
        assert_eq!(h.frecency("old", ""), 0.0);
        assert!(h.frecency("new", "") > 0.0);
        h.forget("new").unwrap();
        assert_eq!(h.frecency("new", ""), 0.0);
        assert!(h.recent(10).unwrap().iter().all(|i| i.id != "new"));
        h.record(&item("again", Risk::Safe), "").unwrap();
        h.clear().unwrap();
        assert!(h.recent(10).unwrap().is_empty());
    }

    #[test]
    fn uses_per_item_are_bounded() {
        let h = h();
        for i in 0..(USES_PER_ITEM as i64 + 20) {
            h.record_at(&item("x", Risk::Safe), "", i).unwrap();
        }
        assert_eq!(h.uses.read()["x"].len(), USES_PER_ITEM);
        let count: i64 = h
            .conn
            .lock()
            .query_row("SELECT COUNT(*) FROM uses", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, USES_PER_ITEM as i64);
    }

    #[test]
    fn audit_round_trip() {
        let h = h();
        let e = AuditEntry {
            at: 5,
            provider: "proxmox.cluster".into(),
            item_id: "proxmox.cluster:vm/100".into(),
            item_title: "web".into(),
            action_id: "vm.stop".into(),
            action_title: "Stop".into(),
            risk: Risk::Dangerous,
            outcome: AuditOutcome::Ok,
            message: Some("stopping".into()),
        };
        h.audit(&e).unwrap();
        assert_eq!(h.audit_entries(10).unwrap(), vec![e]);
    }

    #[test]
    fn persists_and_recovers_from_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        {
            let h = History::open(&path, Duration::from_secs(DAY as u64)).unwrap();
            h.record(&item("kept", Risk::Safe), "k").unwrap();
        }
        let h = History::open(&path, Duration::from_secs(DAY as u64)).unwrap();
        assert!(h.frecency("kept", "k") > 0.0, "usage survives a restart");
        drop(h);

        std::fs::write(&path, b"this is not a database at all, definitely not").unwrap();
        let h = History::open(&path, Duration::from_secs(DAY as u64)).unwrap();
        assert!(h.recent(10).unwrap().is_empty());
        let moved = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt-"));
        assert!(moved, "the broken file is kept for inspection");
    }
}
