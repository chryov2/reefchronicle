//! Local SQLite database owned by the Rust host. The frontend never opens it directly.

pub mod analysis;
pub mod dives;
pub mod jobs;
pub mod media;
pub mod models;
pub mod provenance;
pub mod reef;
pub mod settings;
pub mod taxa;
pub mod telemetry;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::{Connection, OpenFlags};

use crate::error::{AppError, AppResult};

/// Ordered, embedded migrations. Append new files; never edit applied ones.
const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_init", include_str!("migrations/0001_init.sql")),
    (
        "0002_telemetry",
        include_str!("migrations/0002_telemetry.sql"),
    ),
    (
        "0003_analysis",
        include_str!("migrations/0003_analysis.sql"),
    ),
    (
        "0004_taxonomy_passport",
        include_str!("migrations/0004_taxonomy_passport.sql"),
    ),
    ("0005_reef", include_str!("migrations/0005_reef.sql")),
    ("0006_sync", include_str!("migrations/0006_sync.sql")),
    (
        "0007_sync_merge",
        include_str!("migrations/0007_sync_merge.sql"),
    ),
    (
        "0008_condition_suggestion",
        include_str!("migrations/0008_condition_suggestion.sql"),
    ),
    (
        "0009_media_notes",
        include_str!("migrations/0009_media_notes.sql"),
    ),
];

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Self::init(conn)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> AppResult<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn migrate(&self) -> AppResult<()> {
        let mut conn = self.lock();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                name TEXT PRIMARY KEY,
                applied_at TEXT NOT NULL
            );",
        )?;
        for (name, sql) in MIGRATIONS {
            let applied: bool = conn.query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE name = ?1",
                [name],
                |r| r.get::<_, i64>(0).map(|n| n > 0),
            )?;
            if applied {
                continue;
            }
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.execute(
                "INSERT INTO schema_migrations (name, applied_at) VALUES (?1, ?2)",
                rusqlite::params![name, now()],
            )?;
            tx.commit()?;
            log::info!("applied migration {name}");
        }
        Ok(())
    }

    pub fn applied_migrations(&self) -> AppResult<Vec<String>> {
        let conn = self.lock();
        let mut stmt = conn.prepare("SELECT name FROM schema_migrations ORDER BY name")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

/// Current time as ISO-8601 UTC with millisecond precision.
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Time-ordered unique id (UUIDv7) for every record created on this desktop.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

pub fn not_found(what: &str, id: &str) -> AppError {
    AppError::NotFound(format!("{what} {id} not found"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_once_and_are_idempotent() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(
            db.applied_migrations().unwrap(),
            MIGRATIONS
                .iter()
                .map(|(n, _)| n.to_string())
                .collect::<Vec<_>>()
        );
        db.migrate().unwrap();
        assert_eq!(db.applied_migrations().unwrap().len(), MIGRATIONS.len());
        let conn = db.lock();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM media_assets", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn file_database_persists_across_opens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite");
        {
            let db = Db::open(&path).unwrap();
            db.lock()
                .execute(
                    "INSERT INTO settings (key, value, updated_at) VALUES ('a', 'b', ?1)",
                    [now()],
                )
                .unwrap();
        }
        let db = Db::open(&path).unwrap();
        let v: String = db
            .lock()
            .query_row("SELECT value FROM settings WHERE key = 'a'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(v, "b");
    }

    #[test]
    fn ids_are_time_ordered() {
        let a = new_id();
        let b = new_id();
        assert!(a <= b);
        assert_eq!(a.len(), 36);
    }
}
