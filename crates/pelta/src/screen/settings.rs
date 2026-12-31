//! What the settings on the page are, in the terminal: a list to choose from for a person, and
//! commands that ask nothing for their agent.

use super::hidden::Hidden;
use super::repositories;
use crate::core::agent::{self, Agent};
use crate::core::{cannot, done, failed, init, Outcome};
use std::io::{BufRead, IsTerminal, Write};

pub fn command(args: &[&str]) -> Outcome {
    let changed = match args {
        [] if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() => {
            return match choose() {
                Ok(()) => done(""),
                Err(error) => failed(&error, "pelta settings"),
            }
        }
        [] => Ok(()),
        ["hide", names @ ..] if !names.is_empty() => change(names, true),
        ["show", names @ ..] if !names.is_empty() => change(names, false),
        _ => {
            return cannot(
                "settings takes `hide <project>` or `show <project>`",
                "pelta settings",
            )
        }
    };
    match changed {
        Ok(()) => done(listed(&switches())),
        Err(error) => failed(&error, "pelta settings"),
    }
}

enum What {
    Project(String),
    Agent(&'static dyn Agent),
}

struct Switch {
    what: What,
    name: String,
    is_on: bool,
}

fn switches() -> Vec<Switch> {
    let hidden = Hidden::kept();
    let projects = repositories::known().into_iter().map(|(key, name)| Switch {
        is_on: !hidden.has(&key),
        what: What::Project(key),
        name,
    });
    let agents = agent::all().iter().filter_map(|agent| {
        let (is_on, by) = match init::link(*agent) {
            "not installed" => return None,
            "plugin" => (true, " (by its plugin)"),
            link => (link == "connected", ""),
        };
        Some(Switch {
            what: What::Agent(*agent),
            name: format!("{}{by}", agent.title()),
            is_on,
        })
    });
    projects.chain(agents).collect()
}

fn listed(switches: &[Switch]) -> String {
    let mut lines = vec!["projects on the screen".to_string()];
    let mut is_at_agents = false;
    for (at, switch) in switches.iter().enumerate() {
        if matches!(switch.what, What::Agent(_)) && !is_at_agents {
            is_at_agents = true;
            lines.push("connected agents".to_string());
        }
        let mark = if switch.is_on { 'x' } else { ' ' };
        lines.push(format!("{:>4} [{mark}] {}", at + 1, switch.name));
    }
    lines.join("\n")
}

fn choose() -> Result<(), String> {
    loop {
        let switches = switches();
        println!("{}", listed(&switches));
        print!("numbers to switch, or Enter when done: ");
        let _ = std::io::stdout().flush();
        let mut said = String::new();
        let read = std::io::stdin().lock().read_line(&mut said);
        if read.is_err() || said.trim().is_empty() {
            return Hidden::change(Vec::new(), true);
        }
        for number in said.split([' ', ',']).map(str::trim) {
            let at = number.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
            let Some(switch) = at.and_then(|at| switches.get(at)) else {
                continue;
            };
            match &switch.what {
                What::Project(key) => Hidden::change(vec![key.clone()], switch.is_on)?,
                What::Agent(agent) => println!(
                    "{}",
                    init::init(init::Choice {
                        only: Some(agent.name()),
                        remove: switch.is_on && init::link(*agent) != "plugin",
                        ..init::Choice::default()
                    })?
                ),
            }
        }
        println!();
    }
}

/// A name that two projects have is not enough to know which is meant, and what they are known by is.
fn change(names: &[&str], is_hidden: bool) -> Result<(), String> {
    let known = repositories::known();
    let mut keys = Vec::new();
    for said in names {
        let is_it = |(key, name): &&(String, String)| {
            name.eq_ignore_ascii_case(said) || key.eq_ignore_ascii_case(said)
        };
        let found: Vec<&str> = known.iter().filter(is_it).map(|(key, _)| &**key).collect();
        match found[..] {
            [key] => keys.push(key.to_string()),
            [] => return Err(format!("no project `{said}` on the screen")),
            _ => {
                let which = found.join(" and ");
                return Err(format!(
                    "`{said}` is the name of {which}: say which of these"
                ));
            }
        }
    }
    Hidden::change(keys, is_hidden)
}
