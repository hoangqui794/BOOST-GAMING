use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::models::RollbackEntry;

/// Thread-safe SQLite store for atomic rollback snapshots and transparent local audit logs.
/// Every query strictly uses bound parameters (`params![]`) to prevent SQL injection.
pub struct RollbackStore {
    conn: Mutex<Connection>,
}

impl RollbackStore {
    pub fn open(db_path: &Path) -> AppResult<Self> {
        let conn = Connection::open(db_path)?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS rollback_entries (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 category TEXT NOT NULL,
                 tweak_key TEXT NOT NULL,
                 previous_value TEXT NOT NULL,
                 applied_value TEXT NOT NULL,
                 created_at_unix INTEGER NOT NULL,
                 active INTEGER NOT NULL DEFAULT 1
             );
             CREATE TABLE IF NOT EXISTS audit_logs (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 event_type TEXT NOT NULL,
                 detail TEXT NOT NULL,
                 created_at_unix INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS app_settings (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );",
        )?;
        Ok(())
    }

    fn now_unix() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    /// Records the original value BEFORE a tweak is applied.
    /// Returns the snapshot ID so it can be restored deterministically later.
    pub fn record_snapshot(
        &self,
        category: &str,
        tweak_key: &str,
        previous_value: &str,
        applied_value: &str,
    ) -> AppResult<i64> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        let now = Self::now_unix();
        conn.execute(
            "INSERT INTO rollback_entries (category, tweak_key, previous_value, applied_value, created_at_unix, active)
             VALUES (?1, ?2, ?3, ?4, ?5, 1)",
            params![category, tweak_key, previous_value, applied_value, now],
        )?;
        let id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO audit_logs (event_type, detail, created_at_unix) VALUES (?1, ?2, ?3)",
            params![
                "SNAPSHOT_CREATED",
                format!("{category}:{tweak_key} -> {applied_value}"),
                now
            ],
        )?;
        Ok(id)
    }

    pub fn list_active(&self) -> AppResult<Vec<RollbackEntry>> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        let mut stmt = conn.prepare(
            "SELECT id, category, tweak_key, previous_value, applied_value, created_at_unix, active
             FROM rollback_entries
             WHERE active = 1
             ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(RollbackEntry {
                id: row.get(0)?,
                category: row.get(1)?,
                tweak_key: row.get(2)?,
                previous_value: row.get(3)?,
                applied_value: row.get(4)?,
                created_at_unix: row.get(5)?,
                active: row.get::<_, i64>(6)? == 1,
            })
        })?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn mark_restored(&self, id: i64) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        let now = Self::now_unix();
        conn.execute(
            "UPDATE rollback_entries SET active = 0 WHERE id = ?1",
            params![id],
        )?;
        conn.execute(
            "INSERT INTO audit_logs (event_type, detail, created_at_unix) VALUES (?1, ?2, ?3)",
            params!["SNAPSHOT_RESTORED", format!("id={id}"), now],
        )?;
        Ok(())
    }

    pub fn list_active_by_category_prefix(&self, prefix: &str) -> AppResult<Vec<RollbackEntry>> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        let pattern = format!("{prefix}%");
        let mut stmt = conn.prepare(
            "SELECT id, category, tweak_key, previous_value, applied_value, created_at_unix, active
             FROM rollback_entries
             WHERE active = 1 AND category LIKE ?1
             ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![pattern], |row| {
            Ok(RollbackEntry {
                id: row.get(0)?,
                category: row.get(1)?,
                tweak_key: row.get(2)?,
                previous_value: row.get(3)?,
                applied_value: row.get(4)?,
                created_at_unix: row.get(5)?,
                active: row.get::<_, i64>(6)? == 1,
            })
        })?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        let val = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn log_event(&self, event_type: &str, detail: &str) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        let now = Self::now_unix();
        conn.execute(
            "INSERT INTO audit_logs (event_type, detail, created_at_unix) VALUES (?1, ?2, ?3)",
            params![event_type, detail, now],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_lists_and_restores_snapshot_safely() {
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        let id = store
            .record_snapshot("power", "active_scheme", "balanced-guid", "high-perf-guid")
            .expect("insert snapshot");

        let active = store.list_active().expect("list active");
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, id);
        assert_eq!(active[0].previous_value, "balanced-guid");

        store.mark_restored(id).expect("mark restored");
        let after = store.list_active().expect("list after");
        assert!(after.is_empty());
    }

    #[test]
    fn parameterized_queries_resist_sql_injection() {
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        let payload = "foo'); DROP TABLE rollback_entries; --";
        let id = store
            .record_snapshot("test", payload, "old", "new")
            .expect("insert payload");
        assert!(id > 0);
        assert_eq!(store.list_active().expect("table intact").len(), 1);
    }

    #[test]
    fn persists_settings_and_filters_by_category_prefix() {
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        assert_eq!(store.get_setting("missing").expect("get"), None);
        store
            .set_setting("ram_threshold_percent", "75")
            .expect("set");
        store
            .set_setting("ram_threshold_percent", "80")
            .expect("update");
        assert_eq!(
            store
                .get_setting("ram_threshold_percent")
                .expect("get updated"),
            Some("80".into())
        );

        store
            .record_snapshot("auto_power", "active_scheme", "bal", "high")
            .expect("auto snapshot");
        store
            .record_snapshot("power", "active_scheme", "bal", "high")
            .expect("manual snapshot");

        let auto_rows = store
            .list_active_by_category_prefix("auto_")
            .expect("prefix");
        assert_eq!(auto_rows.len(), 1);
        assert_eq!(auto_rows[0].category, "auto_power");
    }
}
