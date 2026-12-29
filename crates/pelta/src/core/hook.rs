//! What runs on an agent's events. It must be fast and must never fail the agent's turn:
//! on any problem it prints nothing and the agent carries on.

use super::agent::{self, Hooks, Moment, Reply};
use super::ask::{is_answering, report, same_folder_name};
use super::person;
use super::run;
use super::store::{self, now};
use rusqlite::Connection;
use serde_json::Value;
use std::io::Read;

const INTRODUCTION: &str =
    "Pelta is installed on this computer. When your person mentions Pelta, run `pelta --help`.";

const ALONE: &str = "This Pelta command is your person's call. Run it with nothing before or after it, so they can be asked.";
const NOT_FROM_HERE: &str =
    "This Pelta command is your person's call, and a run that answers a request cannot make it.";
const IN_A_TERMINAL: &str =
    "This Pelta command is your person's call. Ask them to run it in a terminal.";
const ELSEWHERE: &str = "Where Pelta keeps its records is your person's call. Run this without `PELTA_HOME`, or ask them to run it in a terminal.";
const NOT_A_COMMAND: &str = "`pelta hook` is what your own program runs. It is not a command.";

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
    let say = |reply: Reply| println!("{}", hooks.say(event, &input, reply));
    let (asked, why);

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
            // The program checks that itself. Here the person is asked, where the agent can ask.
            if runs_a_hook(command) {
                say(Reply::Refuse(NOT_A_COMMAND));
                return;
            }
            // Records kept somewhere else know nothing of a loop that was stopped here.
            if command.contains(store::HOME) {
                say(Reply::Refuse(ELSEWHERE));
                return;
            }
            let direct = person::plain(command).filter(|argv| is_pelta(&argv[0]));
            match &direct {
                Some(argv) => {
                    let args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
                    let (args, _) = person::without_pass(&args);
                    if person::is_theirs(&args) {
                        say(match pass_for(&args) {
                            _ if is_answering() => Reply::Refuse(NOT_FROM_HERE),
                            Some(once) => {
                                asked = person::with_pass(command, &once);
                                why = at_stake(&args);
                                Reply::PersonDecides {
                                    command: &asked,
                                    why: &why,
                                }
                            }
                            None => Reply::Refuse(IN_A_TERMINAL),
                        });
                    }
                }
                None if is_for_a_person(command) => say(Reply::Refuse(ALONE)),
                None => {}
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

/// What the person reads as they are asked: what their yes gives, and how it is taken back.
fn at_stake(args: &[&str]) -> String {
    match args {
        ["runner", "set", name, command @ ..] if run::lifts_the_sandbox(name, command) => format!(
            "This takes `{name}` out of its sandbox when it answers a request. It may then run any command, in every project, until you run `pelta runner reset {name}`."
        ),
        ["runner", "set", name, ..] => format!(
            "This sets the command that answers as `{name}`, in every project, until you run `pelta runner reset {name}`. Agents that ask it get whatever that command allows."
        ),
        ["runner", "reset", name] => {
            format!("This puts `{name}` back on the command Pelta gives it.")
        }
        ["resume", ..] => "This lets a stopped loop ask again.".to_string(),
        _ => "This Pelta command changes what your agents may do on their own. It is your call."
            .to_string(),
    }
}

/// A pass for a person's command, unless this run answers a request: it has no person to ask.
fn pass_for(args: &[&str]) -> Option<String> {
    if is_answering() {
        return None;
    }
    person::pass(&store::open_existing()?, args)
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

/// True when the line starts a person's command somewhere in it. Words that only name one, as
/// what another program searches for or prints, are not a start: the program itself refuses
/// whatever this misses.
fn is_for_a_person(command: &str) -> bool {
    started(command).iter().any(|words| {
        let mut words = words
            .iter()
            .map(String::as_str)
            .skip_while(|word| comes_before_a_program(word));
        words.next().is_some_and(is_pelta) && person::is_theirs(&words.collect::<Vec<_>>())
    })
}

/// The commands a shell line starts, each as its words, with what stands in quotes kept as part
/// of the word it is in.
fn started(line: &str) -> Vec<Vec<String>> {
    const BETWEEN: [char; 7] = [';', '&', '|', '(', ')', '`', '\n'];
    let mut commands = Vec::new();
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for c in line.chars() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), c) => word.get_or_insert_with(String::new).push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                word.get_or_insert_with(String::new);
            }
            (None, c) if BETWEEN.contains(&c) => {
                words.extend(word.take());
                commands.push(std::mem::take(&mut words));
            }
            (None, c) if c.is_whitespace() => words.extend(word.take()),
            (None, c) => word.get_or_insert_with(String::new).push(c),
        }
    }
    words.extend(word);
    commands.push(words);
    commands
}

/// What a shell lets stand in front of the program a command starts: names it sets, words that
/// start another program on the rest of the line, and their options.
fn comes_before_a_program(word: &str) -> bool {
    let sets_a_name = word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    });
    let is_an_option = word.starts_with('-') || word.bytes().all(|c| c.is_ascii_digit());
    sets_a_name
        || is_an_option
        || matches!(
            word,
            "sudo"
                | "env"
                | "exec"
                | "command"
                | "nohup"
                | "time"
                | "timeout"
                | "nice"
                | "if"
                | "elif"
                | "while"
                | "until"
                | "then"
                | "do"
                | "else"
                | "{"
                | "!"
        )
}

/// A pass is made here, for the person. An agent that ran the hook itself would be handed one.
fn runs_a_hook(command: &str) -> bool {
    let words: Vec<&str> = words(command).collect();
    words
        .windows(2)
        .any(|pair| is_pelta(pair[0]) && pair[1] == "hook")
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
            "PELTA_HOME=/tmp/x pelta init",
            "sudo pelta init",
            "\"pelta\" 'resume'",
            "echo y | pelta resume",
            "echo $(pelta resume)",
            "if true; then pelta resume; fi",
            "{ pelta resume; }",
            "if pelta resume; then true; fi",
            "until pelta resume; do sleep 1; done",
            "sudo -n pelta init",
            "timeout 5 pelta resume",
            "nice -n 5 time -p pelta resume",
            "true\npelta resume",
        ] {
            assert!(is_for_a_person(command), "{command}");
        }
        for command in [
            "pelta ask claude \"resume the tests\"",
            "pelta status # resume later",
            "pelta show",
            "pelta runner",
            "pelta ask claude \"init the database, then set it up\"",
            "pgrep -f \"pelta serve\"",
            "pgrep -fl pelta serve",
            "ps aux | grep 'pelta serve' | grep -v grep",
            "grep -rn \"pelta init\" README.md",
            "git commit -m \"pelta resume says which loop\"",
            "echo run pelta init; echo done",
            "which pelta && pelta status",
        ] {
            assert!(!is_for_a_person(command), "{command}");
        }
    }
}
