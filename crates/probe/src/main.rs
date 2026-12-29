//! Runs `pelta hook` many times as a harness would (a new process per event, JSON on stdin)
//! and prints how long each run took, start to exit.
//!
//! usage: pelta-probe <path to pelta> [runs] [db]
//! With `db`, creates a local SQLite file shaped like the local copy and points the hook at it.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PAYLOAD: &str = r#"{"session_id":"0b6f2c1e-8f0a-4d2b-9a43-5e1b7c9d2f10","transcript_path":"/home/dev/.claude/projects/app/0b6f2c1e.jsonl","cwd":"/home/dev/app","hook_event_name":"PostToolUse","tool_name":"Edit","tool_input":{"file_path":"/home/dev/app/src/api/user.ts","old_string":"createUser(email)","new_string":"createUser({ email, role })"},"tool_response":{"filePath":"/home/dev/app/src/api/user.ts","success":true}}"#;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(bin) = args.next() else {
        eprintln!("usage: pelta-probe <path to pelta> [runs] [db]");
        std::process::exit(2);
    };
    let runs: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(1000);
    let db = args.next();
    if let Some(db) = &db {
        seed(db);
    }

    // Warm the page cache: a harness calls the hook all day, so the cold first run is not the cost.
    for _ in 0..20 {
        run_once(&bin, db.as_deref());
    }
    let mut times: Vec<Duration> = (0..runs).map(|_| run_once(&bin, db.as_deref())).collect();
    times.sort();

    let size = std::fs::metadata(&bin).map(|m| m.len()).unwrap_or(0);
    let at = |p: f64| times[((times.len() - 1) as f64 * p) as usize].as_secs_f64() * 1000.0;
    println!(
        "runs={runs} db={} binary={:.2}MB p50={:.2}ms p95={:.2}ms p99={:.2}ms max={:.2}ms",
        if db.is_some() { "yes" } else { "no" },
        size as f64 / 1_048_576.0,
        at(0.50),
        at(0.95),
        at(0.99),
        at(1.0),
    );
}

fn run_once(bin: &str, db: Option<&str>) -> Duration {
    let mut command = Command::new(bin);
    command
        .args(["hook", "post-tool-use"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(db) = db {
        command.env("PELTA_PROBE_DB", db);
    }
    let start = Instant::now();
    let mut child = command.spawn().expect("pelta binary runs");
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(PAYLOAD.as_bytes())
        .expect("hook reads stdin");
    child.wait().expect("hook exits");
    start.elapsed()
}

/// A local copy with 10,000 changes across 20 projects, so the read is an index lookup, not a scan of one row.
fn seed(path: &str) {
    let _ = std::fs::remove_file(path);
    let mut db = rusqlite::Connection::open(path).expect("probe db opens");
    db.execute_batch(
        "PRAGMA journal_mode = WAL;
         CREATE TABLE changes (project TEXT NOT NULL, seq INTEGER NOT NULL, body TEXT NOT NULL, PRIMARY KEY (project, seq)) WITHOUT ROWID;",
    )
    .expect("schema");
    let tx = db.transaction().expect("transaction");
    for seq in 0..10_000 {
        let project = if seq % 20 == 0 {
            "demo".to_string()
        } else {
            format!("p{}", seq % 20)
        };
        tx.execute(
            "INSERT INTO changes (project, seq, body) VALUES (?1, ?2, ?3)",
            (
                project,
                seq,
                "claim src/api/user.ts by dana/codex: change createUser signature",
            ),
        )
        .expect("insert");
    }
    tx.commit().expect("commit");
}
