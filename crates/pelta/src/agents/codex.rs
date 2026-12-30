//! Codex.

use super::json_hooks::{self, Hears, Person};
use crate::core::agent::{Agent, Event, Hooks, Reply, SignIn};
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
    fn command(&self) -> &'static [&'static str] {
        &["codex", "exec", "{prompt}"]
    }
    fn sign_in(&self) -> Option<SignIn> {
        Some(SignIn {
            check: &["login", "status"],
            signed_out: "notloggedin",
            fix: "codex login",
        })
    }
    fn marks(&self) -> &'static [&'static str] {
        &[
            "CODEX_THREAD_ID",
            "CODEX_SANDBOX",
            "CODEX_SANDBOX_NETWORK_DISABLED",
        ]
    }
    fn signs_as(&self) -> Option<&'static str> {
        Some("noreply@openai.com")
    }
    fn names_its_session(&self) -> Option<&'static str> {
        Some("CODEX_THREAD_ID")
    }
    fn hooks(&self) -> Option<&dyn Hooks> {
        Some(self)
    }
}

impl Hooks for Codex {
    fn id(&self) -> &'static str {
        ID
    }
    fn file(&self) -> Option<PathBuf> {
        super::folder("CODEX_HOME", ".codex").map(|dir| dir.join("hooks.json"))
    }
    /// Only the events it has had from the start, until a signed-in Codex has run these hooks.
    fn connect(&self, file: &Path, exe: &str) -> Result<(), String> {
        json_hooks::connect(file, ID, exe, Hears::Sessions)
    }
    fn disconnect(&self, file: &Path) -> Result<(), String> {
        json_hooks::disconnect(file, ID)
    }
    fn is_connected(&self, file: &Path) -> bool {
        json_hooks::is_connected(file, ID)
    }
    /// Codex runs a hook only after its owner has looked at it.
    fn connected(&self) -> &'static str {
        "connected once you allow Pelta's hooks: type /hooks in Codex"
    }
    /// Left alone, Codex may write nowhere, and a project's tests write as they run.
    fn command_when_connected(&self) -> &'static [&'static str] {
        &["codex", "exec", "--sandbox", "workspace-write", "{prompt}"]
    }
    fn may(&self) -> &'static str {
        "it may run commands and write inside the project on its own, nowhere else"
    }
    fn commands_before(&self) -> &'static [&'static [&'static str]] {
        &[&[
            "codex",
            "exec",
            "--sandbox",
            "workspace-write",
            "--add-dir",
            "{store}",
            "{prompt}",
        ]]
    }
    fn is_before_a_command(&self, event: &str) -> bool {
        event == json_hooks::BEFORE_A_COMMAND
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>> {
        json_hooks::read(event, input)
    }
    /// Codex cannot ask its person from a hook, so the command is refused and the agent passes it on.
    fn say(&self, event: &str, input: &Value, reply: Reply) -> Value {
        json_hooks::say(
            event,
            input,
            reply,
            Person::Told(
                "This Pelta command is your person's call. Ask them to run it in a terminal.",
            ),
        )
    }
}
