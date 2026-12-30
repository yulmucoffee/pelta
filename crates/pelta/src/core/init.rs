//! Connecting agents: puts Pelta's hooks where each agent keeps its own, and touches nothing else there.

use super::agent::{self, Agent};
use super::records;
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
                let path = agent.file().ok_or(
                    "cannot find your home folder\nnext: pelta init <agent> --file <its settings file>",
                )?;
                // Without its folder the agent is not on this computer, and Pelta does not leave one behind.
                if let Some(dir) = path.parent().filter(|dir| !dir.is_dir()) {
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
        if choice.file.is_none() && !choice.remove && agent.has_the_plugin() {
            if agent.is_connected(&path) {
                agent.disconnect(&path)?;
            }
            if !choice.connected {
                lines.push(format!("{}: connected by its plugin", agent.title()));
            }
            continue;
        }
        if choice.connected && !agent.is_connected(&path) {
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
        let home = records::home().ok_or("this computer names no home folder to keep Pelta's records in\nnext: set PELTA_HOME to a folder that can be written, then `pelta init`")?;
        records::make_folder(&home)?;
    }
    if is_any_connected {
        lines.push("next: start a new session in a project and tell your agent: Share this project with Pelta. Everyone who works in that repository does the same once.".to_string());
    }
    Ok(lines.join("\n"))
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
    match agent.file() {
        Some(file) if file.parent().is_some_and(|dir| dir.is_dir()) => {
            if agent.is_connected(&file) || agent.has_the_plugin() {
                "connected"
            } else {
                "not connected"
            }
        }
        _ => "not installed",
    }
}
