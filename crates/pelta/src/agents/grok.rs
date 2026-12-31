//! Grok Build.

use super::json_hooks::{self, hook, Can, Entry, Hooks};
use crate::core::agent::{Agent, Event, Reply};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Grok;

/// Set in each hook that Grok runs, and in no command its agent runs.
const EVENT: &str = "GROK_HOOK_EVENT";

const HOOKS: Hooks = Hooks {
    id: "grok",
    entries: &[ENTRIES],
};

const ENTRIES: &[Entry] = &[
    hook("SessionStart", None).beside(),
    hook("UserPromptSubmit", None),
    hook("UserPromptSubmit", None).beside(),
    hook(
        "PreToolUse",
        Some("search_replace|write|read_file|run_terminal_command"),
    ),
    hook("PostToolUse", Some("run_terminal_command")),
    hook(
        "PostToolUse",
        Some("search_replace|write|run_terminal_command"),
    )
    .beside(),
    hook("Stop", None),
    hook("Stop", None).beside(),
    hook("SessionEnd", None),
];

/// Grok also runs the hooks it finds in Claude Code's settings. What it does would be written down
/// as Claude Code's, and told twice.
pub fn is_running_this_hook() -> bool {
    std::env::var_os(EVENT).is_some()
}

/// Its hooks are not told the model. Its transcript names it with each thing its person sends.
fn model_of(line: &Value) -> Option<&str> {
    line.pointer("/params/update/_meta/modelId")?.as_str()
}

impl Agent for Grok {
    fn name(&self) -> &'static str {
        "grok"
    }
    fn title(&self) -> &'static str {
        "Grok"
    }
    fn id(&self) -> &'static str {
        HOOKS.id
    }
    fn signs_as(&self) -> Option<&'static str> {
        None
    }
    fn names_its_session(&self) -> &'static str {
        "GROK_SESSION_ID"
    }
    fn folder(&self) -> Option<PathBuf> {
        super::folder("GROK_HOME", ".grok")
    }
    /// It reads every file in this folder, so Pelta has one of its own.
    fn file(&self) -> Option<PathBuf> {
        self.folder().map(|dir| dir.join("hooks/pelta.json"))
    }
    fn hears_at_a_prompt(&self) -> bool {
        false
    }
    fn connect(&self, file: &Path, exe: &str) -> Result<(), String> {
        HOOKS.connect(file, exe)
    }
    fn disconnect(&self, file: &Path) -> Result<(), String> {
        HOOKS.remove(file)
    }
    fn is_connected(&self, file: &Path) -> bool {
        HOOKS.is_connected(file)
    }
    fn is_current(&self, file: &Path) -> bool {
        HOOKS.is_current(file)
    }
    fn comes_with(&self, model: &str) -> bool {
        model.starts_with("grok")
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>> {
        let event = json_hooks::read(event, input)?;
        let model = json_hooks::last_in_transcript(input, model_of);
        Some(Event { model, ..event })
    }
    fn say(&self, event: &str, reply: Reply) -> Option<Value> {
        json_hooks::say(event, reply, Can::OnlyTell)
    }
}
