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

/// How to ask an agent's own program whether its owner is signed in.
struct SignIn {
    program: &'static str,
    check: &'static [&'static str],
    /// What the check prints when nobody is signed in, compared without spaces or case.
    signed_out: &'static str,
    fix: &'static str,
}

const SIGN_INS: &[SignIn] = &[
    SignIn {
        program: "claude",
        check: &["auth", "status"],
        signed_out: "\"loggedin\":false",
        fix: "claude auth login",
    },
    SignIn {
        program: "codex",
        check: &["login", "status"],
        signed_out: "notloggedin",
        fix: "codex login",
    },
];
const SIGN_IN_CHECK: Duration = Duration::from_secs(5);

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
    built_in(agent)
}

/// The command for an agent Pelta knows, before anyone changed it.
pub fn built_in(agent: &str) -> Option<Vec<String>> {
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

fn program_name(program: &str) -> &str {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    name.strip_suffix(".exe").unwrap_or(name)
}

fn sign_in(program: &str) -> Option<&'static SignIn> {
    SIGN_INS
        .iter()
        .find(|known| known.program == program_name(program))
}

/// True if the program can be started: a path that exists, or a name found on PATH.
pub fn is_installed(program: &str) -> bool {
    if program.contains(['/', '\\']) {
        return std::path::Path::new(program).is_file();
    }
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    let endings: &[&str] = if cfg!(windows) {
        &["", ".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::split_paths(&path).any(|dir| {
        endings
            .iter()
            .any(|ending| dir.join(format!("{program}{ending}")).is_file())
    })
}

/// Asks the agent's own program. `None` when it does not say, so Pelta never guesses.
fn is_signed_out(program: &str) -> Option<&'static SignIn> {
    let known = sign_in(program)?;
    let mut child = Command::new(program)
        .args(known.check)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let started = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if started.elapsed() > SIGN_IN_CHECK {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output().ok()?;
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let said: String = said
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    said.contains(known.signed_out).then_some(known)
}

/// What stands between a person and asking this agent, if anything.
fn trouble(db: &Connection, agent: &str, ask_the_program: bool) -> Option<String> {
    let program = argv(db, agent)?.into_iter().next()?;
    if !is_installed(&program) {
        return Some("not installed".to_string());
    }
    if ask_the_program {
        if let Some(known) = is_signed_out(&program) {
            return Some(format!("signed out: run `{}`", known.fix));
        }
    }
    None
}

/// What to do after an agent was unavailable, from what it said on its way out.
pub fn way_back(db: &Connection, agent: &str, said: &str) -> String {
    let program = argv(db, agent).and_then(|argv| argv.into_iter().next());
    advice(agent, said, program.as_deref().and_then(sign_in))
}

fn advice(agent: &str, said: &str, known: Option<&SignIn>) -> String {
    let again = "run the same `pelta ask` again";
    if said.starts_with("could not start") {
        return format!(
            "your person installs it or sets another command with `pelta runner set {agent} <command...>`, then you {again}"
        );
    }
    let lower = said.to_lowercase();
    let about_sign_in = [
        "authenticat",
        "log in",
        "login",
        "logged in",
        "sign in",
        "api key",
    ]
    .iter()
    .any(|word| lower.contains(word));
    match known.filter(|_| about_sign_in) {
        Some(known) => format!(
            "your person signs in with `{}`, then you {again}",
            known.fix
        ),
        None => format!("show your person what {agent} said; when it is fixed, {again}"),
    }
}

pub struct Agent {
    pub name: String,
    pub command: String,
    /// Why asking it would not work right now, if Pelta can tell.
    pub trouble: Option<String>,
}

impl Agent {
    pub fn line(&self) -> String {
        match &self.trouble {
            Some(trouble) => format!("{}: {}   ({trouble})", self.name, self.command),
            None => format!("{}: {}", self.name, self.command),
        }
    }
}

/// Asking each program whether its owner is signed in takes a moment, so only setup does it.
pub fn agents(db: &Connection, ask_the_programs: bool) -> Vec<Agent> {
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
    names
        .into_iter()
        .filter_map(|name| {
            let command = argv(db, &name)?.join(" ");
            let trouble = trouble(db, &name, ask_the_programs);
            Some(Agent {
                name,
                command,
                trouble,
            })
        })
        .collect()
}

pub fn list(db: &Connection) -> String {
    let lines: Vec<String> = agents(db, false).iter().map(Agent::line).collect();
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
    on_its_own(&mut command);
    command.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Cuts a child loose from the terminal and the process that starts it.
pub fn on_its_own(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const HANDLE_FLAG_INHERIT: u32 = 1;
        #[link(name = "kernel32")]
        extern "system" {
            fn SetHandleInformation(handle: *mut std::ffi::c_void, mask: u32, flags: u32) -> i32;
        }
        // Windows gives a child every handle marked for inheriting, and ours were marked by whoever
        // started us. A child that kept them would keep that caller waiting for our output until it ends.
        for handle in [
            std::io::stdin().as_raw_handle(),
            std::io::stdout().as_raw_handle(),
            std::io::stderr().as_raw_handle(),
        ] {
            // SAFETY: these are this process's own standard handles, open for its whole life.
            // The call only clears a flag, and refuses a handle that is not valid.
            unsafe {
                SetHandleInformation(handle.cast(), HANDLE_FLAG_INHERIT, 0);
            }
        }
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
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
        .env_remove("PELTA_SESSION");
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
            settle(
                &mut db,
                id,
                "unavailable",
                &format!("could not start `{}`: {error}", argv[0]),
            );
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
    // An agent that ends in an error never got through the work: its owner has something to fix.
    let (state, why) = match exit {
        Some(status) if !status.success() => (
            "unavailable",
            format!("{agent} ended in an error before answering ({status})."),
        ),
        Some(status) => (
            "blocked",
            format!("{agent} finished without answering ({status})."),
        ),
        None => (
            "blocked",
            format!(
                "{agent} was stopped after {} minutes without answering.",
                MAX_RUN.as_secs() / 60
            ),
        ),
    };
    // Does nothing if the agent already answered.
    settle(
        &mut db,
        id,
        state,
        &format!("{why} It said:\n{}", clip(&said, 1_200)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_out_agent_gets_its_own_sign_in_command() {
        let said = "claude ended in an error before answering (exit status: 1). It said:\nFailed to authenticate: OAuth session expired";
        assert_eq!(
            advice("claude", said, sign_in("/opt/bin/claude")),
            "your person signs in with `claude auth login`, then you run the same `pelta ask` again"
        );
        assert_eq!(
            advice("tester", said, sign_in("my-agent")),
            "show your person what tester said; when it is fixed, run the same `pelta ask` again"
        );
    }

    #[test]
    fn a_missing_program_is_told_apart_from_one_that_exists() {
        assert!(!is_installed("surely-no-such-program-here"));
        assert!(!is_installed("/surely/no/such/program"));
        let this_test = std::env::current_exe().unwrap();
        assert!(is_installed(&this_test.to_string_lossy()));
    }
}
