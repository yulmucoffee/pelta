mod agents;
mod core;
mod screen;

use crate::core::{
    cannot, commands, desk, done, failed, hook, init, share, tend, wait, work, Outcome,
};
use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "\
pelta: what your agents work on in a project, where each left off, and what they learned

  pelta status                     what is under way here, and what waits for your person
  pelta status all                 the same, for every project
  pelta status week                what came of the last seven days
  pelta status <file>              who else changes a file, and how: before you change it

  pelta goal \"<what for>\" --topic \"<a word>\" [--blocked \"<by what>\"]   say what a change is for
                                   `--with <id>` is for what is done together with a teammate
  pelta learned                    what was learned here
  pelta learned --find <words>     what of it is near those words
  pelta learned [--rule | --dead-end] \"<line>\"    keep a line for whoever works here next
  pelta learned drop <id>          take it out
  pelta learned --together <repository>...    these and this are one project to your person.
                                   `--apart` is for one that is not
  pelta later \"<what>\" [--after <id>]    keep something for later; `later start <id>` takes it on
                                   `--priority urgent|low` and `--issue new`, which puts it on
                                   GitHub, are for `later` and `ask`, where your person said so
  pelta later drop <id>            take it off the list
  pelta ask <agent | teammate | team> \"<what>\" [--with <id>]    put something to another agent of
                                   your person, to a teammate, or to whoever of the team takes it
                                   first, with work they are to take on
  pelta answer <id> \"<result>\"   say what came of it

  pelta share [on | off]           let teammates see what goes on here. Your person decides
  pelta share notes                add lines about it to AGENTS.md, and a file for shared notes
  pelta issues on | off            read this project's issues on GitHub here. Your person decides.
                                   Where the project is shared they are read already. `off` stops
                                   the reading of open pull requests too
  pelta show                       open the screen in the browser, for your person
  pelta settings                   which projects that screen shows, and which agents are connected
  pelta settings hide <project>    keep a project off the screen. `show <project>` brings it back
  pelta init [<agent>] [--remove]  connect your agents (run once)
  pelta doctor                     whether Pelta runs here, and whether a newer one is out
  pelta init AGENTS.md [--remove]  tell agents without hooks, in this project's file";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let outcome = match args.as_slice() {
        ["hook", agent, event] => {
            hook::hook(agent, event);
            return ExitCode::SUCCESS;
        }
        ["tend", agent, event] => {
            tend::beside(agent, event);
            return ExitCode::SUCCESS;
        }
        ["wait", agent, event] => {
            let Some(words) = wait::wait(agent, event) else {
                return ExitCode::SUCCESS;
            };
            eprintln!("{words}");
            return ExitCode::from(2);
        }
        ["serve"] => {
            screen::serve();
            return ExitCode::SUCCESS;
        }
        ["--version"] | ["-V"] => done(format!("pelta {}", env!("CARGO_PKG_VERSION"))),
        [] | ["--help"] | ["-h"] | ["help"] => done(HELP),
        ["status"] => in_folder(|cwd| commands::status(&cwd)),
        // Agents that learned of Pelta with 0.2.3 know it as `inbox`.
        ["status", "all"] | ["inbox"] => commands::status_everywhere(),
        ["status", "week"] => commands::week(),
        ["status", file] if !file.starts_with('-') => {
            in_folder(|cwd| commands::status_of(&cwd, file))
        }
        ["learned"] => in_folder(|cwd| commands::all_learned(&cwd)),
        ["learned", "--find", words @ ..] => in_folder(|cwd| commands::find_learned(&cwd, words)),
        ["learned", id] if work::is_id(id) => in_folder(|cwd| commands::find_learned(&cwd, &[id])),
        ["goal" | "learned" | "later" | "ask" | "answer", ..] => {
            in_folder(|cwd| commands::say(&cwd, &args))
        }
        ["share", rest @ ..] => in_folder(|cwd| share::command(&cwd, rest)),
        ["issues", "on"] => in_folder(|cwd| commands::issues(&cwd, true)),
        ["issues", "off"] => in_folder(|cwd| commands::issues(&cwd, false)),
        ["init", rest @ ..] => command_init(rest),
        ["settings", rest @ ..] => screen::settings(rest),
        ["doctor"] => done(init::doctor()),
        ["show"] => command_show(false),
        ["show", "--print"] => command_show(true),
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

fn in_folder(command: impl FnOnce(PathBuf) -> Outcome) -> Outcome {
    match std::env::current_dir() {
        Ok(cwd) => command(cwd),
        Err(error) => cannot(
            &format!("cannot read the current folder: {error}"),
            "cd into your project",
        ),
    }
}

fn command_init(args: &[&str]) -> Outcome {
    let mut choice = init::Choice::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match *arg {
            "--remove" => choice.remove = true,
            "--connected" => choice.connected = true,
            "--file" => choice.file = iter.next().copied(),
            agent if choice.only.is_none() && !agent.starts_with('-') => choice.only = Some(agent),
            other => return cannot(&format!("init does not take `{other}`"), "pelta init"),
        }
    }
    if choice.file.is_some() && choice.only.is_none() {
        return cannot(
            "--file needs the agent whose file it is",
            "pelta init <agent> --file <its settings file>",
        );
    }
    let connected = match choice.only {
        Some("AGENTS.md") if choice.file.is_none() => init::guide(choice.remove),
        _ => init::init(choice),
    };
    match connected {
        Ok(text) => done(text),
        Err(error) => failed(&error, "pelta --help"),
    }
}

fn command_show(print: bool) -> Outcome {
    if let Ok(cwd) = std::env::current_dir() {
        desk::add_folder(&cwd);
    }
    match screen::start() {
        Ok(address) if print => done(address),
        Ok(address) if screen::open(&address) => done("opened the screen in the browser"),
        Ok(_) => cannot(
            "could not open a browser on this computer",
            "pelta show --print   (your person runs it and opens the address it prints)",
        ),
        Err(error) => cannot(&error, "pelta show"),
    }
}
