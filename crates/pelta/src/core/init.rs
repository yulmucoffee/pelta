//! Connecting agents: puts Pelta's hooks where each agent keeps its own, and touches nothing else there.

use super::agent::{self, Agent};
use super::checkout::Checkout;
use super::desk;
use super::guide;
use super::share;
use std::path::PathBuf;

#[derive(Default)]
pub struct Choice<'a> {
    pub only: Option<&'a str>,
    /// Stands in for that agent's own file, wherever it would be.
    pub file: Option<&'a str>,
    pub remove: bool,
    /// Only agents that already are connected, so that an update brings back none a person took out.
    pub connected: bool,
}

pub fn init(choice: Choice) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy();
    let mut lines = Vec::new();
    let mut is_any_connected = false;
    for agent in chosen(choice.only)? {
        let path = match choice.file {
            Some(file) => PathBuf::from(file),
            None => {
                let (Some(path), Some(dir)) = (agent.file(), agent.folder()) else {
                    return Err(
                        "cannot find your home folder\nnext: pelta init <agent> --file <its settings file>".to_string(),
                    );
                };
                // Without its folder the agent is not on this computer, and Pelta does not leave one behind.
                if !dir.is_dir() {
                    if !choice.connected {
                        lines.push(format!(
                            "{}: not found on this computer ({} is missing), so nothing was changed",
                            agent.title(),
                            dir.display()
                        ));
                    }
                    continue;
                }
                path
            }
        };
        if choice.connected && !agent.is_connected(&path) {
            continue;
        }
        if choice.file.is_none() && !choice.remove && agent.has_the_plugin() {
            agent.disconnect(&path)?;
            lines.push(format!("{}: connected by its plugin", agent.title()));
            continue;
        }
        if choice.remove {
            agent.disconnect(&path)?;
            lines.push(format!("removed Pelta's hooks from {}", path.display()));
            continue;
        }
        if choice.connected && agent.is_current(&path) {
            continue;
        }
        agent.connect(&path, &exe)?;
        is_any_connected = true;
        lines.push(format!(
            "{}: {} ({})",
            agent.title(),
            agent.connected(),
            path.display()
        ));
    }
    if !choice.remove {
        let home = desk::home().ok_or("this computer names no home folder to keep Pelta's records in\nnext: set PELTA_HOME to a folder that can be written, then `pelta init`")?;
        desk::make_folder(&home)?;
    }
    if is_any_connected {
        lines.push(
            "work as you always do. An agent that is open already may need a new session"
                .to_string(),
        );
    }
    if !choice.remove && !choice.connected {
        let here = std::env::current_dir().ok();
        let here = here.and_then(|here| Checkout::around(&here));
        lines.extend(here.and_then(|here| share::offer(&here)));
    }
    Ok(lines.join("\n"))
}

/// For agents that have no hooks: four lines in the file they read, in the project around here.
pub fn guide(remove: bool) -> Result<String, String> {
    let here = std::env::current_dir().map_err(|e| e.to_string())?;
    let checkout = Checkout::around(&here)
        .ok_or("this folder is not in a git repository\nnext: cd into the project it is about")?;
    let file = guide::file(&checkout.folder, "AGENTS.md")?;
    let is_changed = match remove {
        true => guide::take_out(&file)?,
        false => guide::put_in(&file)?,
    };
    let file = file.display();
    Ok(match (remove, is_changed) {
        (false, true) => format!("{file}: agents that read it now know of Pelta. Everyone who gets this repository gets these lines"),
        (false, false) => format!("{file}: has the lines already"),
        (true, true) => format!("removed Pelta's lines from {file}"),
        (true, false) => format!("{file}: has no lines of Pelta's"),
    })
}

fn chosen(only: Option<&str>) -> Result<Vec<&'static dyn Agent>, String> {
    match only {
        Some(name) => agent::named(name)
            .map(|one| vec![one])
            .ok_or_else(|| format!("Pelta cannot connect `{name}`\nnext: pelta init")),
        None => Ok(agent::all().to_vec()),
    }
}

/// Whether this agent is on this computer, and whether Pelta's hooks are in its file.
pub fn link(agent: &dyn Agent) -> &'static str {
    let is_here = agent.folder().is_some_and(|dir| dir.is_dir());
    match agent.file().filter(|_| is_here) {
        Some(file) if agent.is_connected(&file) || agent.has_the_plugin() => "connected",
        Some(_) => "not connected",
        None => "not installed",
    }
}
