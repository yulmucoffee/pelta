//! `pelta`: lets one coding agent ask another and get the answer back, without a person carrying it.

mod agents;
mod core;
mod screen;

use crate::core::ask::{self, Outcome};
use crate::core::{hook, init, run, store};
use std::process::ExitCode;

const HELP: &str = "\
pelta: agents asking each other, without a person in between

  pelta ask <agent> \"<request>\"   another agent checks it and you get its answer
                                   e.g. pelta ask claude \"run the tests and report what fails\"
  pelta wait <id>                  keep waiting for an answer
  pelta answer --pass|--fail|--blocked \"<result>\"   reply to the request you were sent
  pelta status                     what is open, and what waits on a person

  pelta show                       open the screen in the browser, for your person

for people:
  pelta init                       connect your agents (run once)
  pelta runner [set <agent> <command...>]   which command starts each agent
  pelta resume [<id>]              let a stopped loop ask again";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let outcome = match args.as_slice() {
        ["hook", agent, event] => {
            hook::hook(agent, event);
            return ExitCode::SUCCESS;
        }
        ["run", id] => {
            if let Some(id) = ask::parse_id(id) {
                run::run(id);
            }
            return ExitCode::SUCCESS;
        }
        ["--version"] | ["-V"] => done(format!("pelta {}", env!("CARGO_PKG_VERSION"))),
        [] | ["--help"] | ["-h"] | ["help"] => done(HELP.to_string()),
        ["ask", rest @ ..] => command_ask(rest),
        ["wait", rest @ ..] => command_wait(rest),
        ["answer", rest @ ..] => command_answer(rest),
        ["status"] => with_store(|db, cwd| ask::status(db, cwd)),
        ["resume"] => with_store(|db, cwd| ask::resume(db, cwd, None)),
        ["resume", id] => match ask::parse_id(id) {
            Some(id) => with_store(|db, cwd| ask::resume(db, cwd, Some(id))),
            None => cannot(&format!("`{id}` is not a request id"), "pelta status"),
        },
        ["runner"] => with_store(|db, _| done(run::list(db))),
        ["runner", "set", agent, command @ ..] if !command.is_empty() => with_store(|db, _| {
            let command: Vec<String> = command.iter().map(|part| part.to_string()).collect();
            match run::set(db, agent, &command) {
                Ok(()) => done(format!(
                    "{agent}: {}",
                    run::argv(db, agent).unwrap_or_default().join(" ")
                )),
                Err(error) => cannot(&error, "run the same command again"),
            }
        }),
        ["init", rest @ ..] => command_init(rest),
        ["show"] => command_show(false),
        ["show", "--print"] => command_show(true),
        ["serve"] => {
            screen::serve();
            return ExitCode::SUCCESS;
        }
        #[cfg(feature = "dev-fake")]
        ["fake", mode, ..] => fake(mode),
        [other, ..] => cannot(&format!("no command `{other}`"), "pelta --help"),
    };
    if !outcome.text.is_empty() {
        if outcome.code == 2 {
            eprintln!("{}", outcome.text);
        } else {
            println!("{}", outcome.text);
        }
    }
    ExitCode::from(outcome.code)
}

fn done(text: String) -> Outcome {
    Outcome { text, code: 0 }
}

fn cannot(what: &str, next: &str) -> Outcome {
    Outcome {
        text: format!("error: {what}\nnext: {next}"),
        code: 2,
    }
}

fn with_store(f: impl FnOnce(&mut rusqlite::Connection, &std::path::Path) -> Outcome) -> Outcome {
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(error) => {
            return cannot(
                &format!("cannot read the current folder: {error}"),
                "cd into your project",
            )
        }
    };
    match store::open() {
        Ok(mut db) => f(&mut db, &cwd),
        Err(error) => cannot(
            &error,
            "check that folder can be written, or set PELTA_HOME to one that can",
        ),
    }
}

fn take_wait<'a>(args: &[&'a str]) -> Result<(Vec<&'a str>, Option<u64>), Outcome> {
    let mut rest = Vec::new();
    let mut wait = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if *arg == "--wait" {
            match iter.next().and_then(|v| v.parse().ok()) {
                Some(seconds) => wait = Some(seconds),
                None => {
                    return Err(cannot(
                        "--wait needs a number of seconds",
                        "pelta wait <id> --wait 60",
                    ))
                }
            }
        } else {
            rest.push(*arg);
        }
    }
    Ok((rest, wait))
}

fn command_ask(args: &[&str]) -> Outcome {
    let (rest, wait) = match take_wait(args) {
        Ok(parsed) => parsed,
        Err(outcome) => return outcome,
    };
    match rest.as_slice() {
        [agent, body @ ..] if !body.is_empty() => {
            let body = body.join(" ");
            with_store(|db, cwd| ask::ask(db, cwd, agent, &body, wait))
        }
        _ => cannot(
            "ask needs an agent and a request",
            "pelta ask claude \"run the tests and report\"",
        ),
    }
}

fn command_wait(args: &[&str]) -> Outcome {
    let (rest, wait) = match take_wait(args) {
        Ok(parsed) => parsed,
        Err(outcome) => return outcome,
    };
    match rest.as_slice() {
        [id] => match ask::parse_id(id) {
            Some(id) => with_store(|db, _| ask::wait_for(db, id, wait.unwrap_or(100))),
            None => cannot(&format!("`{id}` is not a request id"), "pelta status"),
        },
        _ => cannot("wait needs a request id", "pelta status"),
    }
}

fn command_answer(args: &[&str]) -> Outcome {
    let usage = || {
        cannot(
            "answer needs one of --pass, --fail, --blocked and a result",
            "pelta answer --fail \"<what failed>\"",
        )
    };
    let mut id = None;
    let mut state = None;
    let mut words = Vec::new();
    for arg in args {
        match *arg {
            "--pass" | "--fail" | "--blocked" if state.is_none() => state = Some(&arg[2..]),
            word if state.is_none() && id.is_none() && ask::parse_id(word).is_some() => {
                id = ask::parse_id(word)
            }
            word => words.push(word),
        }
    }
    let Some(state) = state else { return usage() };
    with_store(|db, _| ask::answer(db, id, state, &words.join(" ")))
}

fn command_init(args: &[&str]) -> Outcome {
    let mut only = None;
    let mut file = None;
    let mut remove = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match *arg {
            "--remove" => remove = true,
            "--file" => file = iter.next().copied(),
            agent if only.is_none() && !agent.starts_with('-') => only = Some(agent),
            other => return cannot(&format!("init does not take `{other}`"), "pelta init"),
        }
    }
    if file.is_some() && only.is_none() {
        return cannot(
            "--file needs the agent whose file it is",
            "pelta init <agent> --file <its settings file>",
        );
    }
    with_store(|db, _| match init::init(db, only, file, remove) {
        Ok(text) => done(text),
        Err(error) if error.contains("\nnext: ") => Outcome {
            text: format!("error: {error}"),
            code: 2,
        },
        Err(error) => cannot(&error, "pelta --help"),
    })
}

fn command_show(print: bool) -> Outcome {
    if let Err(error) = store::open() {
        return cannot(
            &error,
            "check that folder can be written, or set PELTA_HOME to one that can",
        );
    }
    match screen::start() {
        Ok(address) if print => done(address),
        Ok(address) if screen::open(&address) => {
            done("opened the screen in the browser".to_string())
        }
        Ok(_) => cannot(
            "could not open a browser on this computer",
            "pelta show --print   (your person runs it and opens the address it prints)",
        ),
        Err(error) => cannot(&error, "pelta show"),
    }
}

/// Tests only: stands in for another agent. Started by `pelta run` like a real one.
#[cfg(feature = "dev-fake")]
fn fake(mode: &str) -> Outcome {
    let answer = |state: &str, text: &str| with_store(|db, _| ask::answer(db, None, state, text));
    match mode {
        "pass" => answer("pass", "all tests passed"),
        "fail" => answer("fail", "test_total failed: expected 4, got 5"),
        "blocked" => answer("blocked", "no test command in this repository"),
        "slow" => {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            answer("pass", "all tests passed")
        }
        // Never gets to the work, as an agent whose owner is signed out would.
        "signed-out" => Outcome {
            text: "Failed to authenticate: session expired".to_string(),
            code: 1,
        },
        // Leaves without answering, as an agent that forgot would.
        _ => done("I looked around and then stopped.".to_string()),
    }
}
