//! Claude Code.

use super::json_hooks::{self, Can};
use crate::core::agent::{Agent, Event, Reply};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct ClaudeCode;

const ID: &str = "claude-code";
const SESSION: &str = "PELTA_SESSION";

impl Agent for ClaudeCode {
    fn name(&self) -> &'static str {
        "claude"
    }
    fn title(&self) -> &'static str {
        "Claude Code"
    }
    fn id(&self) -> &'static str {
        ID
    }
    fn signs_as(&self) -> &'static str {
        "noreply@anthropic.com"
    }
    fn names_its_session(&self) -> &'static [&'static str] {
        &[SESSION, "CLAUDE_CODE_SESSION_ID"]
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
    fn is_current(&self, file: &Path) -> bool {
        json_hooks::is_current(file, ID)
    }
    fn has_the_plugin(&self) -> bool {
        self.file()
            .is_some_and(|file| json_hooks::has_the_plugin(&file))
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>> {
        json_hooks::read(event, input)
    }
    fn say(&self, event: &str, reply: Reply) -> Option<Value> {
        json_hooks::say(event, reply, Can::DecideOnCommands)
    }
    fn can_ask_the_person(&self) -> bool {
        true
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
                let _ = writeln!(file, "export {SESSION}={session}");
            }
        }
    }
}
