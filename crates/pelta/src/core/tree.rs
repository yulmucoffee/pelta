//! Which agent started which. A session, a subagent inside it, another agent's program one of its
//! commands starts and the agent Pelta starts for a request are each a run, and every run knows
//! the run that started it.
//!
//! Pelta keeps who, when, and where each run's own program keeps its record. It keeps nothing of
//! what was asked or said there, and none of it leaves this computer.

use super::agent::{self, Agent, Event};
use super::ask::Outcome;
use super::store::now;
use super::text::plain;
use super::{git, shell};
use rusqlite::{Connection, OptionalExtension, Params};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// As long as what answering agents printed is kept.
const KEPT: i64 = 14 * 24 * 60 * 60;
const SHOWN: i64 = 24 * 60 * 60;
/// A program speaks for itself moments after the command that starts it, or never.
const SOON: i64 = 10 * 60;
const MOST_LINES: usize = 60;
const KIND_CHARS: usize = 40;
/// Longer than any name or path an agent gives its own sessions. More than this is not kept.
const NAME_BYTES: usize = 256;
const PATH_BYTES: usize = 1024;
/// More agents than one line starts for any work.
const MOST_STARTED: usize = 8;

struct New<'a> {
    name: &'a str,
    parent: Option<i64>,
    agent: &'a str,
    kind: Option<&'a str>,
    request: Option<i64>,
    record: Option<&'a str>,
    cwd: &'a str,
    seen_inside: bool,
}

impl<'a> New<'a> {
    fn session(name: &'a str, agent: &'a str, cwd: &'a str) -> New<'a> {
        New {
            name,
            parent: None,
            agent,
            kind: None,
            request: None,
            record: None,
            cwd,
            seen_inside: true,
        }
    }
}

/// A record is a file's path from the root down, or it is not kept.
fn whole_path(record: Option<&str>) -> Option<&str> {
    record.filter(|record| record.len() <= PATH_BYTES && Path::new(record).has_root())
}

fn short(kind: &str) -> String {
    on_one_line(kind).chars().take(KIND_CHARS).collect()
}

/// The run of this name, begun now if this is the first that is heard of it.
fn run(db: &Connection, new: New) -> Option<i64> {
    if new.name.len() > NAME_BYTES || new.cwd.len() > PATH_BYTES {
        return None;
    }
    let _ = db.execute(
        "INSERT OR IGNORE INTO runs (name, parent, agent, kind, request, record, cwd, seen_inside, began) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        (
            new.name,
            new.parent,
            new.agent,
            new.kind.map(short),
            new.request,
            whole_path(new.record),
            new.cwd,
            new.seen_inside,
            now(),
        ),
    );
    named(db, new.name)
}

fn named(db: &Connection, name: &str) -> Option<i64> {
    one_id(db, "SELECT id FROM runs WHERE name = ?1", [name])
}

fn one_id(db: &Connection, query: &str, values: impl Params) -> Option<i64> {
    db.query_row(query, values, |row| row.get(0))
        .optional()
        .ok()
        .flatten()
}

/// The run of the session a hook speaks for.
fn of(db: &Connection, agent: &dyn Agent, at: &Event) -> Option<i64> {
    run(
        db,
        New {
            record: at.record,
            ..New::session(at.session, agent.name(), at.cwd)
        },
    )
}

/// The run of a session some hook recorded. A name no hook recorded is not believed.
fn session(db: &Connection, id: &str) -> Option<i64> {
    named(db, id).or_else(|| {
        let (hooks, cwd): (String, String) = db
            .query_row(
                "SELECT agent, cwd FROM sessions WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .ok()
            .flatten()?;
        let (agent, _) = agent::hooked(&hooks)?;
        run(db, New::session(id, agent.name(), &cwd))
    })
}

fn subagent(session: &str, id: &str) -> String {
    format!("{session}/{id}")
}

fn command(session: &str, call: &str) -> String {
    format!("{session}:{call}")
}

/// Stands between a command's name and the place of a program it starts after its first.
const NTH: char = '+';

fn started_by(session: &str, call: &str, nth: usize) -> String {
    match nth {
        0 => command(session, call),
        nth => format!("{}{NTH}{nth}", command(session, call)),
    }
}

/// The session whose command started this one. A command an agent runs is told the name of its
/// session, and so is every program that command starts.
fn starter(db: &Connection, own: &str) -> Option<String> {
    let told_by_agents = agent::all()
        .iter()
        .filter_map(|agent| agent.names_its_session());
    std::iter::once("PELTA_SESSION")
        .chain(told_by_agents)
        .filter_map(|name| std::env::var(name).ok())
        .find(|other| other != own && session(db, other).is_some())
}

fn answered_request() -> Option<i64> {
    std::env::var("PELTA_REQUEST")
        .ok()
        .and_then(|request| super::ask::parse_id(&request))
}

/// A session began. One that another agent started takes the place its starter already holds
/// for it: the request it answers, or the command that started its program.
pub fn session_began(db: &Connection, agent: &dyn Agent, at: &Event) {
    if at.session.len() > NAME_BYTES || named(db, at.session).is_some() {
        return;
    }
    let _ = db.execute("DELETE FROM runs WHERE began < ?1", [now() - KEPT]);
    let waiting = answered_request().and_then(|request| {
        one_id(
            db,
            "SELECT id FROM runs WHERE request = ?1 AND seen_inside = 0 AND ended IS NULL",
            [request],
        )
    });
    let starter = match waiting {
        Some(_) => None,
        None => starter(db, at.session),
    };
    let held = waiting.or_else(|| {
        let commands = command(starter.as_ref()?, "");
        one_id(
            db,
            "SELECT id FROM runs WHERE seen_inside = 0 AND ended IS NULL AND agent = ?1 AND began >= ?2 AND substr(name, 1, ?3) = ?4 ORDER BY id DESC LIMIT 1",
            (
                agent.name(),
                now() - SOON,
                commands.chars().count() as i64,
                &commands,
            ),
        )
    });
    match held {
        Some(id) => {
            let _ = db.execute(
                "UPDATE runs SET name = ?1, record = ?2, seen_inside = 1 WHERE id = ?3",
                (at.session, whole_path(at.record), id),
            );
        }
        None => {
            run(
                db,
                New {
                    parent: starter.and_then(|starter| session(db, &starter)),
                    record: at.record,
                    ..New::session(at.session, agent.name(), at.cwd)
                },
            );
        }
    }
}

pub fn session_ended(db: &Connection, session: &str) {
    let _ = db.execute(
        "UPDATE runs SET ended = ?1 WHERE name = ?2",
        (now(), session),
    );
}

pub fn subagent_began(db: &Connection, agent: &dyn Agent, at: &Event, id: &str, kind: &str) {
    let Some(session) = of(db, agent, at) else {
        return;
    };
    run(
        db,
        New {
            parent: Some(session),
            kind: Some(kind).filter(|kind| !kind.is_empty()),
            ..New::session(&subagent(at.session, id), agent.name(), at.cwd)
        },
    );
}

pub fn subagent_ended(db: &Connection, at: &Event, id: &str, record: Option<&str>) {
    let _ = db.execute(
        "UPDATE runs SET ended = ?1, record = COALESCE(?2, record) WHERE name = ?3",
        (now(), whole_path(record), subagent(at.session, id)),
    );
}

/// The agents a shell line hands work to by starting their programs, in the order it starts them.
pub fn started(line: &str) -> Vec<&'static dyn Agent> {
    let mut started = starts(line, true);
    started.truncate(MOST_STARTED);
    started
}

fn starts(line: &str, look_inside: bool) -> Vec<&'static dyn Agent> {
    let of_one = |words: &Vec<String>| {
        let Some((program, args)) = shell::program(words) else {
            return Vec::new();
        };
        match agent::told_apart().find(|agent| agent.name() == program) {
            Some(agent) => Vec::from_iter(agent.works_alone(args).then_some(agent)),
            // `sh -c '<line>'` starts whatever its line starts.
            None if look_inside && matches!(program, "sh" | "bash" | "zsh") => args
                .iter()
                .find(|arg| !arg.starts_with('-'))
                .map(|line| starts(line, false))
                .unwrap_or_default(),
            None => Vec::new(),
        }
    };
    shell::commands(line).iter().flat_map(of_one).collect()
}

/// A command is about to start other agents' programs. Until such a program speaks for itself,
/// this is all that is known of it.
pub fn programs_started(
    db: &Connection,
    agent: &dyn Agent,
    at: &Event,
    programs: &[&dyn Agent],
    call: Option<&str>,
) {
    let Some(session) = of(db, agent, at) else {
        return;
    };
    let starter = at
        .within
        .and_then(|within| named(db, &subagent(at.session, within)))
        .unwrap_or(session);
    let call = call.map_or_else(|| now().to_string(), str::to_string);
    for (nth, program) in programs.iter().enumerate() {
        run(
            db,
            New {
                parent: Some(starter),
                seen_inside: false,
                ..New::session(&started_by(at.session, &call, nth), program.name(), at.cwd)
            },
        );
    }
}

/// The command came back, and with it the programs that never spoke for themselves.
pub fn command_returned(db: &Connection, session: &str, call: &str) {
    let first = started_by(session, call, 0);
    let later = format!("{first}{NTH}");
    let _ = db.execute(
        "UPDATE runs SET ended = ?1 WHERE (name = ?2 OR substr(name, 1, ?3) = ?4) AND seen_inside = 0 AND ended IS NULL",
        (now(), &first, later.chars().count() as i64, &later),
    );
}

/// Pelta is about to start an agent for a request. `reply` is where Pelta keeps what it answers.
pub fn asked(db: &Connection, request: i64, agent: &str, cwd: &str, asker: &str, reply: &Path) {
    run(
        db,
        New {
            parent: session(db, asker),
            request: Some(request),
            record: Some(&reply.to_string_lossy()),
            seen_inside: false,
            ..New::session(&format!("r{request}"), agent, cwd)
        },
    );
}

pub fn answered(db: &Connection, request: i64) {
    let _ = db.execute(
        "UPDATE runs SET ended = ?1 WHERE request = ?2 AND ended IS NULL",
        (now(), request),
    );
}

struct Run {
    id: i64,
    parent: Option<i64>,
    agent: String,
    kind: Option<String>,
    request: Option<i64>,
    answer: Option<String>,
    record: Option<String>,
    seen_inside: bool,
    cwd: String,
    began: i64,
    ended: Option<i64>,
}

fn read(db: &Connection, which: &str, values: impl Params) -> Vec<Run> {
    let query = format!(
        "SELECT u.id, u.parent, u.agent, u.kind, u.request, r.state, u.record, u.seen_inside, u.cwd, u.began, u.ended FROM runs u LEFT JOIN requests r ON r.id = u.request WHERE {which} ORDER BY u.id"
    );
    let Ok(mut statement) = db.prepare(&query) else {
        return Vec::new();
    };
    let rows = statement.query_map(values, |row| {
        Ok(Run {
            id: row.get(0)?,
            parent: row.get(1)?,
            agent: row.get(2)?,
            kind: row.get(3)?,
            request: row.get(4)?,
            answer: row.get(5)?,
            record: row.get(6)?,
            seen_inside: row.get(7)?,
            cwd: row.get(8)?,
            began: row.get(9)?,
            ended: row.get(10)?,
        })
    });
    rows.map(|rows| rows.flatten().collect())
        .unwrap_or_default()
}

/// Runs and, for each, the runs it started, oldest first.
struct Family {
    runs: HashMap<i64, Run>,
    started: HashMap<i64, Vec<i64>>,
}

impl Family {
    /// The runs that began since a time, and whichever earlier ones started them.
    fn since(db: &Connection, began: i64) -> Family {
        let mut runs: HashMap<i64, Run> = read(db, "u.began >= ?1", [began])
            .into_iter()
            .map(|run| (run.id, run))
            .collect();
        let mut earlier: Vec<i64> = runs.values().filter_map(|run| run.parent).collect();
        while let Some(id) = earlier.pop() {
            if runs.contains_key(&id) {
                continue;
            }
            if let Some(run) = read(db, "u.id = ?1", [id]).pop() {
                earlier.extend(run.parent);
                runs.insert(id, run);
            }
        }
        let mut started: HashMap<i64, Vec<i64>> = HashMap::new();
        for run in runs.values() {
            if let Some(parent) = run.parent.filter(|parent| runs.contains_key(parent)) {
                started.entry(parent).or_default().push(run.id);
            }
        }
        started.values_mut().for_each(|ids| ids.sort_unstable());
        Family { runs, started }
    }

    fn firsts(&self) -> Vec<&Run> {
        let mut firsts: Vec<&Run> = self
            .runs
            .values()
            .filter(|run| {
                run.parent
                    .is_none_or(|parent| !self.runs.contains_key(&parent))
            })
            .collect();
        firsts.sort_unstable_by_key(|run| run.id);
        firsts
    }

    /// A run and everything under it, each with how deep it is.
    fn under(&self, id: i64) -> Vec<(usize, &Run)> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let mut next = vec![(0, id)];
        while let Some((depth, id)) = next.pop() {
            let Some(run) = self.runs.get(&id).filter(|run| seen.insert(run.id)) else {
                continue;
            };
            found.push((depth, run));
            let started = self.started.get(&id).map(Vec::as_slice).unwrap_or_default();
            next.extend(started.iter().rev().map(|id| (depth + 1, *id)));
        }
        found
    }
}

/// Words an agent's event carried, kept on the line they are printed in: none of them can begin
/// a line of its own and read as Pelta's.
fn on_one_line(words: &str) -> String {
    plain(words).replace(['\n', '\t'], " ")
}

fn span(seconds: i64) -> String {
    let seconds = seconds.max(0);
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3_600 => format!("{}m {}s", seconds / 60, seconds % 60),
        3_600..86_400 => format!("{}h {}m", seconds / 3_600, seconds % 3_600 / 60),
        _ => format!("{}d {}h", seconds / 86_400, seconds % 86_400 / 3_600),
    }
}

fn line(run: &Run, depth: usize, is_first: bool, at: i64) -> String {
    let mut line = format!(
        "{}t{} {}",
        "  ".repeat(depth),
        run.id,
        on_one_line(&run.agent)
    );
    if let Some(kind) = &run.kind {
        line.push_str(&format!(" subagent {}", short(kind)));
    }
    line.push_str(&match run.ended {
        _ if is_first => format!(", began {} ago", span(at - run.began)),
        Some(ended) => format!(", ran {}", span(ended - run.began)),
        None => format!(", running for {}", span(at - run.began)),
    });
    match (run.request, &run.answer) {
        (Some(request), Some(answer)) => line.push_str(&format!(", for r{request}: {answer}")),
        (Some(request), None) => line.push_str(&format!(", for r{request}")),
        (None, _) if !run.seen_inside => line.push_str(", not connected"),
        (None, _) => {}
    }
    line
}

/// The agents whose hooks an earlier Pelta wrote, each with what that leaves unseen.
fn unseen() -> Vec<String> {
    agent::all()
        .iter()
        .filter(|agent| {
            agent.hooks().is_some_and(|hooks| {
                hooks.file().is_some_and(|file| {
                    hooks.is_connected(&file) && !hooks.hears_everything(&file)
                })
            })
        })
        .map(|agent| {
            format!(
                "{}'s subagents are not seen yet: an earlier Pelta connected it\nnext: your person runs `pelta init` in a terminal",
                agent.title()
            )
        })
        .collect()
}

/// Every agent that ran in this project in the last day, under the one that started it.
pub fn tree(db: &Connection, cwd: &Path) -> Outcome {
    let at = now();
    let family = Family::since(db, at - SHOWN);
    let project = git::project(cwd);
    let mut here: HashMap<&str, bool> = HashMap::new();
    let mut trees: Vec<Vec<String>> = Vec::new();
    let mut shown = 0;
    for first in family.firsts().into_iter().rev() {
        let runs = family.under(first.id);
        let is_here = runs.iter().any(|(_, run)| {
            *here
                .entry(&run.cwd)
                .or_insert_with(|| git::project(Path::new(&run.cwd)) == project)
        });
        if !is_here {
            continue;
        }
        if shown > 0 && shown + runs.len() > MOST_LINES {
            trees.push(vec!["(earlier ones are left out)".to_string()]);
            break;
        }
        shown += runs.len();
        trees.push(
            runs.iter()
                .map(|(depth, run)| line(run, *depth, *depth == 0, at))
                .collect(),
        );
    }
    let mut lines: Vec<String> = trees.into_iter().rev().flatten().collect();
    if lines.is_empty() {
        lines.push("no agent ran here in the last day".to_string());
    }
    lines.extend(unseen());
    Outcome {
        text: lines.join("\n"),
        code: 0,
    }
}

/// One run: what started it, where its own record is, and what it started.
pub fn one(db: &Connection, id: &str) -> Outcome {
    let cannot = |what: String| Outcome {
        text: format!("error: {what}\nnext: pelta tree"),
        code: 2,
    };
    let Some(number) = id.strip_prefix('t').and_then(|id| id.parse::<i64>().ok()) else {
        return cannot(format!("`{id}` is not a run id"));
    };
    let Some(began) = one_id(db, "SELECT began FROM runs WHERE id = ?1", [number]) else {
        return cannot(format!("no run t{number}"));
    };
    let at = now();
    let family = Family::since(db, began);
    let mut under = family.under(number).into_iter();
    let Some((_, run)) = under.next() else {
        return cannot(format!("no run t{number}"));
    };
    let starter = run.parent.and_then(|parent| family.runs.get(&parent));
    let mut lines = vec![line(run, 0, starter.is_none(), at)];
    lines.push(match starter {
        Some(starter) => format!(
            "started by: t{} {}",
            starter.id,
            on_one_line(&starter.agent)
        ),
        None => "started by: no agent Pelta saw".to_string(),
    });
    lines.push(match &run.record {
        Some(record) => format!("record: {}", on_one_line(record)),
        None if run.seen_inside => "record: not known yet".to_string(),
        None => format!(
            "record: none. {} is not connected to Pelta, so only the command that started it was seen",
            on_one_line(&run.agent)
        ),
    });
    lines.extend(under.map(|(depth, run)| line(run, depth, false, at)));
    Outcome {
        text: lines.join("\n"),
        code: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_starts_another_agent_is_told_from_one_that_names_it() {
        for line in [
            "codex exec 'review the diff'",
            "cd api && timeout 600 claude -p \"run the tests\" --model haiku | tail -20",
            "bash -lc 'codex exec hi'",
            "cat plan.md | claude --print",
            "opencode run 'fix the build'",
            "git diff | pi --print 'review this change'",
            "mini -t 'fix the bug' -y --exit-immediately",
            "dsh --profile headless 'run the tests'",
        ] {
            assert_eq!(started(line).len(), 1, "{line}");
        }
        for line in [
            "codex --version",
            "claude auth status",
            "echo 'then run codex exec'",
            "pelta ask codex 'run the tests'",
            "cat ~/.claude/settings.json",
            "opencode auth login",
            "pi install some-extension",
            "mini --help",
            "dsh --profile web --port 8080",
        ] {
            assert!(started(line).is_empty(), "{line}");
        }
    }

    #[test]
    fn a_time_is_said_in_its_two_largest_parts() {
        let said: Vec<String> = [-3, 41, 72, 3_900, 90_000].into_iter().map(span).collect();
        assert_eq!(said, ["0s", "41s", "1m 12s", "1h 5m", "1d 1h"]);
    }
}
