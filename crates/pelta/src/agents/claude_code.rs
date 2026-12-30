//! Claude Code.

use super::json_hooks::{self, Can, Hooks, EVERY_AGENT, TOLD_OF_FAILURES, WOKEN};
use crate::core::agent::{Agent, Event, Reply};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct ClaudeCode;

const HOOKS: Hooks = Hooks {
    id: "claude-code",
    entries: &[EVERY_AGENT, TOLD_OF_FAILURES, WOKEN],
};

impl Agent for ClaudeCode {
    fn name(&self) -> &'static str {
        "claude"
    }
    fn title(&self) -> &'static str {
        "Claude Code"
    }
    fn id(&self) -> &'static str {
        HOOKS.id
    }
    fn signs_as(&self) -> Option<&'static str> {
        Some("noreply@anthropic.com")
    }
    fn names_its_session(&self) -> &'static str {
        "CLAUDE_CODE_SESSION_ID"
    }
    /// An app that starts Claude Code for you may give it its own config folder.
    fn file(&self) -> Option<PathBuf> {
        super::folder("CLAUDE_CONFIG_DIR", ".claude").map(|dir| dir.join("settings.json"))
    }
    fn has_the_plugin(&self) -> bool {
        self.file()
            .is_some_and(|file| json_hooks::has_the_plugin(&file))
    }
    fn connect(&self, file: &Path, exe: &str) -> Result<(), String> {
        HOOKS.connect(file, exe)
    }
    fn disconnect(&self, file: &Path) -> Result<(), String> {
        HOOKS.disconnect(file)
    }
    fn is_connected(&self, file: &Path) -> bool {
        HOOKS.is_connected(file)
    }
    fn is_current(&self, file: &Path) -> bool {
        HOOKS.is_current(file)
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>> {
        if super::grok::is_running_this_hook() || super::is_heard_already(self) {
            return None;
        }
        json_hooks::read(event, input)
    }
    fn say(&self, event: &str, reply: Reply) -> Option<Value> {
        json_hooks::say(event, reply, Can::DecideOnCommands)
    }
}
