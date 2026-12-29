//! The local store: one SQLite file under `~/.pelta` (or `$PELTA_HOME`).

use rusqlite::{Connection, OpenFlags};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE sessions (id TEXT PRIMARY KEY, agent TEXT NOT NULL, cwd TEXT NOT NULL, state TEXT NOT NULL, seen INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE marks (cwd TEXT PRIMARY KEY, session TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE chains (id INTEGER PRIMARY KEY, project TEXT NOT NULL, asker TEXT NOT NULL, agent TEXT NOT NULL, state TEXT NOT NULL, rounds INTEGER NOT NULL DEFAULT 0, why TEXT);
CREATE INDEX chains_asker ON chains (asker, id);
CREATE TABLE requests (id INTEGER PRIMARY KEY, chain INTEGER NOT NULL REFERENCES chains (id), round INTEGER NOT NULL, cwd TEXT NOT NULL, body TEXT NOT NULL, fingerprint TEXT, token TEXT NOT NULL, state TEXT NOT NULL, answer TEXT, delivered INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, answered INTEGER);
CREATE INDEX requests_chain ON requests (chain, id);
CREATE TABLE runners (agent TEXT PRIMARY KEY, argv TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE alerts (id INTEGER PRIMARY KEY, project TEXT NOT NULL, body TEXT NOT NULL, created INTEGER NOT NULL);
";

pub fn home() -> PathBuf {
    if let Some(home) = std::env::var_os("PELTA_HOME") {
        return PathBuf::from(home);
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".pelta")
}

pub fn open() -> Result<Connection, String> {
    let home = home();
    std::fs::create_dir_all(&home).map_err(|e| format!("cannot create {}: {e}", home.display()))?;
    let path = home.join("pelta.db");
    let db = Connection::open(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let _ = db.busy_timeout(Duration::from_secs(5));
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if version == 0 {
        db.execute_batch(&format!(
            "PRAGMA journal_mode = WAL; BEGIN; {SCHEMA} PRAGMA user_version = {VERSION}; COMMIT;"
        ))
        .map_err(|e| format!("cannot set up {}: {e}", path.display()))?;
    } else if version != VERSION {
        return Err(format!(
            "{} was written by a newer pelta (store version {version})",
            path.display()
        ));
    }
    Ok(db)
}

/// For hooks: opens the store only if it already exists, so a machine that never used Pelta pays nothing.
pub fn open_existing() -> Option<Connection> {
    let path = home().join("pelta.db");
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = db.busy_timeout(Duration::from_millis(200));
    Some(db)
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
