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

const PLUGIN: &str = "PELTA_PLUGIN";

fn is_run_by_the_plugin() -> bool {
    std::env::var_os(PLUGIN).is_some()
}

/// A plugin's hook beside the same hook in the agent's own file, which `pelta init` left there.
/// Everything would be told twice.
fn is_heard_already(agent: &dyn Agent) -> bool {
    is_run_by_the_plugin() && agent.file().is_some_and(|file| agent.is_connected(&file))
}

fn folder(variable: &str, usual: &str) -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os(variable).filter(|dir| !dir.is_empty()) {
        return Some(dir.into());
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| std::path::PathBuf::from(home).join(usual))
}
