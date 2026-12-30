//! The local store: one SQLite file under `~/.pelta` (or `$PELTA_HOME`).

use rusqlite::{Connection, OpenFlags};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The name in the environment that puts the store somewhere other than `~/.pelta`.
pub const HOME: &str = "PELTA_HOME";
const VERSION: i64 = 4;
/// What each store version adds to the one before it. Version 1 is `SCHEMA` without these.
const STEPS: &[(i64, &str)] = &[(
    2,
    "ALTER TABLE requests ADD COLUMN note TEXT;
ALTER TABLE runners ADD COLUMN chosen INTEGER NOT NULL DEFAULT 0;
UPDATE requests SET token = '';
CREATE TABLE passes (hash TEXT PRIMARY KEY, expires INTEGER NOT NULL) WITHOUT ROWID;",
), (
    3,
    "CREATE TABLE runs (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, parent INTEGER, agent TEXT NOT NULL, kind TEXT, request INTEGER, record TEXT, cwd TEXT NOT NULL, seen_inside INTEGER NOT NULL, began INTEGER NOT NULL, ended INTEGER);
CREATE INDEX runs_began ON runs (began);",
), (
    4,
    "CREATE TABLE teams (id TEXT PRIMARY KEY, context TEXT NOT NULL, hub TEXT NOT NULL, mine INTEGER NOT NULL, code TEXT, serial INTEGER NOT NULL DEFAULT 0, said TEXT, record BLOB, listing TEXT, checked INTEGER NOT NULL DEFAULT 0, alive INTEGER NOT NULL DEFAULT 0, busy INTEGER NOT NULL DEFAULT 0, reached INTEGER NOT NULL DEFAULT 0, unreachable TEXT, trouble TEXT) WITHOUT ROWID;
CREATE TABLE rosters (team TEXT NOT NULL, generation INTEGER NOT NULL, record BLOB NOT NULL, PRIMARY KEY (team, generation)) WITHOUT ROWID;
CREATE TABLE members (team TEXT NOT NULL, sign TEXT NOT NULL, name TEXT, since INTEGER NOT NULL, version INTEGER NOT NULL, serial INTEGER NOT NULL DEFAULT 0, digest TEXT, PRIMARY KEY (team, sign)) WITHOUT ROWID;
CREATE TABLE invites (id TEXT PRIMARY KEY, team TEXT NOT NULL, name TEXT NOT NULL, nonce TEXT NOT NULL, hub TEXT NOT NULL, version INTEGER NOT NULL, until INTEGER NOT NULL, used INTEGER NOT NULL DEFAULT 0, taken_by TEXT, twice INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
CREATE TABLE sent (request INTEGER PRIMARY KEY, item TEXT NOT NULL, member TEXT NOT NULL, round INTEGER NOT NULL, commit_id TEXT NOT NULL, at INTEGER NOT NULL, sealed BLOB NOT NULL) WITHOUT ROWID;
CREATE TABLE received (n INTEGER PRIMARY KEY AUTOINCREMENT, item TEXT NOT NULL, member TEXT NOT NULL, project TEXT NOT NULL, sealed BLOB NOT NULL, first INTEGER NOT NULL, commit_id TEXT NOT NULL, round INTEGER NOT NULL, state TEXT NOT NULL, at INTEGER NOT NULL, folder TEXT, runs INTEGER NOT NULL DEFAULT 0, ran INTEGER NOT NULL DEFAULT 0, said TEXT, why TEXT, answer BLOB, answered INTEGER NOT NULL DEFAULT 0, masked INTEGER NOT NULL DEFAULT 0, UNIQUE (item, member));
CREATE TABLE notices (id INTEGER PRIMARY KEY, about INTEGER NOT NULL, body TEXT NOT NULL);",
)];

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

/// `None` when this computer names no home folder. Pelta then keeps nothing rather than guess a place.
pub fn home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os(HOME).filter(|home| !home.is_empty()) {
        return Some(PathBuf::from(home));
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".pelta"))
}

pub fn open() -> Result<Connection, String> {
    let home = home().ok_or("this computer names no home folder to keep Pelta's file in")?;
    std::fs::create_dir_all(&home).map_err(|e| format!("cannot create {}: {e}", home.display()))?;
    only_mine(&home, true);
    let path = home.join("pelta.db");
    let db = Connection::open(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    only_mine(&path, false);
    let _ = db.busy_timeout(Duration::from_secs(5));
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if version > VERSION {
        return Err(format!(
            "{} was written by a newer pelta (store version {version})",
            path.display()
        ));
    }
    let mut changes = String::new();
    if version == 0 {
        changes.push_str("PRAGMA journal_mode = WAL; BEGIN IMMEDIATE;");
        changes.push_str(SCHEMA);
    } else if version < VERSION {
        changes.push_str("BEGIN IMMEDIATE;");
    }
    for (_, step) in STEPS.iter().filter(|(to, _)| *to > version.max(1)) {
        changes.push_str(step);
    }
    if !changes.is_empty() {
        changes.push_str(&format!("PRAGMA user_version = {VERSION}; COMMIT;"));
        if let Err(error) = db.execute_batch(&changes) {
            let _ = db.execute_batch("ROLLBACK");
            // Two commands started at once both saw the old version. The slower one finds the work done.
            let now: i64 = db
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .unwrap_or(0);
            if now != VERSION {
                return Err(format!("cannot set up {}: {error}", path.display()));
            }
        }
    }
    Ok(db)
}

/// Requests, answers and what agents printed are nobody else's to read on a shared computer.
pub fn only_mine(path: &std::path::Path, is_folder: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if is_folder { 0o700 } else { 0o600 };
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (path, is_folder);
}

/// Unpredictable bytes from the operating system, as lowercase hex.
pub fn random(bytes: usize) -> Result<String, String> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer)
        .map_err(|e| format!("the operating system gave no random numbers: {e}"))?;
    Ok(buffer.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// For hooks: opens the store only if it already exists, so a machine that never used Pelta pays nothing.
pub fn open_existing() -> Option<Connection> {
    let path = home()?.join("pelta.db");
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = db.busy_timeout(Duration::from_millis(200));
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .ok()?;
    // A store an older pelta left is brought up to date once, by whichever of us meets it first.
    if version != VERSION {
        drop(db);
        return open().ok();
    }
    Some(db)
}

/// Several changes written as one, so the disk is waited for once.
pub fn at_once(db: &Connection, changes: impl FnOnce(&Connection)) {
    match db.unchecked_transaction() {
        Ok(all) => {
            changes(&all);
            let _ = all.commit();
        }
        Err(_) => changes(db),
    }
}

pub fn now() -> i64 {
    #[cfg(feature = "dev-fake")]
    if let Some(at) = std::env::var("PELTA_TEST_NOW")
        .ok()
        .and_then(|at| at.parse().ok())
    {
        return at;
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_random_value_is_another() {
        let (one, other) = (random(16).unwrap(), random(16).unwrap());
        assert_eq!(one.len(), 32);
        assert_ne!(one, other);
    }
}
