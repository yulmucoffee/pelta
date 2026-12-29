//! Runs `pelta` the way an agent does (a new process per event, JSON on stdin) and prints how
//! long each run took, start to exit.
//!
//! usage: pelta-probe <path to pelta> [runs]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const EVENT: &str = r#"{"session_id":"0b6f2c1e-8f0a-4d2b-9a43-5e1b7c9d2f10","transcript_path":"/home/dev/.claude/projects/app/0b6f2c1e.jsonl","cwd":"/home/dev/app","hook_event_name":"PostToolUse","tool_name":"Edit","tool_input":{"file_path":"/home/dev/app/src/api/user.ts","old_string":"createUser(email)","new_string":"createUser({ email, role })"},"tool_response":{"filePath":"/home/dev/app/src/api/user.ts","success":true}}"#;
const WARM_UP_RUNS: usize = 20;
const OTHER_LOOPS_IN_STORE: usize = 2_000;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(pelta) = args.next() else {
        eprintln!("usage: pelta-probe <path to pelta> [runs]");
        std::process::exit(2);
    };
    let runs: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(1000);
    let work = std::env::temp_dir().join(format!("pelta-probe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let unused = work.join("unused");
    let used = work.join("used");
    std::fs::create_dir_all(&unused).expect("temp dir");
    seed(&pelta, &used);

    let size = std::fs::metadata(&pelta).map(|m| m.len()).unwrap_or(0);
    println!(
        "binary {:.2} MB, {runs} runs each",
        size as f64 / 1_048_576.0
    );
    let hook = ["hook", "claude-code", "PostToolUse"];
    measure(
        "starts and exits (--version)",
        &pelta,
        &["--version"],
        &unused,
        runs,
    );
    measure("hook, Pelta never used here", &pelta, &hook, &unused, runs);
    measure("hook, store with 2,000 loops", &pelta, &hook, &used, runs);
    let _ = std::fs::remove_dir_all(&work);
}

fn measure(label: &str, pelta: &str, args: &[&str], home: &Path, runs: usize) {
    for _ in 0..WARM_UP_RUNS {
        run_once(pelta, args, home);
    }
    let mut times: Vec<Duration> = (0..runs).map(|_| run_once(pelta, args, home)).collect();
    times.sort();
    let at = |p: f64| times[((times.len() - 1) as f64 * p) as usize].as_secs_f64() * 1000.0;
    println!(
        "{label:<30} p50={:.2}ms p95={:.2}ms p99={:.2}ms max={:.2}ms",
        at(0.50),
        at(0.95),
        at(0.99),
        at(1.0),
    );
}

fn run_once(pelta: &str, args: &[&str], home: &Path) -> Duration {
    let start = Instant::now();
    let mut child = Command::new(pelta)
        .args(args)
        .env("PELTA_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("pelta runs");
    // A run that needs no input, like `--version`, can be gone before the write lands.
    let _ = child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(EVENT.as_bytes());
    child.wait().expect("pelta exits");
    start.elapsed()
}

/// Lets `pelta` create its own store, then fills it so the hook's lookup has something to skip.
fn seed(pelta: &str, home: &Path) -> PathBuf {
    let created = Command::new(pelta)
        .args(["runner", "set", "probe", "true"])
        .env("PELTA_HOME", home)
        .stdout(Stdio::null())
        .status()
        .expect("pelta runs");
    assert!(created.success(), "pelta could not create its store");
    let path = home.join("pelta.db");
    let db = rusqlite::Connection::open(&path).expect("store opens");
    db.execute_batch(&format!(
        "BEGIN;
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {OTHER_LOOPS_IN_STORE})
         INSERT INTO chains (id, project, asker, agent, state, rounds)
         SELECT i, '/home/dev/app/.git', 'session-' || i, 'claude', 'passed', 2 FROM n;
         INSERT INTO requests (chain, round, cwd, body, token, state, answer, delivered, created, answered)
         SELECT id, 2, '/home/dev/app', 'run the tests and report what fails', 't', 'pass', '42 tests passed', 1, 0, 0 FROM chains;
         COMMIT;"
    ))
    .expect("store accepts rows");
    path
}
