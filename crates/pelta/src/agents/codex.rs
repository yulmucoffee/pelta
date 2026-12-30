//! Codex.

use super::json_hooks::{self, Can, Hooks, EVERY_AGENT};
use crate::core::agent::{Agent, Event, Reply};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Codex;

const HOOKS: Hooks = Hooks {
    id: "codex",
    entries: &[EVERY_AGENT],
};

impl Agent for Codex {
    fn name(&self) -> &'static str {
        "codex"
    }
    fn title(&self) -> &'static str {
        "Codex"
    }
    fn id(&self) -> &'static str {
        HOOKS.id
    }
    fn signs_as(&self) -> Option<&'static str> {
        Some("noreply@openai.com")
    }
    fn names_its_session(&self) -> &'static str {
        "CODEX_THREAD_ID"
    }
    fn file(&self) -> Option<PathBuf> {
        super::folder("CODEX_HOME", ".codex").map(|dir| dir.join("hooks.json"))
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
    /// Codex runs a hook only after its owner has looked at it.
    fn connected(&self) -> &'static str {
        "connected once you allow Pelta's hooks: type /hooks in Codex"
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>> {
        json_hooks::read(event, input)
    }
    fn say(&self, event: &str, reply: Reply) -> Option<Value> {
        json_hooks::say(event, reply, Can::OnlyTell)
    }
}
