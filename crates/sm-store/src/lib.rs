//! SQLite persistence for SkillManager — the single source of truth.
//!
//! Schema evolves through sequential migrations tracked by
//! `PRAGMA user_version`. Every migration runs in its own transaction.

mod migrations;
mod repos;

use sm_domain::DomainError;
use std::path::Path;
use std::sync::Mutex;

/// Thread-safe handle around one connection. A single-user desktop app does
/// not need a pool; revisit only if profiling says otherwise.
pub struct Store {
    pub(crate) conn: Mutex<rusqlite::Connection>,
}

impl Store {
    /// Open (creating if needed) the database at `path` and migrate to latest.
    pub fn open(path: &Path) -> Result<Self, DomainError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| DomainError::Storage(format!("create data dir: {e}")))?;
        }
        let conn = rusqlite::Connection::open(path)
            .map_err(|e| DomainError::Storage(format!("open db: {e}")))?;
        Self::init(conn)
    }

    /// In-memory database (tests, ephemeral embeds).
    pub fn open_in_memory() -> Result<Self, DomainError> {
        let conn = rusqlite::Connection::open_in_memory()
            .map_err(|e| DomainError::Storage(format!("open in-memory db: {e}")))?;
        Self::init(conn)
    }

    fn init(conn: rusqlite::Connection) -> Result<Self, DomainError> {
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(storage_err)?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(storage_err)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(storage_err)?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<(), DomainError> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        migrate_with(&mut conn, migrations::MIGRATIONS)
    }

    pub fn schema_version(&self) -> Result<i64, DomainError> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(storage_err)
    }

    pub fn project_count(&self) -> Result<i64, DomainError> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0))
            .map_err(storage_err)
    }
}

/// Apply every migration past the connection's current `user_version`.
///
/// Each step — its SQL batch plus the `user_version` bump — runs in one
/// explicit transaction: on any error the transaction is dropped and
/// rolled back, so the step leaves no partial DDL behind and
/// `user_version` stays at the previous step.
pub(crate) fn migrate_with(
    conn: &mut rusqlite::Connection,
    migrations: &[&str],
) -> Result<(), DomainError> {
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(storage_err)?;
    for (index, sql) in migrations.iter().enumerate() {
        let target = (index + 1) as i64;
        if version < target {
            let tx = conn.transaction().map_err(storage_err)?;
            tx.execute_batch(sql).map_err(storage_err)?;
            tx.pragma_update(None, "user_version", target)
                .map_err(storage_err)?;
            tx.commit().map_err(storage_err)?;
        }
    }
    Ok(())
}

pub(crate) fn storage_err(e: rusqlite::Error) -> DomainError {
    DomainError::Storage(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_db_migrates_to_latest() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(
            store.schema_version().unwrap(),
            migrations::MIGRATIONS.len() as i64
        );
        assert_eq!(store.project_count().unwrap(), 0);
    }

    #[test]
    fn failed_migration_step_rolls_back() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        let initial: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(initial, 0);
        // Step 1 succeeds; step 2 creates a table and then fails, so it
        // must roll back entirely rather than leave `partial_t` behind.
        let migrations = [
            "CREATE TABLE table_a (x);",
            "CREATE TABLE partial_t (x); INSERT INTO no_such_table VALUES (1);",
        ];
        let err = migrate_with(&mut conn, &migrations).unwrap_err();
        assert!(matches!(err, DomainError::Storage(_)), "{err:?}");
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1);
        let table_exists = |name: &str| -> bool {
            conn.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [name],
                |r| r.get::<_, i64>(0),
            )
            .unwrap()
                != 0
        };
        assert!(table_exists("table_a"));
        assert!(!table_exists("partial_t"));
    }
}
