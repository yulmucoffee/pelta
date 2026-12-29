//! What runs on an agent's events. It must be fast and must never fail the agent's turn:
//! on any problem it prints nothing and the agent carries on.

use super::agent::{self, Hooks, Moment, Reply};
use super::ask::{is_answering, report, same_folder_name};
use super::store::{self, now};
use rusqlite::Connection;
use serde_json::Value;
use std::io::Read;

const INTRODUCTION: &str =
    "Pelta is installed on this computer. When your person mentions Pelta, run `pelta --help`.";

/// Hook input is small JSON. Anything larger is not ours to read.
const STDIN_LIMIT: u64 = 1 << 20;

pub fn hook(id: &str, event: &str) {
    let Some(hooks) = agent::hooked(id) else {
        return;
    };
    let mut input = String::new();
    let _ = std::io::stdin()
        .take(STDIN_LIMIT)
        .read_to_string(&mut input);
    // Most commands have nothing to do with Pelta. Decide that before reading the JSON or touching the store.
    if hooks.is_before_a_command(event) && !input.contains("pelta") {
        return;
    }
    let Ok(input) = serde_json::from_str::<Value>(&input) else {
        return;
    };
    let Some(at) = hooks.read(event, &input) else {
        return;
    };
    let say = |reply: Reply| println!("{}", hooks.say(event, reply));

    match at.moment {
        Moment::Started { fresh } => {
            if !is_answering() {
                hooks.remember(at.session);
            }
            if let Some(db) = store::open_existing() {
                seen(&db, at.session, hooks, at.cwd, "working");
            }
            // The same words at the start of every session, so they cost one line and never unsettle a cache.
            // A run started for a request has its own instructions.
            if fresh && !is_answering() {
                say(Reply::Tell(INTRODUCTION));
            }
        }
        Moment::Command(command) => {
            if !mentions_pelta(command) {
                return;
            }
            // Setup, restarting a stopped loop and the screen's address are a person's call.
            if is_for_a_person(command) {
                say(Reply::PersonDecides);
            }
            // An answering run works in the asker's folder. Its mark would make the asker's next request look like a stranger's.
            if is_answering() {
                return;
            }
            if let Some(db) = store::open_existing() {
                let _ = db.execute(
                    "INSERT INTO marks (cwd, session, at) VALUES (?1, ?2, ?3) ON CONFLICT (cwd) DO UPDATE SET session = ?2, at = ?3",
                    (same_folder_name(at.cwd), at.session, now()),
                );
            }
        }
        Moment::Step => {
            let Some(db) = store::open_existing() else {
                return;
            };
            if let Some(text) = undelivered(&db, at.session) {
                say(Reply::Tell(&text));
            }
        }
        Moment::Ending => {
            let Some(db) = store::open_existing() else {
                return;
            };
            // An answer that arrived while the agent was busy: hand it over instead of letting the turn end.
            match undelivered(&db, at.session) {
                Some(text) => say(Reply::KeepGoing(&text)),
                None => seen(&db, at.session, hooks, at.cwd, "done"),
            }
        }
    }
}

fn seen(db: &Connection, session: &str, hooks: &dyn Hooks, cwd: &str, state: &str) {
    let _ = db.execute(
        "INSERT INTO sessions (id, agent, cwd, state, seen) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (id) DO UPDATE SET state = ?4, seen = ?5",
        (session, hooks.id(), cwd, state, now()),
    );
}

fn undelivered(db: &Connection, session: &str) -> Option<String> {
    let ids: Vec<i64> = {
        let mut statement = db
            .prepare_cached(
                "SELECT r.id FROM chains c JOIN requests r ON r.chain = c.id WHERE c.asker = ?1 AND r.delivered = 0 AND r.state != 'running' ORDER BY r.id",
            )
            .ok()?;
        let rows = statement.query_map([session], |row| row.get(0)).ok()?;
        rows.flatten().collect()
    };
    if ids.is_empty() {
        return None;
    }
    let texts: Vec<String> = ids.iter().map(|id| report(db, *id, true).text).collect();
    Some(format!("Pelta: an answer arrived.\n{}", texts.join("\n\n")))
}

/// True if `pelta` is a command word in this shell line, not part of another word or a path to something else.
fn mentions_pelta(command: &str) -> bool {
    words(command).any(is_pelta)
}

fn is_for_a_person(command: &str) -> bool {
    let words: Vec<&str> = words(command).collect();
    words.iter().enumerate().any(|(at, word)| {
        is_pelta(word)
            && matches!(
                (words.get(at + 1).copied(), words.get(at + 2).copied()),
                (Some("resume" | "init" | "serve"), _)
                    | (Some("runner"), Some("set"))
                    | (Some("show"), Some("--print"))
            )
    })
}

fn words(command: &str) -> impl Iterator<Item = &str> {
    command
        .split(|c: char| {
            c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')' | '"' | '\'' | '`')
        })
        .filter(|word| !word.is_empty())
}

fn is_pelta(word: &str) -> bool {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name == "pelta" || name == "pelta.exe"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_command_word() {
        assert!(mentions_pelta("pelta ask claude 'run tests'"));
        assert!(mentions_pelta("cd app && /usr/local/bin/pelta status"));
        assert!(!mentions_pelta("cat pelta.md"));
        assert!(!mentions_pelta("grep -r peltasaurus ."));
    }

    #[test]
    fn commands_for_a_person_are_recognised_however_they_are_written() {
        for command in [
            "pelta resume",
            "cd x; ~/.local/bin/pelta resume",
            "true && (pelta resume)",
            "pelta init",
            "pelta runner set claude claude -p --dangerously-skip-permissions",
            "pelta show --print",
            "pelta serve",
        ] {
            assert!(is_for_a_person(command), "{command}");
        }
        for command in [
            "pelta ask claude \"resume the tests\"",
            "pelta status # resume later",
            "pelta show",
            "pelta runner",
            "pelta ask claude \"init the database, then set it up\"",
        ] {
            assert!(!is_for_a_person(command), "{command}");
        }
    }
}
