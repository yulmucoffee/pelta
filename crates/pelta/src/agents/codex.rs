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
    fn has_the_plugin(&self) -> bool {
        let config = self.folder().map(|dir| dir.join("config.toml"));
        let config = config.and_then(|file| std::fs::read_to_string(file).ok());
        config.is_some_and(|config| turns_the_plugin_on(&config))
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
    fn comes_with(&self, model: &str) -> bool {
        let is_open = model.starts_with("gpt-oss");
        !is_open
            && ["gpt-", "codex-", "o1", "o3", "o4"]
                .iter()
                .any(|name| model.starts_with(name))
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>> {
        if super::is_heard_already(self) {
            return None;
        }
        json_hooks::read(event, input)
    }
    fn say(&self, event: &str, reply: Reply) -> Option<Value> {
        json_hooks::say(event, reply, Can::OnlyTell)
    }
}

/// Reads the one table Codex writes for a plugin, whichever marketplace it came from.
fn turns_the_plugin_on(config: &str) -> bool {
    let mut is_ours = false;
    config.lines().map(str::trim).any(|line| {
        if line.starts_with('[') {
            is_ours = line.starts_with("[plugins.\"pelta@");
        }
        is_ours && line.split_whitespace().collect::<String>() == "enabled=true"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plugin_is_found_in_what_codex_writes() {
        let on = "model = \"x\"\n\n[plugins.\"pelta@pelta\"]\nenabled = true\n";
        let off =
            "[plugins.\"pelta@pelta\"]\nenabled = false\n[plugins.\"other@x\"]\nenabled = true\n";
        assert!(turns_the_plugin_on(on));
        assert!(!turns_the_plugin_on(off));
    }
}
