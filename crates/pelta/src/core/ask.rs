//! Asking another agent, answering, and the rules that stop a loop that is going nowhere.
//!
//! A chain is one back-and-forth between an asker and another agent: ask, fail, fix, ask again.
//! It ends when the answer is `pass`, after `MAX_ROUNDS` answers without one, or when the other
//! agent could not do the work. Asking again without changing anything is refused.
//!
//! An agent that never got to the work (not signed in, not installed, crashed) is `unavailable`.
//! That is for a person to fix outside the repository, so the asker may simply ask again.
//!
//! What another agent wrote is only ever printed as lines marked `> `. Every other line is Pelta's.

use super::store::now;
use super::text::{clip, plain, quoted};
use super::{git, run};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use std::path::Path;
use std::time::{Duration, Instant};

pub const MAX_ROUNDS: i64 = 5;
/// Asking an agent that stays unavailable costs the asker a turn each time, so this ends too.
const MAX_UNAVAILABLE: usize = 3;
/// A last limit for a project whose agents keep finding new ways to ask.
const MAX_AN_HOUR: i64 = 30;
pub const REQUEST_CHARS: usize = 2_000;
pub const ANSWER_CHARS: usize = 4_000;
/// Agents run commands with a time limit of about two minutes, so the default wait stays under it.
const DEFAULT_WAIT: u64 = 100;

/// What a command prints and the code it exits with. 0 pass or done, 1 no, 2 cannot, 3 still running.
pub struct Outcome {
    pub text: String,
    pub code: u8,
}

fn cannot(what: &str, next: &str) -> Outcome {
    Outcome {
        text: format!("error: {what}\nnext: {next}"),
        code: 2,
    }
}

/// Who is asking. A hook records the session; without hooks, the project stands in for it.
/// A session name is believed only if a hook recorded that session: any other name would start a
/// loop of its own, with its own five rounds.
pub fn asker(db: &Connection, cwd: &Path, project: &str) -> String {
    let recorded = |session: &String| {
        db.query_row(
            "SELECT 1 FROM sessions WHERE id = ?1",
            [session],
            |_| Ok(()),
        )
        .optional()
        .unwrap_or(None)
        .is_some()
    };
    if let Some(session) = std::env::var("PELTA_SESSION").ok().filter(recorded) {
        return session;
    }
    let cwd = same_folder_name(&cwd.to_string_lossy());
    db.query_row(
        "SELECT session FROM marks WHERE cwd = ?1 AND at >= ?2",
        (&cwd, now() - 30),
        |row| row.get(0),
    )
    .optional()
    .ok()
    .flatten()
    .unwrap_or_else(|| format!("dir:{project}"))
}

/// Symlinks and `..` give one folder several names. The hook that records who is asking and
/// the command must agree on one.
pub fn same_folder_name(folder: &str) -> String {
    std::fs::canonicalize(folder)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| folder.to_string())
}

/// True inside a run that Pelta started to answer a request. Such a run is never an asker:
/// if it could ask, one request could set off an endless line of others.
pub fn is_answering() -> bool {
    std::env::var_os("PELTA_REQUEST").is_some_and(|request| !request.is_empty())
}

pub fn parse_id(text: &str) -> Option<i64> {
    text.trim_start_matches('r').parse().ok()
}

/// True inside a run that answers a request this store did not make: another person's.
pub fn is_answering_for_another() -> bool {
    std::env::var_os("PELTA_REQUEST").is_some_and(|request| {
        !request.is_empty() && parse_id(&request.to_string_lossy()).is_none()
    })
}

/// The request as it is kept, or why it cannot be asked at all.
pub fn words<'a>(body: &'a str, agent: &str) -> Result<&'a str, Outcome> {
    let body = body.trim();
    if body.is_empty() {
        return Err(cannot(
            "the request is empty",
            &format!("pelta ask {agent} \"<what to check>\""),
        ));
    }
    if body.chars().count() > REQUEST_CHARS {
        return Err(cannot(
            &format!("the request is longer than {REQUEST_CHARS} characters"),
            "say what to check in a few lines; the other agent reads the repository itself",
        ));
    }
    if is_answering() {
        return Err(cannot(
            "an agent answering a request cannot ask another one",
            "say what you would need, and end your reply with the line `pelta: blocked`",
        ));
    }
    Ok(body)
}

pub fn ask(db: &mut Connection, cwd: &Path, agent: &str, body: &str, wait: Option<u64>) -> Outcome {
    let body = match words(body, agent) {
        Ok(body) => body,
        Err(outcome) => return outcome,
    };
    let Some(argv) = run::argv(db, agent) else {
        return match super::agent::from_outside(agent) {
            Some(known) => cannot(
                &format!(
                    "{} has no command until your person gives it one, because that command decides what it may do alone",
                    known.title()
                ),
                &format!("pelta runner set {agent} {}", known.command().join(" ")),
            ),
            None => cannot(
                &format!("no agent named `{agent}`"),
                "pelta runner   (lists agents; `pelta runner set <agent> <command...>` adds one)",
            ),
        };
    };
    if !run::is_installed(&argv[0]) {
        return cannot(
            &format!("`{}` is not installed on this computer", argv[0]),
            "pelta runner   (lists agents you can ask; your person can install this one)",
        );
    }
    let missing = run::missing(db, agent);
    if !missing.is_empty() {
        return cannot(
            &format!(
                "`{agent}` runs its commands in a sandbox, which needs {} on this computer",
                missing.join(" and ")
            ),
            "your person installs it, then you run the same `pelta ask` again",
        );
    }
    let project = git::project(cwd);
    let asking = Asking {
        asker: asker(db, cwd, &project),
        project,
        agent,
        fingerprint: git::fingerprint(cwd),
        keeps_first_words: false,
    };
    let id = match open(db, cwd, &asking, body) {
        Ok(opened) => opened.id,
        Err(outcome) => return outcome,
    };

    if let Err(error) = run::start(&id.to_string()) {
        settle(
            db,
            id,
            "unavailable",
            Some(&format!("Pelta could not start the run: {error}")),
            "",
        );
    }
    wait_for(db, id, wait.unwrap_or(DEFAULT_WAIT))
}

/// Who asks whom, and about what state of the code.
pub struct Asking<'a> {
    pub project: String,
    pub asker: String,
    pub agent: &'a str,
    /// The same for the same code. A request that failed is not asked again while this stands.
    pub fingerprint: Option<String>,
    /// Every round of one loop carries the words of its first request.
    pub keeps_first_words: bool,
}

pub struct Opened {
    pub id: i64,
    pub round: i64,
    pub chain: i64,
    pub body: String,
}

/// Records the next request of the loop between an asker and an agent as running, if the rules
/// that stop a loop allow one.
pub fn open(
    db: &mut Connection,
    cwd: &Path,
    asking: &Asking,
    body: &str,
) -> Result<Opened, Outcome> {
    let Asking {
        project,
        asker,
        agent,
        fingerprint,
        keeps_first_words,
    } = asking;
    let Ok(tx) = db.transaction_with_behavior(TransactionBehavior::Immediate) else {
        return Err(cannot("the store is busy", "run the same command again"));
    };
    // A stop holds for everyone who asks this agent in this project, under whatever name.
    let stopped: Option<Option<String>> = tx
            .query_row(
                "SELECT why FROM chains WHERE project = ?1 AND agent = ?2 AND state = 'stopped' ORDER BY id DESC LIMIT 1",
                (project, agent),
                |row| row.get(0),
            )
            .optional()
            .unwrap_or(None);
    if let Some(why) = stopped {
        return Err(Outcome {
                text: format!(
                    "stopped: {}. Your person has been told.\nnext: wait for your person; do not ask again",
                    why.as_deref().unwrap_or("this loop was stopped")
                ),
                code: 1,
            });
    }
    let asked_this_hour: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM requests r JOIN chains c ON c.id = r.chain WHERE c.project = ?1 AND r.created > ?2",
                (project, now() - 3600),
                |row| row.get(0),
            )
            .unwrap_or(0);
    if asked_this_hour >= MAX_AN_HOUR {
        return Err(Outcome {
                text: format!(
                    "not sent: this project already asked {MAX_AN_HOUR} times in the last hour\nnext: wait for your person; do not ask again"
                ),
                code: 1,
            });
    }
    let last: Option<(i64, String)> = tx
            .query_row(
                "SELECT id, state FROM chains WHERE project = ?1 AND asker = ?2 AND agent = ?3 ORDER BY id DESC LIMIT 1",
                (project, asker, agent),
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .unwrap_or(None);
    let mut chain = None;
    if let Some((chain_id, state)) = &last {
        if state == "open" {
            chain = Some(*chain_id);
            let previous: Option<(i64, String, Option<String>)> = tx
                    .query_row(
                        "SELECT id, state, fingerprint FROM requests WHERE chain = ?1 ORDER BY id DESC LIMIT 1",
                        [chain_id],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .optional()
                    .unwrap_or(None);
            if let Some((previous_id, previous_state, previous_fingerprint)) = previous {
                if previous_state == "running" {
                    return Err(Outcome {
                        text: format!(
                            "r{previous_id} is still running\nnext: pelta wait r{previous_id}"
                        ),
                        code: 3,
                    });
                }
                if previous_state == "fail"
                    && fingerprint.is_some()
                    && *fingerprint == previous_fingerprint
                {
                    return Err(Outcome {
                            text: format!(
                                "not sent: nothing changed since r{previous_id} failed\nnext: change the code, then ask again"
                            ),
                            code: 1,
                        });
                }
            }
        }
    }
    let chain = match chain {
        Some(chain) => chain,
        None => {
            if tx
                .execute(
                    "INSERT INTO chains (project, asker, agent, state) VALUES (?1, ?2, ?3, 'open')",
                    (project, asker, agent),
                )
                .is_err()
            {
                return Err(cannot(
                    "the store refused the request",
                    "run the same command again",
                ));
            }
            tx.last_insert_rowid()
        }
    };
    let round: i64 = tx
        .query_row("SELECT rounds FROM chains WHERE id = ?1", [chain], |row| {
            row.get(0)
        })
        .unwrap_or(0)
        + 1;
    let first: Option<String> = tx
        .query_row(
            "SELECT body FROM requests WHERE chain = ?1 ORDER BY id LIMIT 1",
            [chain],
            |row| row.get(0),
        )
        .optional()
        .unwrap_or(None);
    let body = match first {
        Some(first) if *keeps_first_words => first,
        _ => plain(body),
    };
    let inserted = tx.execute(
            "INSERT INTO requests (chain, round, cwd, body, fingerprint, token, state, created) VALUES (?1, ?2, ?3, ?4, ?5, '', 'running', ?6)",
            (chain, round, cwd.to_string_lossy().as_ref(), &body, fingerprint, now()),
        );
    let id = tx.last_insert_rowid();
    if inserted.is_err() || tx.commit().is_err() {
        return Err(cannot(
            "the store refused the request",
            "run the same command again",
        ));
    }
    Ok(Opened {
        id,
        round,
        chain,
        body,
    })
}

pub fn wait_for(db: &Connection, id: i64, seconds: u64) -> Outcome {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let state: Option<String> = db
            .query_row("SELECT state FROM requests WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .unwrap_or(None);
        match state.as_deref() {
            None => return cannot(&format!("no request r{id}"), "pelta status"),
            Some("running") if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            _ => return report(db, id, true),
        }
    }
}

pub fn report(db: &Connection, id: i64, mark_delivered: bool) -> Outcome {
    struct Row {
        round: i64,
        state: String,
        note: Option<String>,
        answer: Option<String>,
        agent: String,
        chain_state: String,
        why: Option<String>,
    }
    let row = db
        .query_row(
            "SELECT r.round, r.state, r.note, r.answer, c.agent, c.state, c.why FROM requests r JOIN chains c ON c.id = r.chain WHERE r.id = ?1",
            [id],
            |row| {
                Ok(Row {
                    round: row.get(0)?,
                    state: row.get(1)?,
                    note: row.get(2)?,
                    answer: row.get(3)?,
                    agent: row.get(4)?,
                    chain_state: row.get(5)?,
                    why: row.get(6)?,
                })
            },
        )
        .optional()
        .unwrap_or(None);
    let Some(Row {
        round,
        state,
        note,
        answer,
        agent,
        chain_state,
        why,
    }) = row
    else {
        return cannot(&format!("no request r{id}"), "pelta status");
    };
    let mut lines = vec![format!(
        "r{id} {state} ({agent}, round {round} of {MAX_ROUNDS})"
    )];
    if state == "running" {
        lines.push(format!("next: pelta wait r{id}"));
        return Outcome {
            text: lines.join("\n"),
            code: 3,
        };
    }
    if mark_delivered {
        let _ = db.execute("UPDATE requests SET delivered = 1 WHERE id = ?1", [id]);
    }
    let note = note.unwrap_or_default();
    let answer = answer.unwrap_or_default();
    lines.extend((!note.is_empty()).then(|| note.clone()));
    lines.extend((!answer.is_empty()).then(|| quoted(&answer)));
    if state == "blocked" {
        lines.extend(run::sandbox(db, &agent));
    }
    let code = match (state.as_str(), chain_state.as_str()) {
        ("pass", _) => 0,
        (_, "stopped") => {
            lines.push(format!(
                "stopped: {}. Your person has been told. Do not ask again.",
                why.as_deref().unwrap_or("this loop was stopped")
            ));
            1
        }
        ("unavailable", _) => {
            lines.push(format!(
                "next: {}",
                run::way_back(db, &agent, &note, &answer)
            ));
            1
        }
        _ => {
            lines.push("next: fix it, then run the same `pelta ask` again".to_string());
            1
        }
    };
    Outcome {
        text: lines.join("\n"),
        code,
    }
}

/// Records an answer and applies the stop rules. `note` is what Pelta itself has to say about the
/// run, `answer` what the other agent wrote. Returns false if the request was already answered.
pub fn settle(db: &mut Connection, id: i64, state: &str, note: Option<&str>, answer: &str) -> bool {
    let Ok(tx) = db.transaction_with_behavior(TransactionBehavior::Immediate) else {
        return false;
    };
    let changed = tx
        .execute(
            "UPDATE requests SET state = ?2, note = ?3, answer = ?4, answered = ?5 WHERE id = ?1 AND state = 'running'",
            (id, state, note, clip(&plain(answer), ANSWER_CHARS), now()),
        )
        .unwrap_or(0);
    if changed == 0 {
        return false;
    }
    super::tree::answered(&tx, id);
    let (chain, round, project, agent): (i64, i64, String, String) = match tx.query_row(
        "SELECT c.id, r.round, c.project, c.agent FROM requests r JOIN chains c ON c.id = r.chain WHERE r.id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    ) {
        Ok(row) => row,
        Err(_) => return false,
    };
    let stop = match state {
        "pass" => None,
        "blocked" => Some(format!("{agent} could not do r{id}")),
        "unavailable" => (unavailable_in_a_row(&tx, chain) >= MAX_UNAVAILABLE)
            .then(|| format!("{agent} was unavailable {MAX_UNAVAILABLE} times in a row")),
        _ if round >= MAX_ROUNDS => {
            Some(format!("{MAX_ROUNDS} rounds with {agent} without a pass"))
        }
        _ => None,
    };
    let chain_state = match (state, &stop) {
        ("pass", _) => "passed",
        (_, Some(_)) => "stopped",
        _ => "open",
    };
    // A request the agent never got to does not use up one of the rounds.
    let rounds = if state == "unavailable" {
        round - 1
    } else {
        round
    };
    let _ = tx.execute(
        "UPDATE chains SET state = ?2, rounds = ?3, why = ?4 WHERE id = ?1",
        (chain, chain_state, rounds, &stop),
    );
    if let Some(why) = &stop {
        let _ = tx.execute(
            "INSERT INTO alerts (project, body, created) VALUES (?1, ?2, ?3)",
            (&project, format!("{why} (r{id})"), now()),
        );
    }
    tx.commit().is_ok()
}

fn unavailable_in_a_row(db: &Connection, chain: i64) -> usize {
    let Ok(mut statement) =
        db.prepare("SELECT state FROM requests WHERE chain = ?1 ORDER BY id DESC LIMIT ?2")
    else {
        return 0;
    };
    let Ok(states) = statement.query_map((chain, MAX_UNAVAILABLE as i64), |row| {
        row.get::<_, String>(0)
    }) else {
        return 0;
    };
    states
        .flatten()
        .take_while(|state| state == "unavailable")
        .count()
}

/// A loop that waits for a person: the request it stopped on, why, and its project.
struct Stopped {
    request: i64,
    why: String,
    project: String,
}

fn stopped(db: &Connection) -> Vec<Stopped> {
    let Ok(mut statement) = db.prepare(
        "SELECT (SELECT MAX(id) FROM requests WHERE chain = c.id), c.why, c.project FROM chains c WHERE c.state = 'stopped' ORDER BY c.id",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = statement.query_map([], |row| {
        Ok(Stopped {
            request: row.get(0)?,
            why: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            project: row.get(2)?,
        })
    }) else {
        return Vec::new();
    };
    rows.flatten().collect()
}

/// Lets stopped loops ask again: the one a request belongs to, or all of this project's.
pub fn resume(db: &Connection, cwd: &Path, request: Option<i64>) -> Outcome {
    let project = git::project(cwd);
    let all = stopped(db);
    let (chosen, elsewhere): (Vec<&Stopped>, Vec<&Stopped>) = all
        .iter()
        .partition(|stuck| request.map_or(stuck.project == project, |id| stuck.request == id));
    if chosen.is_empty() {
        return match (request, elsewhere.first()) {
            (Some(id), _) => cannot(&format!("r{id} is not stopped"), "pelta status"),
            (None, None) => Outcome {
                text: "nothing is stopped".to_string(),
                code: 0,
            },
            (None, Some(first)) => {
                let mut lines = vec!["nothing is stopped in this folder".to_string()];
                lines.extend(elsewhere.iter().map(|stuck| {
                    format!(
                        "stopped: {} (r{}) in {}",
                        stuck.why,
                        stuck.request,
                        git::folder(&stuck.project)
                    )
                }));
                lines.push(format!("next: pelta resume r{}", first.request));
                Outcome {
                    text: lines.join("\n"),
                    code: 1,
                }
            }
        };
    }
    for stuck in &chosen {
        let _ = db.execute(
            "UPDATE chains SET state = 'closed' WHERE state = 'stopped' AND id = (SELECT chain FROM requests WHERE id = ?1)",
            [stuck.request],
        );
        let _ = db.execute(
            "DELETE FROM alerts WHERE project = ?1 AND body LIKE ?2",
            (&stuck.project, format!("%(r{})", stuck.request)),
        );
    }
    Outcome {
        text: format!("resumed: {} stopped loop(s) may ask again", chosen.len()),
        code: 0,
    }
}

/// What is open in this project, and everything that waits for a person, wherever it is.
pub fn status(db: &Connection, cwd: &Path) -> Outcome {
    let project = git::project(cwd);
    let mut lines: Vec<String> = stopped(db)
        .iter()
        .map(|stuck| {
            let place = if stuck.project == project {
                String::new()
            } else {
                format!(" in {}", git::folder(&stuck.project))
            };
            format!(
                "needs a person: {} (r{}){place}   (then: pelta resume r{})",
                stuck.why, stuck.request, stuck.request
            )
        })
        .collect();
    if let Ok(mut open) = db.prepare(
        "SELECT r.id, r.state, r.round, c.agent FROM chains c JOIN requests r ON r.chain = c.id WHERE c.project = ?1 AND c.state = 'open' AND r.id = (SELECT MAX(id) FROM requests WHERE chain = c.id) ORDER BY r.id",
    ) {
        if let Ok(rows) = open.query_map([&project], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            ))
        }) {
            for (id, state, round, agent) in rows.flatten() {
                lines.push(format!("r{id} {state} ({agent}, round {round} of {MAX_ROUNDS})"));
            }
        }
    }
    if lines.is_empty() {
        lines.push("nothing open".to_string());
    }
    Outcome {
        text: lines.join("\n"),
        code: 0,
    }
}
