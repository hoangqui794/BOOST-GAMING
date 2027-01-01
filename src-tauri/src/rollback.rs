use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::models::RollbackEntry;
use crate::perf::{find_bottleneck, Bottleneck, PerfSession};

/// A recorded original value, handed back so that a change which then fails can be withdrawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub id: i64,
    /// What an earlier change had applied, when this setting was recorded before.
    earlier: Option<String>,
}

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
             );
             CREATE TABLE IF NOT EXISTS perf_sessions (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 game TEXT NOT NULL,
                 started_at_unix INTEGER NOT NULL,
                 duration_secs INTEGER NOT NULL,
                 cpu_avg REAL NOT NULL,
                 ram_free_min_mb INTEGER NOT NULL,
                 gpu_avg REAL,
                 gpu_temp_max REAL,
                 gpu_power_limit_w REAL,
                 gpu_power_max_w REAL,
                 power_limited_share REAL NOT NULL,
                 heat_limited_share REAL NOT NULL,
                 fps_cap INTEGER,
                 fps_cap_low INTEGER NOT NULL,
                 fps_seen INTEGER
             );",
        )?;
        // Added in v0.7.0 and later; older databases lack these columns.
        for column in ["fps_avg", "fps_low", "cpu_thread_avg"] {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('perf_sessions') WHERE name = ?1)",
                params![column],
                |row| row.get(0),
            )?;
            if !exists {
                conn.execute_batch(&format!(
                    "ALTER TABLE perf_sessions ADD COLUMN {column} REAL;"
                ))?;
            }
        }
        // Up to v0.7.0 every change added an entry of its own. Keep the oldest one, which holds
        // the original value, and let it show what was applied last.
        conn.execute_batch(
            "UPDATE rollback_entries AS kept SET applied_value = (
                 SELECT latest.applied_value FROM rollback_entries AS latest
                 WHERE latest.active = 1 AND latest.category = kept.category
                     AND latest.tweak_key = kept.tweak_key
                 ORDER BY latest.id DESC LIMIT 1)
             WHERE kept.active = 1;
             UPDATE rollback_entries SET active = 0
             WHERE active = 1 AND id NOT IN (
                 SELECT MIN(id) FROM rollback_entries
                 WHERE active = 1 GROUP BY category, tweak_key);",
        )?;
        Ok(())
    }

    pub fn now_unix() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    /// Records the original value BEFORE a tweak is applied. A setting that is changed several
    /// times keeps one entry with its first value, so undo always returns to the player's own.
    pub fn record_snapshot(
        &self,
        category: &str,
        tweak_key: &str,
        previous_value: &str,
        applied_value: &str,
    ) -> AppResult<Snapshot> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        let now = Self::now_unix();
        let recorded: Option<(i64, String)> = conn
            .query_row(
                "SELECT id, applied_value FROM rollback_entries
                 WHERE active = 1 AND category = ?1 AND tweak_key = ?2",
                params![category, tweak_key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let snapshot = match recorded {
            Some((id, earlier)) => {
                conn.execute(
                    "UPDATE rollback_entries SET applied_value = ?2, created_at_unix = ?3
                     WHERE id = ?1",
                    params![id, applied_value, now],
                )?;
                Snapshot {
                    id,
                    earlier: Some(earlier),
                }
            }
            None => {
                conn.execute(
                    "INSERT INTO rollback_entries (category, tweak_key, previous_value, applied_value, created_at_unix, active)
                     VALUES (?1, ?2, ?3, ?4, ?5, 1)",
                    params![category, tweak_key, previous_value, applied_value, now],
                )?;
                Snapshot {
                    id: conn.last_insert_rowid(),
                    earlier: None,
                }
            }
        };
        conn.execute(
            "INSERT INTO audit_logs (event_type, detail, created_at_unix) VALUES (?1, ?2, ?3)",
            params![
                "SNAPSHOT_CREATED",
                format!("{category}:{tweak_key} -> {applied_value}"),
                now
            ],
        )?;
        Ok(snapshot)
    }

    /// Withdraws a snapshot because the change it was taken for did not go through.
    pub fn cancel_snapshot(&self, snapshot: &Snapshot) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        match &snapshot.earlier {
            Some(applied) => conn.execute(
                "UPDATE rollback_entries SET applied_value = ?2 WHERE id = ?1",
                params![snapshot.id, applied],
            )?,
            None => conn.execute(
                "UPDATE rollback_entries SET active = 0 WHERE id = ?1",
                params![snapshot.id],
            )?,
        };
        Ok(())
    }

    /// Drops a setting from the active changes once it is back at its original value.
    pub fn close_if_original(
        &self,
        category: &str,
        tweak_key: &str,
        current: &str,
    ) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        conn.execute(
            "UPDATE rollback_entries SET active = 0
             WHERE active = 1 AND category = ?1 AND tweak_key = ?2 AND previous_value = ?3",
            params![category, tweak_key, current],
        )?;
        Ok(())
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

    pub fn insert_perf_session(&self, s: &PerfSession) -> AppResult<i64> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        conn.execute(
            "INSERT INTO perf_sessions (game, started_at_unix, duration_secs, cpu_avg,
                 ram_free_min_mb, gpu_avg, gpu_temp_max, gpu_power_limit_w, gpu_power_max_w,
                 power_limited_share, heat_limited_share, fps_cap, fps_cap_low, fps_seen,
                 fps_avg, fps_low, cpu_thread_avg)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                s.game,
                s.started_at_unix,
                s.duration_secs,
                s.cpu_avg,
                i64::try_from(s.ram_free_min_mb).unwrap_or(i64::MAX),
                s.gpu_avg,
                s.gpu_temp_max,
                s.gpu_power_limit_w,
                s.gpu_power_max_w,
                s.power_limited_share,
                s.heat_limited_share,
                s.fps_cap,
                s.fps_cap_low,
                s.fps_seen,
                s.fps_avg,
                s.fps_low,
                s.cpu_thread_avg,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Newest first, limited to what the comparison table shows.
    pub fn list_perf_sessions(&self) -> AppResult<Vec<PerfSession>> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        let mut stmt = conn.prepare(
            "SELECT id, game, started_at_unix, duration_secs, cpu_avg, ram_free_min_mb, gpu_avg,
                 gpu_temp_max, gpu_power_limit_w, gpu_power_max_w, power_limited_share,
                 heat_limited_share, fps_cap, fps_cap_low, fps_seen, fps_avg, fps_low,
                 cpu_thread_avg
             FROM perf_sessions ORDER BY id DESC LIMIT 20",
        )?;
        let rows = stmt.query_map([], |row| {
            let mut session = PerfSession {
                id: row.get(0)?,
                game: row.get(1)?,
                started_at_unix: row.get(2)?,
                duration_secs: row.get(3)?,
                cpu_avg: row.get(4)?,
                ram_free_min_mb: row.get::<_, i64>(5)?.max(0) as u64,
                gpu_avg: row.get(6)?,
                gpu_temp_max: row.get(7)?,
                gpu_power_limit_w: row.get(8)?,
                gpu_power_max_w: row.get(9)?,
                power_limited_share: row.get(10)?,
                heat_limited_share: row.get(11)?,
                fps_cap: row.get(12)?,
                fps_cap_low: row.get(13)?,
                fps_seen: row.get(14)?,
                fps_avg: row.get(15)?,
                fps_low: row.get(16)?,
                cpu_thread_avg: row.get(17)?,
                bottleneck: Bottleneck::None,
            };
            session.bottleneck = find_bottleneck(&session);
            Ok(session)
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn set_perf_session_fps(&self, id: i64, fps: Option<u32>) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| AppError::StateLock)?;
        conn.execute(
            "UPDATE perf_sessions SET fps_seen = ?2 WHERE id = ?1",
            params![id, fps],
        )?;
        Ok(())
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
            .expect("insert snapshot")
            .id;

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
            .expect("insert payload")
            .id;
        assert!(id > 0);
        assert_eq!(store.list_active().expect("table intact").len(), 1);
    }

    /// Previous and applied value of every active entry.
    fn active_values(store: &RollbackStore) -> Vec<(String, String)> {
        store
            .list_active()
            .expect("list")
            .into_iter()
            .map(|entry| (entry.previous_value, entry.applied_value))
            .collect()
    }

    #[test]
    fn keeps_one_entry_per_setting_with_its_first_value() {
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        let record = |previous: &str, applied: &str| {
            store
                .record_snapshot("network_dns", "Wi-Fi", previous, applied)
                .expect("snapshot")
        };
        record("10.0.0.2", "Google");
        let second = record("8.8.8.8", "Cloudflare");
        assert_eq!(
            active_values(&store),
            [("10.0.0.2".into(), "Cloudflare".into())]
        );

        // A failed change leaves the entry as the previous one left it.
        store.cancel_snapshot(&second).expect("cancel");
        assert_eq!(
            active_values(&store),
            [("10.0.0.2".into(), "Google".into())]
        );

        store
            .close_if_original("network_dns", "Wi-Fi", "9.9.9.9")
            .expect("still changed");
        assert_eq!(active_values(&store).len(), 1);
        store
            .close_if_original("network_dns", "Wi-Fi", "10.0.0.2")
            .expect("back to the original");
        assert!(active_values(&store).is_empty());

        let only = record("10.0.0.2", "Google");
        store.cancel_snapshot(&only).expect("cancel");
        assert!(active_values(&store).is_empty());
    }

    #[test]
    fn merges_repeated_entries_from_older_versions() {
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        {
            let conn = store.conn.lock().expect("lock");
            conn.execute_batch(
                "INSERT INTO rollback_entries
                     (category, tweak_key, previous_value, applied_value, created_at_unix, active)
                 VALUES ('network_dns', 'Wi-Fi', 'first', 'Google', 1, 0),
                        ('network_dns', 'Wi-Fi', 'original', 'Google', 2, 1),
                        ('network_dns', 'Wi-Fi', '8.8.8.8', 'Quad9', 3, 1),
                        ('network_dns', 'Ethernet', 'other', 'Quad9', 3, 1),
                        ('network_dns', 'Wi-Fi', '9.9.9.9', 'DHCP', 4, 1);",
            )
            .expect("old entries");
        }
        store.init_schema().expect("upgrade");
        let merged = [
            ("other".to_string(), "Quad9".to_string()),
            ("original".to_string(), "DHCP".to_string()),
        ];
        assert_eq!(active_values(&store), merged);
        store.init_schema().expect("a second start changes nothing");
        assert_eq!(active_values(&store), merged);
    }

    #[test]
    fn upgrades_databases_without_fps_columns() {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch(
            "CREATE TABLE perf_sessions (id INTEGER PRIMARY KEY AUTOINCREMENT, game TEXT NOT NULL,
                 started_at_unix INTEGER NOT NULL, duration_secs INTEGER NOT NULL,
                 cpu_avg REAL NOT NULL, ram_free_min_mb INTEGER NOT NULL, gpu_avg REAL,
                 gpu_temp_max REAL, gpu_power_limit_w REAL, gpu_power_max_w REAL,
                 power_limited_share REAL NOT NULL, heat_limited_share REAL NOT NULL,
                 fps_cap INTEGER, fps_cap_low INTEGER NOT NULL, fps_seen INTEGER);
             INSERT INTO perf_sessions VALUES
                 (1, 'valorant', 1, 600, 30, 4000, 50, 70, 45, 75, 0, 0, NULL, 0, 140);",
        )
        .expect("old schema");
        let store = RollbackStore {
            conn: Mutex::new(conn),
        };
        store.init_schema().expect("upgrade");
        store.init_schema().expect("a second start changes nothing");
        let rows = store.list_perf_sessions().expect("list");
        assert_eq!((rows[0].fps_seen, rows[0].fps_avg), (Some(140), None));
    }

    #[test]
    fn stores_perf_sessions_newest_first_with_player_fps() {
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        let mut session = PerfSession {
            id: 0,
            game: "teamfight_tactics".into(),
            started_at_unix: 100,
            duration_secs: 600,
            cpu_avg: 30.0,
            ram_free_min_mb: 4000,
            gpu_avg: Some(55.0),
            gpu_temp_max: Some(72.0),
            gpu_power_limit_w: Some(45.0),
            gpu_power_max_w: Some(75.0),
            power_limited_share: 1.0,
            heat_limited_share: 0.0,
            fps_cap: Some(60),
            fps_cap_low: true,
            fps_seen: None,
            fps_avg: Some(118.4),
            fps_low: Some(71.0),
            cpu_thread_avg: Some(64.5),
            bottleneck: Bottleneck::None,
        };
        let first = store.insert_perf_session(&session).expect("insert");
        session.gpu_avg = None;
        session.fps_cap = None;
        session.fps_cap_low = false;
        store.insert_perf_session(&session).expect("insert");
        store.set_perf_session_fps(first, Some(118)).expect("fps");

        let rows = store.list_perf_sessions().expect("list");
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].gpu_avg, rows[0].fps_seen), (None, None));
        assert_eq!(rows[1].fps_seen, Some(118));
        assert_eq!(
            (rows[1].fps_avg, rows[1].fps_low),
            (Some(118.4), Some(71.0))
        );
        assert_eq!(rows[1].cpu_thread_avg, Some(64.5));
        assert_eq!(rows[1].bottleneck, Bottleneck::FpsCap);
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
