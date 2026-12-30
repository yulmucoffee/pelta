//! What runs on an agent's events. It must be fast and must never fail the agent's turn:
//! on any problem it prints nothing and the agent carries on.

use super::agent::{self, Hooks, Moment, Reply};
use super::ask::{is_answering, is_answering_for_another, report, same_folder_name};
use super::person;
use super::run;
use super::shell;
use super::store::{self, now};
use super::tree;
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

/// What working with other people adds to the hooks of a computer that does.
pub struct Fellows {
    /// Called with the store when a person's session starts or ends a turn here.
    pub at_work: fn(&Connection),
    /// Says when a command is the person's call for a reason its words alone do not show.
    pub stake: fn(&Connection, &Asked) -> Option<Stake>,
}

/// A Pelta command an agent is about to run.
pub struct Asked<'a> {
    /// What follows `pelta`.
    pub args: &'a [&'a str],
    pub session: &'a str,
    pub cwd: &'a str,
    /// True when the agent has a person there who is shown what they are asked.
    pub person_is_here: bool,
}

pub enum Stake {
    /// The person is asked. `why` is what they read; `shown` is the part of it the command acts
    /// on, so that a yes holds only for what was read.
    Ask { why: String, shown: String },
    /// Nobody can be asked from here. The words say what to do instead.
    Refuse(String),
}

pub fn hook(id: &str, event: &str, fellows: &Fellows) {
    let Some((agent, hooks)) = agent::hooked(id) else {
        return;
    };
    let mut input = String::new();
    let _ = std::io::stdin()
        .take(STDIN_LIMIT)
        .read_to_string(&mut input);
    // A run for another person's request is no session of this person's. It is told nothing and
    // leaves no mark here, whatever its agent does with hooks. What the agent wrote is still
    // taken, so that its writing never fails.
    if is_answering_for_another() {
        return;
    }
    // Most commands neither run Pelta nor start another agent. Decide that before reading the JSON or touching the store.
    let may_start_an_agent = names_a_program(&input);
    if hooks.is_before_a_command(event) && !may_start_an_agent && !input.contains("pelta") {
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
    let at_work = fellows.at_work;

    match at.moment {
        Moment::Started { fresh } => {
            if !is_answering() {
                hooks.remember(at.session);
            }
            if let Some(db) = store::open_existing() {
                store::at_once(&db, |db| {
                    seen(db, at.session, hooks, at.cwd, "working");
                    tree::session_began(db, agent, &at);
                });
                if !is_answering() {
                    at_work(&db);
                }
            }
            // The same words at the start of every session, so they cost one line and never unsettle a cache.
            // A run started for a request has its own instructions.
            if fresh && !is_answering() {
                say(Reply::Tell(INTRODUCTION));
            }
        }
        Moment::Command {
            line: command,
            call,
        } => {
            let programs = match may_start_an_agent {
                true => tree::started(command),
                false => Vec::new(),
            };
            if let Some(db) = store::open_existing().filter(|_| !programs.is_empty()) {
                store::at_once(&db, |db| {
                    tree::programs_started(db, agent, &at, &programs, call)
                });
            }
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
                    let stake = store::open_existing()
                        .filter(|_| !is_answering())
                        .and_then(|db| {
                            let asked = Asked {
                                args: &args,
                                session: at.session,
                                cwd: at.cwd,
                                person_is_here: hooks.has_a_person(&input),
                            };
                            (fellows.stake)(&db, &asked)
                        });
                    if person::is_theirs(&args) || stake.is_some() {
                        let (words, shown) = match stake {
                            Some(Stake::Refuse(words)) => (words, None),
                            Some(Stake::Ask { why, shown }) => (why, Some(shown)),
                            None => (at_stake(&args), Some(String::new())),
                        };
                        why = words;
                        say(match shown.map(|shown| pass_for(&args, &shown)) {
                            _ if is_answering() => Reply::Refuse(NOT_FROM_HERE),
                            None => Reply::Refuse(&why),
                            Some(Some(once)) => {
                                asked = person::with_pass(command, &once);
                                Reply::PersonDecides {
                                    command: &asked,
                                    why: &why,
                                }
                            }
                            Some(None) => Reply::Refuse(IN_A_TERMINAL),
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
        Moment::Step { returned } => {
            let Some(db) = store::open_existing() else {
                return;
            };
            if let Some(call) = returned.filter(|_| may_start_an_agent) {
                tree::command_returned(&db, at.session, call);
            }
            if let Some(text) = news(&db, at.session) {
                say(Reply::Tell(&text));
            }
        }
        Moment::Ending => {
            let Some(db) = store::open_existing() else {
                return;
            };
            // An answer that arrived while the agent was busy: hand it over instead of letting the turn end.
            match news(&db, at.session) {
                Some(text) => say(Reply::KeepGoing(&text)),
                None => store::at_once(&db, |db| {
                    seen(db, at.session, hooks, at.cwd, "done");
                    tree::session_ended(db, at.session);
                }),
            }
            if !is_answering() {
                at_work(&db);
            }
        }
        Moment::SubagentStarted { id, kind } => {
            if let Some(db) = store::open_existing() {
                store::at_once(&db, |db| tree::subagent_began(db, agent, &at, id, kind));
            }
        }
        Moment::SubagentEnded { id, record } => {
            if let Some(db) = store::open_existing() {
                tree::subagent_ended(&db, &at, id, record);
            }
        }
    }
}

/// True if an agent's program is named the way a command names the program it starts: a word of
/// its own, followed by its arguments. A path such as `~/.codex/sessions` is not, nor is `api `.
fn names_a_program(input: &str) -> bool {
    let is_of_a_word = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.');
    agent::told_apart().any(|agent| {
        input.match_indices(agent.name()).any(|(at, name)| {
            input[at + name.len()..].starts_with(' ') && !input[..at].ends_with(is_of_a_word)
        })
    })
}

/// What the person reads as they are asked: what their yes gives, and how it is taken back.
fn at_stake(args: &[&str]) -> String {
    match args {
        ["runner", "set", name, command @ ..] if run::lifts_the_sandbox(name, command) => format!(
            "This takes `{name}` out of its sandbox when it answers a request. It may then run any command, in every project, until you run `pelta runner reset {name}`."
        ),
        ["runner", "set", name, command @ ..] => {
            let mut said = format!(
                "This sets the command that answers as `{name}`, in every project, until you run `pelta runner reset {name}`. Agents that ask it get whatever that command allows."
            );
            if let Some(known) = agent::from_outside(name) {
                said.push_str(&format!(
                    " Pelta puts no limit of its own on what {} does.",
                    known.title()
                ));
                if let Some(asks_less) = known.asks_less_with(command) {
                    said.push(' ');
                    said.push_str(asks_less);
                }
            }
            said
        }
        ["runner", "reset", name] => {
            format!("This puts `{name}` back on the command Pelta gives it.")
        }
        ["resume", ..] => "This lets a stopped loop ask again.".to_string(),
        ["invite", name, ..] => format!(
            "This makes a line that lets one person into your team as `{name}`. Their agents can then send yours requests, and each one waits for your yes."
        ),
        ["join", ..] => "This asks to join the team that sent you this line. Its members' agents can then send yours requests, and each one waits for your yes.".to_string(),
        ["remove", name, ..] => format!(
            "First take `{name}` out of the team's repository itself, so they can no longer write there. Then this takes them off the team and gives the team a new key."
        ),
        ["leave", ..] => "This takes this computer out of its team.".to_string(),
        _ => "This Pelta command changes what your agents may do on their own. It is your call."
            .to_string(),
    }
}

/// A pass for a person's command, unless this run answers a request: it has no person to ask.
fn pass_for(args: &[&str], shown: &str) -> Option<String> {
    if is_answering() {
        return None;
    }
    person::pass(&store::open_existing()?, args, shown)
}

fn seen(db: &Connection, session: &str, hooks: &dyn Hooks, cwd: &str, state: &str) {
    let _ = db.execute(
        "INSERT INTO sessions (id, agent, cwd, state, seen) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (id) DO UPDATE SET state = ?4, seen = ?5",
        (session, hooks.id(), cwd, state, now()),
    );
}

/// What waits to be handed over as this session goes on: the answers to what it asked, and
/// what Pelta has to tell this computer's person, which whichever session hears first passes on.
/// One question to the store, since it is asked at every step an agent takes.
fn news(db: &Connection, session: &str) -> Option<String> {
    let waiting: Vec<(i64, Option<String>)> = {
        let mut statement = db
            .prepare_cached(
                "SELECT r.id, NULL, 0 FROM chains c JOIN requests r ON r.chain = c.id WHERE c.asker = ?1 AND r.delivered = 0 AND r.state != 'running' UNION ALL SELECT id, body, 1 FROM notices ORDER BY 3, 1",
            )
            .ok()?;
        let rows = statement
            .query_map([session], |row| Ok((row.get(0)?, row.get(1)?)))
            .ok()?;
        rows.flatten().collect()
    };
    let mut said = Vec::new();
    let answers: Vec<String> = waiting
        .iter()
        .filter(|(_, notice)| notice.is_none())
        .map(|(id, _)| report(db, *id, true).text)
        .collect();
    if !answers.is_empty() {
        said.push(format!(
            "Pelta: an answer arrived.\n{}",
            answers.join("\n\n")
        ));
    }
    // A run that answers a request has nobody to pass a notice on to.
    let notices = waiting
        .into_iter()
        .filter_map(|(id, notice)| Some((id, notice?)))
        .filter(|_| !is_answering());
    for (id, notice) in notices {
        // Two sessions can hear at once. Whichever takes a notice away is the one that tells.
        if db.execute("DELETE FROM notices WHERE id = ?1", [id]) == Ok(1) {
            said.push(notice);
        }
    }
    (!said.is_empty()).then(|| said.join("\n\n"))
}

/// True if `pelta` is a command word in this shell line, not part of another word or a path to something else.
fn mentions_pelta(command: &str) -> bool {
    words(command).any(is_pelta)
}

/// True when the line starts a person's command somewhere in it. Words that only name one, as
/// what another program searches for or prints, are not a start: the program itself refuses
/// whatever this misses.
fn is_for_a_person(command: &str) -> bool {
    shell::commands(command).iter().any(|words| {
        shell::program(words).is_some_and(|(name, args)| {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            name == "pelta" && person::is_theirs(&args)
        })
    })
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
    fn only_a_program_with_arguments_is_worth_reading_the_command_for() {
        assert!(names_a_program(r#"{"command":"cd x && codex exec hi"}"#));
        assert!(names_a_program(r#"{"command":"claude -p hi"}"#));
        assert!(names_a_program(r#"{"command":"/usr/local/bin/pi -p hi"}"#));
        assert!(!names_a_program(
            r#"{"command":"curl localhost/api -d 1 && gemini -p hi"}"#
        ));
        assert!(!names_a_program(
            r#"{"transcript_path":"/home/a/.claude/projects/x.jsonl","command":"ls ~/.codex"}"#
        ));
    }

    #[test]
    fn a_person_is_told_what_a_command_for_an_agent_from_outside_leaves_unguarded() {
        assert_eq!(
            at_stake(&["runner", "set", "mini", "mini", "-t", "{prompt}", "-y"]),
            "This sets the command that answers as `mini`, in every project, until you run `pelta runner reset mini`. Agents that ask it get whatever that command allows. Pelta puts no limit of its own on what mini-SWE-agent does. With `-y` it runs every command it thinks of without asking you."
        );
        assert_eq!(
            at_stake(&["runner", "set", "pi", "pi", "-p", "{prompt}"]),
            "This sets the command that answers as `pi`, in every project, until you run `pelta runner reset pi`. Agents that ask it get whatever that command allows. Pelta puts no limit of its own on what Pi does."
        );
        assert_eq!(
            at_stake(&["runner", "set", "tester", "run-tests", "{prompt}"]),
            "This sets the command that answers as `tester`, in every project, until you run `pelta runner reset tester`. Agents that ask it get whatever that command allows."
        );
    }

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
