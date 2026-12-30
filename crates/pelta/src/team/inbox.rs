//! What teammates ask of this computer. A request waits here until its person has read it and
//! said yes: until then none of its words reach an agent, and no command prints them. A yes
//! covers the requests that follow it in the same loop, for a while and a few runs.

use super::asks::{self, LASTS};
use super::keys::{hex, unhex_exact, Key, Keys};
use super::local::{self, Team};
use super::roster::Roster;
use super::state::{self, Id, Item, Place, Request, What};
use super::sync;
use crate::core::ask::{Outcome, MAX_ROUNDS, REQUEST_CHARS};
use crate::core::hook::{Asked, Stake};
use crate::core::store::{self, now};
use crate::core::text::plain;
use crate::core::{git, run};
use rusqlite::Connection;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

const DAY: i64 = 24 * 60 * 60;
/// How many of one teammate's requests wait at once, and how many arrive in an hour.
const WAITING: i64 = 20;
const AN_HOUR: i64 = 30;
/// An agent shows its person a question in a few short lines, and no more of it than that.
const ROWS: usize = 8;
const COLUMNS: usize = 56;
/// What the agent's own program writes in front of the question, on its first row.
const LEAD: usize = 62;
/// A run that began this long ago and never said how it ended has ended.
const LONGEST_RUN: i64 = 40 * 60;

fn done(text: String) -> Outcome {
    Outcome { text, code: 0 }
}

fn cannot(what: &str, next: &str) -> Outcome {
    Outcome {
        text: format!("error: {what}\nnext: {next}"),
        code: 2,
    }
}

/// One request as this computer keeps it.
pub struct Held {
    pub n: i64,
    pub id: Id,
    pub from: Key,
    pub project: Key,
    /// The first request of its loop as it came, still sealed: its words are what the person
    /// reads and what is run, and until then they are nowhere on this computer to be read.
    sealed: Vec<u8>,
    first: i64,
    pub commit: String,
    pub round: i64,
    pub state: String,
    pub at: i64,
    pub folder: Option<String>,
    pub runs: i64,
    said: Option<String>,
    why: Option<String>,
    answered: i64,
    masked: i64,
}

const HELD: &str = "SELECT n, item, member, project, sealed, commit_id, round, state, at, folder, runs, said, why, answered, masked, first FROM received";

fn held(db: &Connection, which: &str, of: impl rusqlite::Params) -> Vec<Held> {
    let Ok(mut statement) = db.prepare(&format!("{HELD} {which}")) else {
        return Vec::new();
    };
    let rows = statement.query_map(of, |row| {
        Ok((
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            Held {
                n: row.get(0)?,
                id: Id::default(),
                from: Key::default(),
                project: Key::default(),
                sealed: row.get(4)?,
                first: row.get(15)?,
                commit: row.get(5)?,
                round: row.get(6)?,
                state: row.get(7)?,
                at: row.get(8)?,
                folder: row.get(9)?,
                runs: row.get(10)?,
                said: row.get(11)?,
                why: row.get(12)?,
                answered: row.get(13)?,
                masked: row.get(14)?,
            },
        ))
    });
    let Ok(rows) = rows else {
        return Vec::new();
    };
    rows.flatten()
        .filter_map(|(id, from, project, held)| {
            Some(Held {
                id: unhex_exact(&id)?,
                from: unhex_exact(&from)?,
                project: unhex_exact(&project)?,
                ..held
            })
        })
        .collect()
}

pub fn numbered(db: &Connection, n: i64) -> Option<Held> {
    held(db, "WHERE n = ?1", [n]).into_iter().next()
}

/// The words of a request, cleaned of what could hide or redraw text.
fn opened(team: &Team, keys: &Keys, their_seal: &Key, held: &Held) -> Option<String> {
    let place = Place {
        team: &team.id,
        from: &held.from,
        to: &keys.public().sign,
        id: &held.id,
        is_answer: false,
        round: u8::try_from(held.first).ok()?,
    };
    let request = Request::read(&state::open_text(keys, their_seal, place, &held.sealed)?)?;
    let words = plain(&request.text).trim().to_string();
    (!words.is_empty() && words.chars().count() <= REQUEST_CHARS).then_some(words)
}

pub fn words(db: &Connection, held: &Held) -> Option<String> {
    let team = local::team(db)?;
    let (roster, _, _) = team.roster(db)?;
    opened(
        &team,
        &team.keys().ok()?,
        &roster.seal_of(&held.from)?,
        held,
    )
}

/// The number of a teammate's request, from the id it is shown under.
pub fn number(id: &str) -> Option<i64> {
    id.strip_prefix('t')?.parse().ok()
}

/// What a teammate is called here. `None` once they are out of the team.
fn name_of(db: &Connection, team: &Team, sign: &Key) -> Option<String> {
    team.members(db)
        .into_iter()
        .find(|member| member.sign == *sign)
        .and_then(|member| member.name)
}

/// The folder on this computer that holds a project: one its agents have worked in.
pub fn folder_of(db: &Connection, project: &Key) -> Option<PathBuf> {
    let Ok(mut statement) = db.prepare(
        "SELECT cwd FROM (SELECT cwd, MAX(seen) AS last FROM sessions GROUP BY cwd UNION ALL SELECT cwd, MAX(created) FROM requests GROUP BY cwd) GROUP BY cwd ORDER BY MAX(last) DESC LIMIT 200",
    ) else {
        return None;
    };
    let folders: Vec<String> = statement
        .query_map([], |row| row.get(0))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();
    folders
        .iter()
        .map(Path::new)
        .filter(|folder| folder.is_dir())
        .find(|folder| asks::project_of(folder).as_ref() == Some(project))
        .and_then(git::top)
        .map(PathBuf::from)
}

fn home_as_a_sign(folder: &str) -> String {
    let home = home().map(|home| home.to_string_lossy().into_owned());
    match home.and_then(|home| folder.strip_prefix(&home)) {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => format!("~{rest}"),
        _ => folder.to_string(),
    }
}

/// Takes up what a teammate asks of this computer.
pub fn hear(
    db: &Connection,
    team: &Team,
    keys: &Keys,
    roster: &Roster,
    from: &Key,
    items: &[Item],
) {
    let me = keys.public().sign;
    let (Some(their_seal), Some(name)) = (roster.seal_of(from), name_of(db, team, from)) else {
        return;
    };
    for item in items
        .iter()
        .filter(|item| item.to == me && item.what == What::Ask)
    {
        let known = held(
            db,
            "WHERE item = ?1 AND member = ?2",
            [hex(&item.id), hex(from)],
        )
        .into_iter()
        .next();
        match &known {
            Some(known) if i64::from(item.round) <= known.round => continue,
            Some(known) if matches!(known.state.as_str(), "declined" | "running") => continue,
            _ => {}
        }
        let place = Place {
            team: &team.id,
            from,
            to: &me,
            id: &item.id,
            is_answer: false,
            round: item.round,
        };
        let Some(request) = state::open_text(keys, &their_seal, place, &item.sealed)
            .and_then(|words| Request::read(&words))
        else {
            continue;
        };
        let asks_again = |state: &str, known: &Held| {
            let _ = db.execute(
                "UPDATE received SET commit_id = ?2, round = ?3, state = ?4 WHERE n = ?1",
                (known.n, &request.commit, item.round, state),
            );
        };
        match known {
            Some(known) if known.project != request.project => {}
            Some(known) if known.state == "waiting" => asks_again("waiting", &known),
            Some(known) if now() - known.at < LASTS && known.runs < MAX_ROUNDS => {
                asks_again("queued", &known)
            }
            Some(known) => {
                asks_again("waiting", &known);
                let _ = db.execute(
                    "UPDATE received SET at = ?2, runs = 0 WHERE n = ?1",
                    (known.n, now()),
                );
                tell(db, &name, known.n);
            }
            None => arrive(db, &name, from, item, &request),
        }
    }
}

fn arrive(db: &Connection, name: &str, from: &Key, item: &Item, request: &Request) {
    let words = plain(&request.text);
    if words.trim().is_empty() || words.trim().chars().count() > REQUEST_CHARS {
        return;
    }
    let (waiting, lately): (i64, i64) = db
        .query_row(
            "SELECT COALESCE(SUM(state = 'waiting'), 0), COALESCE(SUM(at > ?2), 0) FROM received WHERE member = ?1",
            (hex(from), now() - 3600),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap_or((WAITING, AN_HOUR));
    if waiting >= WAITING || lately >= AN_HOUR {
        return;
    }
    let folder =
        folder_of(db, &request.project).map(|folder| folder.to_string_lossy().into_owned());
    let kept = db.execute(
        "INSERT INTO received (item, member, project, sealed, first, commit_id, round, state, at, folder) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?5, 'waiting', ?7, ?8)",
        (hex(&item.id), hex(from), hex(&request.project), &item.sealed, item.round, &request.commit, now(), folder),
    );
    if kept.is_ok() {
        tell(db, name, db.last_insert_rowid());
    }
}

/// For the person's agent to pass on. None of the request's own words are in it.
fn tell(db: &Connection, name: &str, n: i64) {
    let _ = db.execute(
        "INSERT INTO notices (about, body) VALUES (?1, ?2)",
        (n, format!(
            "Pelta: your teammate {name} sent a request (t{n}). Nothing of it runs or is shown to you before your person says yes. Tell your person now. When they want to answer, run `pelta approve t{n}` with nothing before or after it: they are shown the request and asked. `pelta decline t{n}` says no."
        )),
    );
}

/// A person who has answered needs no telling.
fn told(db: &Connection, n: i64) {
    let _ = db.execute("DELETE FROM notices WHERE about = ?1", [n]);
}

/// What the person reads before their yes, word for word what a yes covers.
fn question(asking: &Waiting, folder: &str) -> String {
    let Waiting {
        name,
        held,
        words,
        joined_today,
        ..
    } = asking;
    worded(name, *joined_today, &held.commit, words, folder)
}

fn worded(name: &str, joined_today: bool, commit: &str, words: &str, folder: &str) -> String {
    let new = if joined_today { " (joined today)" } else { "" };
    let short = &commit[..commit.len().min(7)];
    let quoted: Vec<String> = words.lines().map(|line| format!("> {line}")).collect();
    format!(
        "From {name}{new}, for {}:\n{}\nA yes runs their commit {short} here in a sandbox, and their next commits for this request too: {MAX_ROUNDS} runs, 48 hours.",
        home_as_a_sign(folder),
        quoted.join("\n")
    )
}

fn fits_where_an_agent_asks(question: &str) -> bool {
    let rows: usize = question
        .lines()
        .enumerate()
        .map(|(at, line)| {
            let lead = if at == 0 { LEAD } else { 0 };
            let width: usize = line.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum();
            (lead + width).div_ceil(COLUMNS).max(1)
        })
        .sum();
    rows <= ROWS
}

/// A request that waits for its person, with what is needed to ask about it.
struct Waiting {
    team: Team,
    keys: Keys,
    roster: Roster,
    held: Held,
    name: String,
    joined_today: bool,
    words: String,
}

/// `Err` holds the words that say why there is nothing to ask about.
fn waiting(db: &Connection, id: &str) -> Result<Waiting, String> {
    let nothing = || format!("no request `{id}` waits for a yes");
    let found = || {
        let held = number(id).and_then(|n| numbered(db, n))?;
        let team = local::team(db)?;
        let keys = team.keys().ok()?;
        let (roster, _, _) = team.roster(db)?;
        let member = team
            .members(db)
            .into_iter()
            .find(|member| member.sign == held.from)?;
        let words = opened(&team, &keys, &roster.seal_of(&held.from)?, &held)?;
        (held.state == "waiting").then_some(Waiting {
            name: member.name?,
            joined_today: held.from != roster.owner && now() - member.since < DAY,
            team,
            keys,
            roster,
            held,
            words,
        })
    };
    found().ok_or_else(nothing)
}

fn no_folder(id: &str, name: &str) -> String {
    format!("{id} is for a project none of this computer's agents has worked in, so its code is not here to run. Open that project with your agent once and approve then, or say no: pelta decline {id}. ({name} is told only what you decide.)")
}

/// What the hook does about `approve` and `decline`: the request itself is shown to the person
/// only where a person is there to read all of it.
pub fn stake(db: &Connection, asked: &Asked) -> Option<Stake> {
    let (verb, id) = match asked.args {
        ["approve", id] => ("approve", *id),
        ["decline", id] => ("decline", *id),
        _ => return None,
    };
    let asking = match waiting(db, id) {
        Ok(asking) => asking,
        Err(why) => {
            return Some(Stake::Refuse(format!(
                "Pelta: {why}. `pelta status` lists what waits."
            )))
        }
    };
    let name = &asking.name;
    if verb == "decline" {
        return Some(Stake::Ask {
            why: format!("This tells {name} no. Nothing of their request {id} runs."),
            shown: String::new(),
        });
    }
    let Some(folder) = &asking.held.folder else {
        return Some(Stake::Refuse(no_folder(id, name)));
    };
    let question = question(&asking, folder);
    Some(
        if asked.person_is_here && fits_where_an_agent_asks(&question) {
            Stake::Ask {
                shown: question.clone(),
                why: question,
            }
        } else {
            Stake::Refuse(format!(
            "{name}'s request {id} is for your person to read and answer in a terminal: there, `pelta approve {id}` shows it to them and asks. Tell them so."
        ))
        },
    )
}

/// What a pass for these arguments was made over: all the person read, so that it holds for
/// that request from that teammate about that commit, and for no other.
pub fn shown(db: &Connection, args: &[&str]) -> String {
    let ["approve", id] = args else {
        return String::new();
    };
    waiting(db, id)
        .ok()
        .and_then(|asking| Some(question(&asking, asking.held.folder.as_ref()?)))
        .unwrap_or_default()
}

/// `pelta approve <id>`. `has_read_it` when the person was shown the request as their agent
/// asked them; in a terminal it is shown here.
pub fn approve(db: &Connection, args: &[&str], has_read_it: bool) -> Outcome {
    let [id] = args else {
        return cannot("approve takes one request", "pelta status");
    };
    let mut asking = match waiting(db, id) {
        Ok(asking) => asking,
        Err(why) => return cannot(&why, "pelta status"),
    };
    let n = asking.held.n;
    if asking.held.folder.is_none() {
        asking.held.folder =
            folder_of(db, &asking.held.project).map(|folder| folder.to_string_lossy().into_owned());
        let _ = db.execute(
            "UPDATE received SET folder = ?2 WHERE n = ?1",
            (n, &asking.held.folder),
        );
    }
    let name = &asking.name;
    let Some(folder) = &asking.held.folder else {
        return cannot(
            &no_folder(id, name),
            &format!("pelta approve {id}, once the project is here"),
        );
    };
    let (commit, round) = (asking.held.commit.clone(), asking.held.round);
    let Ok(read): Result<(String, String), _> = db.query_row(
        "SELECT item, member FROM received WHERE n = ?1 AND commit_id = ?2 AND round = ?3",
        (n, &commit, round),
        |row| Ok((row.get(0)?, row.get(1)?)),
    ) else {
        return cannot(&format!("{id} no longer waits"), "pelta status");
    };
    if !has_read_it {
        eprint!("{}\nRun it? [y/N] ", question(&asking, folder));
        let _ = std::io::stderr().flush();
        let mut answer = String::new();
        let _ = std::io::stdin().lock().read_line(&mut answer);
        if !matches!(answer.trim(), "y" | "Y" | "yes") {
            return done(format!(
                "{id} still waits\nnext: pelta approve {id}, or pelta decline {id}"
            ));
        }
    }
    // The yes is for what was on the screen. The list may have changed while it was read.
    let approved = db.execute(
        "UPDATE received SET state = 'queued' WHERE n = ?1 AND state = 'waiting' AND item = ?2 AND member = ?3 AND commit_id = ?4 AND round = ?5",
        (n, &read.0, &read.1, &commit, round),
    );
    if approved.unwrap_or(0) != 1 {
        return cannot(&format!("{id} no longer waits"), "pelta status");
    }
    told(db, n);
    start_queued(db);
    done(format!(
        "{id} approved: it runs in a sandbox now, and its answer goes back to {name} by itself\nnext: nothing; pelta status shows how it went"
    ))
}

/// `pelta decline <id>`.
pub fn decline(db: &Connection, args: &[&str]) -> Outcome {
    let [id] = args else {
        return cannot("decline takes one request", "pelta status");
    };
    let Waiting {
        team,
        keys,
        roster,
        held,
        name,
        ..
    } = match waiting(db, id) {
        Ok(asking) => asking,
        Err(why) => return cannot(&why, "pelta status"),
    };
    let no = Said {
        what: What::Declined,
        words: String::new(),
        why: None,
        masked: 0,
    };
    if answer(db, &team, &keys, &roster, &held, &no).is_none() {
        return cannot("the answer could not be sealed", "pelta status");
    }
    let _ = db.execute(
        "UPDATE received SET state = 'declined' WHERE n = ?1",
        [held.n],
    );
    told(db, held.n);
    sync::changed_here(db);
    let told = match sync::once(db) {
        Ok(()) => format!("{name} is told no"),
        Err(error) => format!("{name} is told no when the team's repository answers ({error})"),
    };
    done(format!("{id} declined: {told}"))
}

/// What this computer answers a request with.
pub struct Said {
    pub what: What,
    pub words: String,
    /// A word for why the work was never got to.
    pub why: Option<&'static str>,
    /// How many things shaped like a secret were left out of the words.
    pub masked: usize,
}

impl Said {
    /// The work was never got to, for the reason this word stands for.
    pub fn never(why: &'static str) -> Said {
        Said {
            what: What::Unavailable,
            words: why.to_string(),
            why: Some(why),
            masked: 0,
        }
    }
}

/// Seals an answer and keeps it to be held out to the teammate.
pub fn answer(
    db: &Connection,
    team: &Team,
    keys: &Keys,
    roster: &Roster,
    held: &Held,
    said: &Said,
) -> Option<()> {
    let me = keys.public().sign;
    let place = Place {
        team: &team.id,
        from: &me,
        to: &held.from,
        id: &held.id,
        is_answer: true,
        round: held.round as u8,
    };
    let sealed = state::seal_text(keys, &roster.seal_of(&held.from)?, place, &said.words).ok()?;
    db.execute(
        "UPDATE received SET state = 'answered', said = ?2, why = ?3, ran = ?4, answer = ?5, answered = ?6, masked = ?7 WHERE n = ?1",
        (held.n, word(said.what), said.why, held.round, sealed, now(), said.masked as i64),
    )
    .ok()
    .map(|_| ())
}

fn word(what: What) -> &'static str {
    match what {
        What::Ask => "ask",
        What::Pass => "pass",
        What::Fail => "fail",
        What::Blocked => "blocked",
        What::Declined => "declined",
        What::Unavailable => "unavailable",
    }
}

/// What this computer holds out to its teammates as answers.
pub fn items(db: &Connection) -> Vec<Item> {
    let Ok(mut statement) = db.prepare(
        "SELECT item, member, ran, answered, said, answer FROM received WHERE answer IS NOT NULL AND answered > ?1",
    ) else {
        return Vec::new();
    };
    let rows = statement.query_map([now() - LASTS], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
            row.get(5)?,
        ))
    });
    let Ok(rows) = rows else {
        return Vec::new();
    };
    rows.flatten()
        .filter_map(|(item, member, round, at, said, sealed)| {
            let all = [
                What::Pass,
                What::Fail,
                What::Blocked,
                What::Declined,
                What::Unavailable,
            ];
            Some(Item {
                id: unhex_exact(&item)?,
                to: unhex_exact(&member)?,
                round: round as u8,
                at: at as u64,
                what: all.into_iter().find(|what| word(*what) == said)?,
                sealed,
            })
        })
        .collect()
}

/// Starts the run of the request that has waited longest with its person's yes. One runs at a
/// time: the next is started as that one ends.
pub fn start_queued(db: &Connection) {
    if !held(db, "WHERE state = 'running'", []).is_empty() {
        return;
    }
    if let Some(next) = held(db, "WHERE state = 'queued' ORDER BY n LIMIT 1", []).first() {
        let _ = run::start(&format!("t{}", next.n));
    }
}

/// A run that never said how it ended is answered for, and what a teammate who is gone asked
/// is let go of. True when that changed what this computer says.
pub fn tidy(db: &Connection, team: &Team, keys: &Keys, roster: &Roster) -> bool {
    let mut changed = false;
    for held in held(
        db,
        "WHERE state = 'running' AND answered < ?1",
        [now() - LONGEST_RUN],
    ) {
        changed |= answer(db, team, keys, roster, &held, &Said::never("stopped")).is_some();
    }
    for held in held(db, "", []) {
        if !roster.has(&held.from) {
            let _ = db.execute("DELETE FROM received WHERE n = ?1", [held.n]);
            told(db, held.n);
        }
    }
    let _ = db.execute(
        "DELETE FROM received WHERE at < ?1 AND state != 'running'",
        [now() - 90 * DAY],
    );
    changed
}

fn could_not_run(why: &str) -> &'static str {
    match why {
        "no-project" => "this computer has no folder of that project",
        "no-commit" => "the commit could not be fetched from the project's origin",
        "no-agent" => "no agent here answers a teammate inside a sandbox (Claude Code on macOS or Linux does)",
        "no-sandbox" => "the sandbox needs bwrap and socat installed",
        "stopped" => "the run did not end",
        _ => "the agent ended in an error before answering (its output is under runs/ in Pelta's folder)",
    }
}

/// What `pelta status` says about teammates' requests. The requests' own words are not in it.
pub fn status(db: &Connection, team: &Team) -> Vec<String> {
    let mut lines = Vec::new();
    for held in held(db, "ORDER BY n", []) {
        let Some(name) = name_of(db, team, &held.from) else {
            continue;
        };
        let id = format!("t{}", held.n);
        let line = match (held.state.as_str(), held.said.as_deref()) {
            ("waiting", _) => {
                let folder = held.folder.as_deref().map_or_else(
                    || "a project this computer has no folder of".to_string(),
                    home_as_a_sign,
                );
                format!("from {name}: {id} waits for your yes, for {folder}   (then: pelta approve {id}, or pelta decline {id})")
            }
            ("queued" | "running", _) => {
                format!(
                    "for {name}: {id} is running in a sandbox (round {} of {MAX_ROUNDS})",
                    held.round
                )
            }
            ("answered", Some(said)) if now() - held.answered < DAY => {
                let how = match (said, held.why.as_deref()) {
                    ("unavailable", Some(why)) => format!("could not run: {}", could_not_run(why)),
                    _ => format!("answered {said}"),
                };
                let left_out = if held.masked > 0 {
                    format!(
                        "; {} thing(s) shaped like a secret were left out of the answer",
                        held.masked
                    )
                } else {
                    String::new()
                };
                format!("for {name}: {id} {how}{left_out}")
            }
            _ => continue,
        };
        lines.push(line);
    }
    lines
}

/// The home folder, for a run that must see none of it but its tools.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// Where Pelta keeps the rooms it makes. The name is short because an agent may take a temporary
/// folder in a room only while its path is.
pub fn rooms() -> Option<PathBuf> {
    Some(store::home()?.join("w"))
}

#[cfg(test)]
pub fn held_for_tests() -> Held {
    Held {
        n: 3,
        id: [0; 16],
        from: [1; 32],
        project: [2; 32],
        sealed: Vec::new(),
        first: 1,
        commit: "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b".to_string(),
        round: 2,
        state: "waiting".to_string(),
        at: 0,
        folder: None,
        runs: 0,
        said: None,
        why: None,
        answered: 0,
        masked: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b";

    #[test]
    fn the_person_reads_who_asks_the_request_itself_and_what_a_yes_covers() {
        assert_eq!(
            worded("mina", true, COMMIT, "run the tests\nand say what fails", "/srv/app"),
            "From mina (joined today), for /srv/app:\n> run the tests\n> and say what fails\nA yes runs their commit 1a2b3c4 here in a sandbox, and their next commits for this request too: 5 runs, 48 hours."
        );
    }

    #[test]
    fn only_a_question_an_agent_shows_whole_is_asked_through_it() {
        let fits = |words: &str| {
            fits_where_an_agent_asks(&worded("mina", false, COMMIT, words, "/srv/app"))
        };
        assert!(fits("run the tests and say what fails"));
        assert!(fits(
            "run the tests\nsay what fails\nand how long they took"
        ));
        assert!(!fits(&"check this too. ".repeat(20)));
        assert!(!fits("a\nb\nc\nd\ne\nf"));
        assert!(!fits(&"가".repeat(100)));
    }
}
