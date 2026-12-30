//! Claude Code.

use super::json_hooks::{self, Hears, Person};
use crate::core::agent::{Agent, Event, Hooks, Reply, SignIn};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct ClaudeCode;

const ID: &str = "claude-code";
const BEFORE: &[&str] = &["claude", "-p", "{prompt}", "--allowedTools", "Bash"];
/// Any command, but still no tool besides the shell and the ones that read files.
const UNGUARDED: &[&str] = &[
    "claude",
    "-p",
    "{prompt}",
    "--tools",
    "Bash,Read,Grep,Glob",
    "--strict-mcp-config",
    "--allowedTools",
    "Bash",
];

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
    fn marks(&self) -> &'static [&'static str] {
        &["CLAUDECODE"]
    }
    fn signs_as(&self) -> Option<&'static str> {
        Some("noreply@anthropic.com")
    }
    fn works_alone(&self, args: &[String]) -> bool {
        args.iter().any(|arg| arg == "-p" || arg == "--print")
    }
    fn hooks(&self) -> Option<&dyn Hooks> {
        Some(self)
    }
}

/// Claude Code's own sandbox for the commands it runs: they write only inside the project and the
/// temporary folder and reach no network, and only then do they run without a person's yes.
/// A computer that cannot sandbox runs nothing rather than run unguarded.
/// The sandbox holds commands only, so the session keeps no other tool that writes or reaches
/// out, whatever its owner allows their own sessions.
const GUARDED: &[&str] = &[
    "claude",
    "-p",
    "{prompt}",
    "--tools",
    "Bash,Read,Grep,Glob",
    "--strict-mcp-config",
    "--settings",
    SANDBOXED,
];
const SANDBOXED: &str = r#"{"sandbox":{"enabled":true,"autoAllowBashIfSandboxed":true,"allowUnsandboxedCommands":false,"failIfUnavailable":true,"network":{"allowLocalBinding":true}}}"#;

impl Hooks for ClaudeCode {
    fn id(&self) -> &'static str {
        ID
    }
    /// An app that starts Claude Code for you may give it its own config folder.
    fn file(&self) -> Option<PathBuf> {
        super::folder("CLAUDE_CONFIG_DIR", ".claude").map(|dir| dir.join("settings.json"))
    }
    fn connect(&self, file: &Path, exe: &str) -> Result<(), String> {
        json_hooks::connect(file, ID, exe, Hears::All)
    }
    fn disconnect(&self, file: &Path) -> Result<(), String> {
        json_hooks::disconnect(file, ID)
    }
    fn is_connected(&self, file: &Path) -> bool {
        json_hooks::is_connected(file, ID)
    }
    fn hears_everything(&self, file: &Path) -> bool {
        json_hooks::hears(file, ID, Hears::All)
    }
    /// Claude Code has no sandbox on Windows, so there its commands are allowed as they are.
    fn command_when_connected(&self) -> &'static [&'static str] {
        if cfg!(windows) {
            BEFORE
        } else {
            GUARDED
        }
    }
    fn may(&self) -> &'static str {
        if cfg!(windows) {
            "it may run any command on its own, including ones that change or delete files"
        } else {
            "it may run commands on its own inside Claude Code's sandbox: they can write in the project and the temporary folder, nowhere else, and reach no network"
        }
    }
    fn commands_before(&self) -> &'static [&'static [&'static str]] {
        if cfg!(windows) {
            &[]
        } else {
            &[BEFORE]
        }
    }
    fn command_without_sandbox(&self) -> Option<&'static [&'static str]> {
        (!cfg!(windows)).then_some(UNGUARDED)
    }
    fn also_needs(&self) -> &'static [&'static str] {
        if cfg!(target_os = "linux") {
            &["bwrap", "socat"]
        } else {
            &[]
        }
    }
    fn is_before_a_command(&self, event: &str) -> bool {
        event == json_hooks::BEFORE_A_COMMAND
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>> {
        json_hooks::read(event, input)
    }
    /// Claude Code asks the person itself, whatever its permission mode.
    fn say(&self, event: &str, input: &Value, reply: Reply) -> Value {
        json_hooks::say(event, input, reply, Person::Asked)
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
