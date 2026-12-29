//! Claude Code.

use super::json_hooks::{self, Person};
use crate::core::agent::{Agent, Closed, Event, Hooks, Reply, Room, SignIn};
use serde_json::{json, Value};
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

/// Where people's own files are, and the temporary folders every program shares.
const NOT_READ: [&str; 12] = [
    "/home",
    "/Users",
    "/root",
    "/Volumes",
    "/mnt",
    "/media",
    "/tmp",
    "/private/tmp",
    "/var/tmp",
    "/private/var/tmp",
    "/var/folders",
    "/private/var/folders",
];
const NOT_WRITTEN: [&str; 6] = [
    "/tmp",
    "/private/tmp",
    "/var/tmp",
    "/private/var/tmp",
    "/var/folders",
    "/private/var/folders",
];
/// Folders under a home that hold the tools a project's checks start, and nothing that signs
/// their owner in anywhere.
const TOOLS: [&str; 22] = [
    ".cargo/bin",
    ".cargo/registry",
    ".rustup/toolchains",
    ".rustup/settings.toml",
    ".nvm/versions",
    ".volta/bin",
    ".volta/tools",
    ".bun/bin",
    ".bun/install",
    ".deno/bin",
    ".pyenv/versions",
    ".pyenv/shims",
    ".rbenv/versions",
    ".rbenv/shims",
    ".asdf/installs",
    ".asdf/shims",
    ".local/share/mise/installs",
    ".local/share/mise/shims",
    ".local/share/pnpm",
    ".local/share/uv",
    "go/bin",
    "go/pkg/mod",
];
/// The modes in which Claude Code puts a question from a hook to its person.
const ASKING_MODES: [&str; 3] = ["default", "acceptEdits", "plan"];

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
    /// Claude Code says how it was started. Only a session in a terminal has somebody to show a
    /// question to, and the question is shown in a few lines: elsewhere its words would go to
    /// the agent instead.
    fn has_a_person(&self, input: &Value) -> bool {
        let mode = input.get("permission_mode").and_then(Value::as_str);
        std::env::var_os("CLAUDE_CODE_ENTRYPOINT").is_some_and(|started| started == "cli")
            && mode.is_some_and(|mode| ASKING_MODES.contains(&mode))
    }
    /// Restricted mode leaves out what the code in the room says about how Claude Code should
    /// behave, and the sandbox holds every command: of its owner's home it reads the named tools
    /// only, it writes in the room, and it reaches no network and no port of this computer.
    fn in_a_room(&self, room: &Room) -> Option<Closed> {
        if cfg!(windows) {
            return None;
        }
        let path = |path: &Path| path.to_string_lossy().into_owned();
        let mut not_read: Vec<String> = NOT_READ.iter().map(|folder| folder.to_string()).collect();
        not_read.push(path(room.home));
        let mut read = vec![path(room.tree), path(room.tmp)];
        read.extend(
            TOOLS
                .iter()
                .map(|tool| room.home.join(tool))
                .filter(|tool| tool.exists())
                .map(|tool| path(&tool)),
        );
        let settings = json!({"sandbox": {
            "enabled": true,
            "autoAllowBashIfSandboxed": true,
            "allowUnsandboxedCommands": false,
            "failIfUnavailable": true,
            "network": {"allowLocalBinding": false},
            "filesystem": {
                "denyRead": not_read,
                "allowRead": read,
                "denyWrite": NOT_WRITTEN,
                "allowWrite": [path(room.tmp)],
            },
        }});
        let command = [
            "claude",
            "-p",
            "{prompt}",
            "--restricted",
            "--tools",
            "Bash,Read,Grep,Glob",
            "--strict-mcp-config",
            "--settings",
        ];
        let mut command: Vec<String> = command.iter().map(|part| part.to_string()).collect();
        command.push(settings.to_string());
        Some(Closed {
            command,
            keeps: &["ANTHROPIC_BASE_URL", "CLAUDE_CONFIG_DIR"],
            sets: vec![("CLAUDE_CODE_TMPDIR", room.tmp.to_path_buf())],
        })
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
