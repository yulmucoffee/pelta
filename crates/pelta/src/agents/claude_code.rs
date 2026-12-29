//! Claude Code.

use super::json_hooks;
use crate::core::agent::{Agent, Event, Hooks, Reply, SignIn};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct ClaudeCode;

const ID: &str = "claude-code";

impl Agent for ClaudeCode {
    fn name(&self) -> &'static str {
        "claude"
    }
    fn title(&self) -> &'static str {
        "Claude Code"
    }
    fn command(&self) -> &'static [&'static str] {
        &["claude", "-p", "{prompt}"]
    }
    fn sign_in(&self) -> Option<SignIn> {
        Some(SignIn {
            check: &["auth", "status"],
            signed_out: "\"loggedin\":false",
            fix: "claude auth login",
        })
    }
    fn hooks(&self) -> Option<&dyn Hooks> {
        Some(self)
    }
}

impl Hooks for ClaudeCode {
    fn id(&self) -> &'static str {
        ID
    }
    /// An app that starts Claude Code for you may give it its own config folder.
    fn file(&self) -> Option<PathBuf> {
        super::folder("CLAUDE_CONFIG_DIR", ".claude").map(|dir| dir.join("settings.json"))
    }
    fn connect(&self, file: &Path, exe: &str) -> Result<(), String> {
        json_hooks::connect(file, ID, exe)
    }
    fn disconnect(&self, file: &Path) -> Result<(), String> {
        json_hooks::disconnect(file, ID)
    }
    fn is_connected(&self, file: &Path) -> bool {
        json_hooks::is_connected(file, ID)
    }
    fn command_when_connected(&self) -> &'static [&'static str] {
        &["claude", "-p", "{prompt}", "--allowedTools", "Bash"]
    }
    fn may(&self) -> &'static str {
        "it may run commands on its own, but not edit files"
    }
    fn is_before_a_command(&self, event: &str) -> bool {
        event == json_hooks::BEFORE_A_COMMAND
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>> {
        json_hooks::read(event, input)
    }
    /// Claude Code asks the person itself, whatever its permission mode.
    fn say(&self, event: &str, reply: Reply) -> Value {
        json_hooks::say(
            event,
            reply,
            (
                "ask",
                "This Pelta command changes what your agents may do on their own. It is your call.",
            ),
        )
    }
    /// Claude Code reads this file before each command it runs.
    fn remember(&self, session: &str) {
        let Some(path) = std::env::var_os("CLAUDE_ENV_FILE") else {
            return;
        };
        if session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            use std::io::Write;
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(file, "export PELTA_SESSION={session}");
            }
        }
    }
}
