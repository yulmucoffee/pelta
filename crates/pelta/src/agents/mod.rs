//! The agent programs Pelta knows. A new one is a file here and a line in `ALL` or `FROM_OUTSIDE`.

mod claude_code;
mod codex;
mod dsh;
mod json_hooks;
mod mini;
mod opencode;
mod pi;

use crate::core::agent::Agent;

pub static ALL: &[&dyn Agent] = &[&claude_code::ClaudeCode, &codex::Codex];

/// Agents Pelta knows only from outside. It sees another agent start one, and asks one only with
/// a command its person gave, because that command decides what the agent may do alone.
pub static FROM_OUTSIDE: &[&dyn Agent] = &[&opencode::OpenCode, &pi::Pi, &mini::Mini, &dsh::Dsh];

/// An agent's own folder: where the variable it honours points, or else the usual place under home.
fn folder(variable: &str, usual: &str) -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os(variable).filter(|dir| !dir.is_empty()) {
        return Some(dir.into());
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| std::path::PathBuf::from(home).join(usual))
}
