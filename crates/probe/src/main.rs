//! Runs `pelta` the way an agent does (a new process per event, JSON on stdin) and prints how
//! long each run took, start to exit.
//!
//! usage: pelta-probe <path to pelta> [runs]

use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const WARM_UP_RUNS: usize = 20;
/// Sessions that each changed a file, are not merged yet, and left a note about it.
const SESSIONS: usize = 50;
/// What is added between two runs of what brings the ledger up to date. An agent has it run after
/// every change, so this is more than there ever is.
const EVENTS_SINCE: usize = 25;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(pelta) = args.next() else {
        eprintln!("usage: pelta-probe <path to pelta> [runs]");
        std::process::exit(2);
    };
    let pelta = std::fs::canonicalize(pelta).expect("pelta is there");
    let runs: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(1000);
    let root = std::env::temp_dir().join(format!("pelta-probe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let project = root.join("shop");
    std::fs::create_dir_all(&project).expect("temp dir");
    git(&project, &["init", "-q", "-b", "main"]);
    let probe = Probe {
        pelta,
        project,
        runs,
    };
    let (unused, used) = (root.join("unused"), root.join("used"));
    probe.fill(&used);

    let size = std::fs::metadata(&probe.pelta).map_or(0, |meta| meta.len());
    println!(
        "binary {:.2} MB, {runs} runs each",
        size as f64 / 1_048_576.0
    );
    let edit = event(
        "probe",
        "Edit",
        json!({"file_path": probe.project.join("file7.ts"), "new_string": "createUser({ email, role })"}),
    );
    let command = event("probe", "Bash", json!({"command": "git status"}));
    let (hook, version) = (["hook", "claude-code", "PreToolUse"], ["--version"]);
    probe.measure(
        "starts and exits (--version)",
        &version,
        &Value::Null,
        &unused,
    );
    probe.measure("before a command", &hook, &command, &used);
    probe.measure("before an edit, a new project", &hook, &edit, &unused);
    probe.measure("before an edit, a busy project", &hook, &edit, &used);
    let _ = std::fs::remove_dir_all(&root);
}

struct Probe {
    pelta: PathBuf,
    project: PathBuf,
    runs: usize,
}

impl Probe {
    fn measure(&self, label: &str, args: &[&str], input: &Value, home: &Path) {
        let input = self.here(input);
        for _ in 0..WARM_UP_RUNS {
            self.run(args, &input, home);
        }
        let mut times = Vec::new();
        for run in 0..self.runs {
            times.push(self.run(args, &input, home));
            if run % EVENTS_SINCE == 0 {
                self.run(&["tend", "claude-code", "Stop"], &input, home);
            }
        }
        times.sort();
        let at = |p: f64| times[((times.len() - 1) as f64 * p) as usize].as_secs_f64() * 1000.0;
        println!(
            "{label:<32} p50={:.2}ms p95={:.2}ms p99={:.2}ms max={:.2}ms",
            at(0.50),
            at(0.95),
            at(0.99),
            at(1.0),
        );
    }

    fn here(&self, input: &Value) -> String {
        let mut input = input.clone();
        if input.is_object() {
            input["cwd"] = json!(self.project);
        }
        input.to_string()
    }

    fn run(&self, args: &[&str], input: &str, home: &Path) -> Duration {
        let start = Instant::now();
        let mut child = Command::new(&self.pelta)
            .args(args)
            .env("PELTA_HOME", home)
            .env_remove("CODEX_THREAD_ID")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .current_dir(&self.project)
            .spawn()
            .expect("pelta runs");
        // A run that needs no input, like `--version`, can be gone before the write lands.
        let mut stdin = child.stdin.take().expect("stdin is piped");
        let _ = stdin.write_all(input.as_bytes());
        drop(stdin);
        child.wait().expect("pelta exits");
        start.elapsed()
    }

    /// Lets `pelta` itself write all it would have by now.
    fn fill(&self, home: &Path) {
        for session in 0..SESSIONS {
            let name = format!("session-{session}");
            let file = self.project.join(format!("file{session}.ts"));
            std::fs::write(&file, "changed\n").expect("file is written");
            for (tool, input) in [
                ("Edit", json!({"file_path": file, "new_string": "x"})),
                (
                    "Bash",
                    json!({"command": format!("pelta goal \"Round the refunds of shop {session}\" --topic payments")}),
                ),
                (
                    "Bash",
                    json!({"command": format!("pelta learned \"round_refund_{session} goes down to the next 10\"")}),
                ),
            ] {
                let input = self.here(&event(&name, tool, input));
                self.run(&["hook", "claude-code", "PreToolUse"], &input, home);
            }
        }
        let stop = self.here(&json!({"session_id": "session-0"}));
        self.run(&["tend", "claude-code", "Stop"], &stop, home);
    }
}

fn event(session: &str, tool: &str, input: Value) -> Value {
    json!({"session_id": session, "tool_name": tool, "tool_input": input})
}

fn git(folder: &Path, args: &[&str]) {
    let status = Command::new("git").args(args).current_dir(folder).status();
    assert!(status.is_ok_and(|status| status.success()), "git {args:?}");
}
