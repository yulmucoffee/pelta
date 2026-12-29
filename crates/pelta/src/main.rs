//! `pelta`: the command agent hooks call.
//!
//! Step 0 only measures. `pelta hook <event>` reads the hook's JSON from stdin and exits
//! without printing, which is the fastest a hook can be. With the `probe-sqlite` feature it
//! also opens the local copy and reads one row, which is the least a real hook will do.

use std::io::Read;
use std::process::ExitCode;

/// Hook input is small JSON. Anything larger is not ours to read.
const STDIN_LIMIT: u64 = 1 << 20;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--version") | Some("-V") => {
            println!("pelta {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("hook") => {
            hook();
            // A hook never fails the agent's turn: whatever went wrong, the agent carries on.
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: pelta hook <event> | pelta --version");
            ExitCode::from(2)
        }
    }
}

fn hook() {
    let mut input = Vec::new();
    let _ = std::io::stdin().take(STDIN_LIMIT).read_to_end(&mut input);
    #[cfg(feature = "probe-sqlite")]
    probe_sqlite();
}

#[cfg(feature = "probe-sqlite")]
fn probe_sqlite() {
    use rusqlite::{Connection, OpenFlags};
    let Some(path) = std::env::var_os("PELTA_PROBE_DB") else {
        return;
    };
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(db) = Connection::open_with_flags(path, flags) else {
        return;
    };
    let _: Result<i64, _> = db.query_row(
        "SELECT seq FROM changes WHERE project = ?1 ORDER BY seq DESC LIMIT 1",
        ["demo"],
        |row| row.get(0),
    );
}
