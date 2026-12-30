//! Runs `pelta` the way an agent does (a new process per event, JSON on stdin) and prints how
//! long each run took, start to exit.
//!
//! usage: pelta-probe <path to pelta> [runs]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const WARM_UP_RUNS: usize = 20;
/// As many sessions as Pelta keeps for one project.
const SESSIONS: usize = 60;

struct Probe {
    pelta: String,
    home: PathBuf,
    folder: PathBuf,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(pelta) = args.next() else {
        eprintln!("usage: pelta-probe <path to pelta> [runs]");
        std::process::exit(2);
    };
    let runs: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(1000);
    let size = std::fs::metadata(&pelta).map(|m| m.len()).unwrap_or(0);
    let pelta = std::fs::canonicalize(&pelta)
        .expect("pelta is there")
        .to_string_lossy()
        .into_owned();
    let work = std::env::temp_dir().join(format!("pelta-probe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let folder = work.join("shop");
    std::fs::create_dir_all(&folder).expect("temp dir");
    git(&work, &["init", "-q", "--bare", "hub.git"]);
    git(&folder, &["init", "-q"]);
    git(&folder, &["remote", "add", "origin", "../hub.git"]);

    let unused = Probe {
        pelta: pelta.clone(),
        home: work.join("unused"),
        folder: folder.clone(),
    };
    let used = Probe {
        pelta,
        home: work.join("used"),
        folder,
    };
    std::fs::create_dir_all(&used.home).expect("temp dir");
    for session in 0..SESSIONS {
        used.hook("PreToolUse", &used.edit(&format!("session-{session}")));
    }
    used.run(&["sync", "on"], "");

    println!(
        "binary {:.2} MB, {runs} runs each",
        size as f64 / 1_048_576.0
    );
    let edit = used.edit("session-0");
    let step = edit.replace("PreToolUse", "PostToolUse");
    measure("starts and exits (--version)", runs, || {
        used.run(&["--version"], "");
    });
    measure("Pelta never used here", runs, || {
        unused.hook("PreToolUse", &edit);
    });
    measure("before a change, shared", runs, || {
        used.hook("PreToolUse", &edit);
    });
    measure("after a change, shared", runs, || {
        used.hook("PostToolUse", &step);
    });
    let _ = std::fs::remove_dir_all(&work);
}

fn git(folder: &Path, args: &[&str]) {
    let status = Command::new("git").args(args).current_dir(folder).status();
    assert!(status.is_ok_and(|status| status.success()), "git {args:?}");
}

impl Probe {
    fn edit(&self, session: &str) -> String {
        let file = self.folder.join("src/api/user.ts");
        let quoted = |path: &Path| path.to_string_lossy().replace('\\', "\\\\");
        format!(
            r#"{{"session_id":"{session}","cwd":"{}","hook_event_name":"PreToolUse","tool_name":"Edit","tool_input":{{"file_path":"{}","old_string":"createUser(email)","new_string":"createUser({{ email, role }})"}}}}"#,
            quoted(&self.folder),
            quoted(&file)
        )
    }

    fn hook(&self, event: &str, input: &str) {
        self.run(&["hook", "claude-code", event], input);
    }

    fn run(&self, args: &[&str], input: &str) {
        let mut child = Command::new(&self.pelta)
            .args(args)
            .current_dir(&self.folder)
            .env("PELTA_HOME", &self.home)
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
            .write_all(input.as_bytes());
        child.wait().expect("pelta exits");
    }
}

fn measure(label: &str, runs: usize, run: impl Fn()) {
    let time = || {
        let start = Instant::now();
        run();
        start.elapsed()
    };
    for _ in 0..WARM_UP_RUNS {
        time();
    }
    let mut times: Vec<Duration> = (0..runs).map(|_| time()).collect();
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
