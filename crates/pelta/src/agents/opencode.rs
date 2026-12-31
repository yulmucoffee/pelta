//! OpenCode. It has no hooks file: a plugin, which is a file of JavaScript in its own folder, hears
//! what happens and hands it on.

use super::json_hooks::{self, Can};
use crate::core::agent::{Agent, Event, Reply};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct OpenCode;

const PLUGIN: &str = include_str!("opencode.js");
/// Stands in the plugin where the path of this program goes.
const PATH: &str = "'the path of pelta'";

fn plugin(exe: &str) -> String {
    PLUGIN.replace(PATH, &json!(exe).to_string())
}

/// What `connect` wrote, whichever Pelta it was and wherever that one is.
fn is_ours(file: &str) -> bool {
    file.starts_with("// Written by `pelta init`")
}

impl Agent for OpenCode {
    fn name(&self) -> &'static str {
        "opencode"
    }
    fn title(&self) -> &'static str {
        "OpenCode"
    }
    fn id(&self) -> &'static str {
        "opencode"
    }
    fn signs_as(&self) -> Option<&'static str> {
        None
    }
    fn names_its_session(&self) -> &'static str {
        "OPENCODE_SESSION_ID"
    }
    fn folder(&self) -> Option<PathBuf> {
        super::folder("XDG_CONFIG_HOME", ".config").map(|dir| dir.join("opencode"))
    }
    fn file(&self) -> Option<PathBuf> {
        self.folder().map(|dir| dir.join("plugins/pelta.js"))
    }
    fn shuts_its_commands_in(&self) -> bool {
        false
    }
    fn connect(&self, file: &Path, exe: &str) -> Result<(), String> {
        json_hooks::write_file(file, &plugin(exe))
    }
    fn disconnect(&self, file: &Path) -> Result<(), String> {
        if !self.is_connected(file) {
            return Ok(());
        }
        std::fs::remove_file(file).map_err(|e| format!("cannot remove {}: {e}", file.display()))
    }
    fn is_connected(&self, file: &Path) -> bool {
        std::fs::read_to_string(file).is_ok_and(|file| is_ours(&file))
    }
    fn is_current(&self, file: &Path) -> bool {
        let (before, after) = PLUGIN.split_once(PATH).unwrap_or_default();
        std::fs::read_to_string(file)
            .is_ok_and(|file| file.starts_with(before) && file.ends_with(after))
    }
    /// It has no model of its own, so whichever runs in it was chosen.
    fn comes_with(&self, _: &str) -> bool {
        false
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>> {
        json_hooks::read(event, input)
    }
    fn say(&self, event: &str, reply: Reply) -> Option<Value> {
        json_hooks::say(event, reply, Can::OnlyTell)
    }
}
