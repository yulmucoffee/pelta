//! Connecting agents: puts Pelta's hooks where each agent keeps its own, and touches nothing else there.

use super::agent::{self, Agent, Hooks};
use super::run;
use rusqlite::Connection;
use std::path::PathBuf;

/// `only` limits it to one agent. `file` stands in for that agent's own file, wherever it would be.
pub fn init(
    db: &Connection,
    only: Option<&str>,
    file: Option<&str>,
    remove: bool,
) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy();
    let mut lines = Vec::new();
    for (agent, hooks) in chosen(only)? {
        let path = match file {
            Some(file) => PathBuf::from(file),
            None => {
                let path = hooks.file().ok_or(
                    "cannot find your home folder\nnext: pelta init <agent> --file <its settings file>",
                )?;
                // Without its folder the agent is not on this computer, and Pelta does not leave one behind.
                if let Some(dir) = path.parent().filter(|dir| !dir.is_dir()) {
                    lines.push(format!(
                        "{}: not found on this computer ({} is missing), so nothing was changed",
                        agent.title(),
                        dir.display()
                    ));
                    continue;
                }
                path
            }
        };
        if remove {
            hooks.disconnect(&path)?;
            lines.push(format!("removed Pelta's hooks from {}", path.display()));
            continue;
        }
        hooks.connect(&path, &exe)?;
        lines.push(format!(
            "{}: {} ({})",
            agent.title(),
            hooks.connected(),
            path.display()
        ));
        if !run::is_customised(db, agent.name()) {
            run::give(db, agent.name(), hooks.command_when_connected())?;
            lines.push(format!(
                "{}: when another agent asks it, {}",
                agent.name(),
                hooks.may()
            ));
        }
    }
    if !remove {
        lines.push(what_to_try(db));
    }
    Ok(lines.join("\n"))
}

fn chosen(only: Option<&str>) -> Result<Vec<(&'static dyn Agent, &'static dyn Hooks)>, String> {
    let with_hooks = |agent: &'static dyn Agent| agent.hooks().map(|hooks| (agent, hooks));
    match only {
        Some(name) => agent::named(name)
            .and_then(with_hooks)
            .map(|one| vec![one])
            .ok_or_else(|| format!("Pelta cannot connect `{name}`\nnext: pelta init")),
        None => Ok(agent::all()
            .iter()
            .copied()
            .filter_map(with_hooks)
            .collect()),
    }
}

/// The agents a person can ask, whether each is ready, and the one thing to do next.
fn what_to_try(db: &Connection) -> String {
    let agents = run::agents(db, true);
    let mut lines = vec!["agents you can ask:".to_string()];
    lines.extend(agents.iter().map(run::Agent::line));
    lines.push(
        if agents.iter().any(|agent| agent.trouble.is_none()) {
            "next: in your project, tell your agent: Fix the failing tests. Don't run them yourself: have another agent run them with `pelta ask`, and keep going until they pass."
        } else {
            "next: install or sign in to one of them, then run `pelta init` again"
        }
        .to_string(),
    );
    lines.join("\n")
}

/// Takes back the command a person chose for an agent. A connected agent answers with the command
/// `pelta init` gave it again.
pub fn reset(db: &Connection, name: &str) -> Result<(), String> {
    run::forget(db, name)?;
    let connected = agent::named(name)
        .and_then(|agent| agent.hooks())
        .filter(|hooks| link(*hooks) == "connected");
    match connected {
        Some(hooks) => run::give(db, name, hooks.command_when_connected()),
        None => Ok(()),
    }
}

/// True while Pelta was never set up on this computer: no agent connected and none ever given a
/// command. Then there is nothing for `pelta init` to change behind a person's back.
pub fn is_first(db: &Connection) -> bool {
    let connected = agent::all()
        .iter()
        .filter_map(|agent| agent.hooks())
        .any(|hooks| link(hooks) == "connected");
    !connected && !run::has_commands(db)
}

/// Whether this agent is on this computer, and whether Pelta's hooks are in its file.
pub fn link(hooks: &dyn Hooks) -> &'static str {
    match hooks.file() {
        Some(file) if file.parent().is_some_and(|dir| dir.is_dir()) => {
            if hooks.is_connected(&file) {
                "connected"
            } else {
                "not connected"
            }
        }
        _ => "not installed",
    }
}
