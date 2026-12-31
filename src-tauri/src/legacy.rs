//! ZapBoost was called RiotBoost up to v0.5.5. This brings its settings, undo history and
//! config backups along, so the rename does not look like a fresh install.

use std::fs;
use std::path::Path;

use rusqlite::{params, Connection, OpenFlags};

use crate::error::AppResult;

const LEGACY_DIR: &str = "RiotBoost";
const LEGACY_EXE: &str = "riotboost.exe";
const DB: &str = "state.db";
const BACKUPS: &str = "backups";

/// Imports the old data unless ZapBoost already has its own. Failure only means starting fresh;
/// the old files are kept in that case.
pub fn import_data(data_dir: &Path) {
    if let Some(parent) = data_dir.parent() {
        let _ = import_from(&parent.join(LEGACY_DIR), data_dir);
    }
}

fn import_from(old: &Path, new: &Path) -> AppResult<bool> {
    let (old_db, new_db) = (old.join(DB), new.join(DB));
    if new_db.exists() || !old_db.is_file() {
        return Ok(false);
    }

    let backups = files_in(&old.join(BACKUPS));
    if !backups.is_empty() {
        let target = new.join(BACKUPS);
        fs::create_dir_all(&target)?;
        for file in &backups {
            if let Some(name) = file.file_name() {
                fs::copy(file, target.join(name))?;
            }
        }
    }

    // SQLite writes a complete copy itself, including changes still in the write-ahead log.
    let partial = new.join("state.db.import");
    let _ = fs::remove_file(&partial);
    let conn = Connection::open_with_flags(&old_db, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.execute("VACUUM INTO ?1", params![partial.to_string_lossy()])?;
    drop(conn);
    fs::rename(&partial, &new_db)?;

    // Keep the old data for as long as the old app is still installed.
    if !old.join(LEGACY_EXE).exists() {
        for file in backups {
            let _ = fs::remove_file(file);
        }
        for name in [DB, "state.db-wal", "state.db-shm"] {
            let _ = fs::remove_file(old.join(name));
        }
        let _ = fs::remove_dir(old.join(BACKUPS));
        let _ = fs::remove_dir(old);
    }
    Ok(true)
}

fn files_in(dir: &Path) -> Vec<std::path::PathBuf> {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rollback::RollbackStore;

    #[test]
    fn brings_settings_and_backups_along_once() {
        let root = std::env::temp_dir().join(format!("zapboost-legacy-{}", std::process::id()));
        let (old, new) = (root.join(LEGACY_DIR), root.join("ZapBoost"));
        fs::create_dir_all(old.join(BACKUPS)).expect("old dir");
        fs::create_dir_all(&new).expect("new dir");
        assert!(!import_from(&old, &new).expect("nothing to import"));

        // Leave the connection open while copying the files aside, so the write-ahead log still
        // holds the data, as after a crash.
        let store = RollbackStore::open(&old.join(DB)).expect("old db");
        store.set_setting("always_admin", "true").expect("setting");
        store
            .record_snapshot("network_dns", "Wi-Fi", "", "Google")
            .expect("snapshot");
        fs::write(old.join(BACKUPS).join("valorant-0.ini.bak"), "ini").expect("backup");
        assert!(old.join("state.db-wal").metadata().expect("wal").len() > 0);

        fs::write(old.join(LEGACY_EXE), "").expect("exe");
        assert!(import_from(&old, &new).expect("import"));
        assert!(old.join(DB).exists(), "kept while the old app is installed");
        drop(store);

        let imported = RollbackStore::open(&new.join(DB)).expect("new db");
        assert_eq!(
            imported.get_setting("always_admin").expect("read"),
            Some("true".into())
        );
        assert_eq!(imported.list_active().expect("list").len(), 1);
        assert_eq!(
            fs::read_to_string(new.join(BACKUPS).join("valorant-0.ini.bak")).expect("backup"),
            "ini"
        );
        assert!(!import_from(&old, &new).expect("second start"), "only once");
        drop(imported);

        fs::remove_dir_all(&new).expect("reset");
        fs::create_dir_all(&new).expect("new dir");
        fs::remove_file(old.join(LEGACY_EXE)).expect("uninstalled");
        assert!(import_from(&old, &new).expect("import"));
        assert!(new.join(DB).exists() && !old.exists());
        fs::remove_dir_all(&root).expect("cleanup");
    }
}
