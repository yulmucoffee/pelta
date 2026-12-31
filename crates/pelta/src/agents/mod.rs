//! The agent programs Pelta lives in. A new one is a file here and a line in `ALL`.

mod claude_code;
mod codex;
mod grok;
mod json_hooks;
mod opencode;

use crate::core::agent::Agent;

pub static ALL: &[&dyn Agent] = &[
    &claude_code::ClaudeCode,
    &codex::Codex,
    &grok::Grok,
    &opencode::OpenCode,
];

/// Set by the hooks of Pelta's plugin.
const PLUGIN: &str = "PELTA_PLUGIN";

/// A plugin's hook beside the same hook in the agent's own file, which `pelta init` left there.
/// Everything would be told twice.
fn is_heard_already(agent: &dyn Agent) -> bool {
    std::env::var_os(PLUGIN).is_some() && agent.file().is_some_and(|file| agent.is_connected(&file))
}

/// An agent's own folder: where the variable it honours points, or else the usual place under home.
fn folder(variable: &str, usual: &str) -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os(variable).filter(|dir| !dir.is_empty()) {
        return Some(dir.into());
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| std::path::PathBuf::from(home).join(usual))
}
