//! Codex.

use super::json_hooks::{self, Can};
use crate::core::agent::{Agent, Event, Reply};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Codex;

const ID: &str = "codex";

impl Agent for Codex {
    fn name(&self) -> &'static str {
        "codex"
    }
    fn title(&self) -> &'static str {
        "Codex"
    }
    fn id(&self) -> &'static str {
        ID
    }
    fn signs_as(&self) -> &'static str {
        "noreply@openai.com"
    }
    fn names_its_session(&self) -> &'static [&'static str] {
        &["CODEX_THREAD_ID"]
    }
    fn file(&self) -> Option<PathBuf> {
        super::folder("CODEX_HOME", ".codex").map(|dir| dir.join("hooks.json"))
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
    fn can_ask_the_person(&self) -> bool {
        false
    }
}
