//! Running another agent for one request, without a person: the agent's own official command,
//! started once, with the permissions its owner gave it.

use crate::ask::{settle, MAX_ROUNDS};
use crate::store;
use crate::text::clip;
use rusqlite::{Connection, OptionalExtension};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Agents Pelta knows how to start. `{prompt}` is replaced by the request.
const BUILT_IN: &[(&str, &[&str])] = &[
    ("claude", &["claude", "-p", "{prompt}"]),
    ("codex", &["codex", "exec", "{prompt}"]),
];
/// A run that has not finished by then is stopped, so nothing is left running forever.
const MAX_RUN: Duration = Duration::from_secs(30 * 60);

pub fn argv(db: &Connection, agent: &str) -> Option<Vec<String>> {
    let stored: Option<String> = db
        .query_row(
            "SELECT argv FROM runners WHERE agent = ?1",
            [agent],
            |row| row.get(0),
        )
        .optional()
        .unwrap_or(None);
    if let Some(stored) = stored {
        return serde_json::from_str(&stored).ok();
    }
    BUILT_IN
        .iter()
        .find(|(name, _)| *name == agent)
        .map(|(_, argv)| argv.iter().map(|part| part.to_string()).collect())
}

pub fn is_customised(db: &Connection, agent: &str) -> bool {
    db.query_row(
        "SELECT 1 FROM runners WHERE agent = ?1",
        [agent],
        |_| Ok(()),
    )
    .optional()
    .unwrap_or(None)
    .is_some()
}

pub fn list(db: &Connection) -> String {
    let mut lines = Vec::new();
    let mut names: Vec<String> = BUILT_IN.iter().map(|(name, _)| name.to_string()).collect();
    if let Ok(mut statement) = db.prepare("SELECT agent FROM runners ORDER BY agent") {
        if let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) {
            for name in rows.flatten() {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    for name in names {
        if let Some(argv) = argv(db, &name) {
            lines.push(format!("{name}: {}", argv.join(" ")));
        }
    }
    lines.join("\n")
}

pub fn set(db: &Connection, agent: &str, argv: &[String]) -> Result<(), String> {
    let mut argv = argv.to_vec();
    if !argv.iter().any(|part| part.contains("{prompt}")) {
        argv.push("{prompt}".to_string());
    }
    let stored = serde_json::to_string(&argv).map_err(|e| e.to_string())?;
    db.execute(
        "INSERT INTO runners (agent, argv) VALUES (?1, ?2) ON CONFLICT (agent) DO UPDATE SET argv = ?2",
        (agent, stored),
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Starts `pelta run <id>` on its own, so it outlives the command that asked.
pub fn start(id: i64) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(exe);
    command
        .args(["run", &id.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    command.spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn prompt(id: i64, round: i64, body: &str) -> String {
    format!(
        "Another coding agent working in this repository asks you to check something for it (request r{id}, round {round} of {MAX_ROUNDS}):

{body}

Do the check yourself with your normal tools, for example by running the project's own test command. Do not edit files: the asker makes the changes.
When you are done, report once by running one of these shell commands:
  pelta answer --pass \"<one-line result>\"
  pelta answer --fail \"<what failed, with the failing output>\"
  pelta answer --blocked \"<why you could not do it>\"
`pelta` only carries your report. It does not run anything for you."
    )
}

/// The detached half of `pelta ask`: runs the agent, and answers for it if it leaves without answering.
pub fn run(id: i64) {
    let Ok(mut db) = store::open() else { return };
    let row: Option<(i64, String, String, String, String)> = db
        .query_row(
            "SELECT r.round, r.cwd, r.body, r.token, c.agent FROM requests r JOIN chains c ON c.id = r.chain WHERE r.id = ?1 AND r.state = 'running'",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .optional()
        .unwrap_or(None);
    let Some((round, cwd, body, token, agent)) = row else {
        return;
    };
    let Some(argv) = argv(&db, &agent) else {
        settle(&mut db, id, "blocked", &format!("Pelta has no command for `{agent}`. Set one with: pelta runner set {agent} <command...>"));
        return;
    };
    let prompt = prompt(id, round, &body);
    let argv: Vec<String> = argv
        .iter()
        .map(|part| part.replace("{prompt}", &prompt))
        .collect();

    let runs = store::home().join("runs");
    let _ = std::fs::create_dir_all(&runs);
    let log_path = runs.join(format!("r{id}.log"));
    let log = std::fs::File::create(&log_path).ok();
    let mut command = Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .env("PELTA_REQUEST", format!("r{id}"))
        .env("PELTA_TOKEN", &token)
        .env("PELTA_SESSION", format!("run:r{id}"));
    // The agent reports with `pelta answer`, so this binary has to be on its PATH.
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.to_path_buf()))
    {
        let mut paths = vec![dir];
        paths.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        if let Ok(joined) = std::env::join_paths(paths) {
            command.env("PATH", joined);
        }
    }
    match log
        .as_ref()
        .and_then(|file| file.try_clone().ok().zip(file.try_clone().ok()))
    {
        Some((out, err)) => {
            command.stdout(out).stderr(err);
        }
        None => {
            command.stdout(Stdio::null()).stderr(Stdio::null());
        }
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            settle(&mut db, id, "blocked", &format!("could not start `{}`: {error}. Check it is installed, or set another command with: pelta runner set {agent} <command...>", argv[0]));
            return;
        }
    };
    let started = Instant::now();
    let exit = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < MAX_RUN => {
                std::thread::sleep(Duration::from_millis(100))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let said = std::fs::read(&log_path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let why = match exit {
        Some(status) => format!("{agent} finished without answering ({status})."),
        None => format!(
            "{agent} was stopped after {} minutes without answering.",
            MAX_RUN.as_secs() / 60
        ),
    };
    // Does nothing if the agent already answered.
    settle(
        &mut db,
        id,
        "blocked",
        &format!("{why} It said:\n{}", clip(&said, 1_200)),
    );
}
