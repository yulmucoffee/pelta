//! Claude Code.

use super::json_hooks::{self, Hears, Person};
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

/// The temporary folders every program shares. A room writes in its own.
const NOT_WRITTEN: [&str; 6] = [
    "/tmp",
    "/private/tmp",
    "/var/tmp",
    "/private/var/tmp",
    "/var/folders",
    "/private/var/folders",
];
/// What a system is made of: its programs, their libraries and their settings. A room reads
/// these and what `TOOLS` names, and nothing else outside itself. `/usr` is named part by part,
/// because programs installed by hand keep their data under it.
const SYSTEM: [&str; 19] = [
    "/bin",
    "/sbin",
    "/etc",
    "/usr/bin",
    "/usr/sbin",
    "/usr/lib",
    "/usr/libexec",
    "/usr/share",
    "/usr/include",
    "/usr/local/bin",
    "/usr/local/sbin",
    "/usr/local/lib",
    "/usr/local/libexec",
    "/usr/local/share",
    "/usr/local/include",
    "/usr/local/opt",
    "/usr/local/Cellar",
    "/nix/store",
    "/run/current-system/sw",
];
/// When the path of its temporary folder is longer than about 33 letters, Claude Code uses one in
/// `/tmp` that all of its owner's sessions share. A room is closed to that one, so where an
/// owner's home has a long name, the commands are pointed back at the room's own.
const BEFORE_EACH_COMMAND: &str =
    "export TMPDIR=\"$CLAUDE_CODE_TMPDIR\" TMPPREFIX=\"$CLAUDE_CODE_TMPDIR/zsh\"\n";
const ON_LINUX: [&str; 6] = [
    "/lib",
    "/lib32",
    "/lib64",
    "/usr/lib32",
    "/usr/lib64",
    "/usr/local/lib64",
];
/// `/System` is named part by part too: it also leads to every user's files.
const ON_MACOS: [&str; 15] = [
    "/private/etc",
    "/dev",
    "/System/Library",
    "/System/Cryptexes",
    "/System/Volumes/Preboot/Cryptexes",
    "/Library/Developer/CommandLineTools",
    "/Applications/Xcode.app/Contents/Developer",
    "/private/var/db/dyld",
    "/private/var/db/timezone",
    "/private/var/db/xcode_select_link",
    "/private/var/select",
    "/opt/homebrew/bin",
    "/opt/homebrew/opt",
    "/opt/homebrew/Cellar",
    "/opt/homebrew/lib",
];
/// Folders under a home that hold the tools a project's checks start, and nothing that signs
/// their owner in anywhere. `*` stands for every folder at that place.
const TOOLS: [&str; 26] = [
    ".cargo/bin",
    ".cargo/registry",
    ".rustup/toolchains",
    ".rustup/settings.toml",
    ".nvm/versions/node/*/bin",
    ".nvm/versions/node/*/lib",
    ".nvm/versions/node/*/include",
    ".nvm/versions/node/*/share",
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
    ".local/share/uv/python",
    ".local/share/uv/tools",
    "go/bin",
    "go/pkg/mod",
];

/// The folders a pattern of `TOOLS` stands for under a home, those that are there.
fn tools(home: &Path, pattern: &str) -> Vec<PathBuf> {
    let Some((before, after)) = pattern.split_once("/*/") else {
        let tool = home.join(pattern);
        return if tool.exists() {
            vec![tool]
        } else {
            Vec::new()
        };
    };
    std::fs::read_dir(home.join(before))
        .map(|entries| entries.flatten().collect())
        .unwrap_or_else(|_| Vec::new())
        .iter()
        .map(|entry| entry.path().join(after))
        .filter(|tool| tool.exists())
        .collect()
}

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
    /// Claude Code says how it was started. Only a session in a terminal has somebody to show a
    /// question to, and the question is shown in a few lines: elsewhere its words would go to
    /// the agent instead.
    fn has_a_person(&self, input: &Value) -> bool {
        let mode = input.get("permission_mode").and_then(Value::as_str);
        std::env::var_os("CLAUDE_CODE_ENTRYPOINT").is_some_and(|started| started == "cli")
            && mode.is_some_and(|mode| ASKING_MODES.contains(&mode))
    }
    /// Restricted mode leaves out what the code in the room says about how Claude Code should
    /// behave, and the sandbox holds every command: it reads the room, the system and the named
    /// tools, it writes in the room, and it reaches no network and no port of this computer.
    /// Nothing of the run is kept among its owner's sessions.
    fn in_a_room(&self, room: &Room) -> Option<Closed> {
        if cfg!(windows) {
            return None;
        }
        let path = |path: &Path| path.to_string_lossy().into_owned();
        let mut read = vec![path(room.tree), path(room.tmp)];
        let here: &[&str] = if cfg!(target_os = "macos") {
            &ON_MACOS
        } else {
            &ON_LINUX
        };
        read.extend(
            SYSTEM
                .iter()
                .chain(here)
                .map(Path::new)
                .filter(|folder| folder.exists())
                .map(path),
        );
        read.extend(
            TOOLS
                .iter()
                .flat_map(|pattern| tools(room.home, pattern))
                .map(|tool| path(&tool)),
        );
        let settings = json!({"sandbox": {
            "enabled": true,
            "autoAllowBashIfSandboxed": true,
            "allowUnsandboxedCommands": false,
            "failIfUnavailable": true,
            "network": {"allowLocalBinding": false},
            "filesystem": {
                "denyRead": ["/"],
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
            "--no-session-persistence",
            "--tools",
            "Bash,Read,Grep,Glob",
            "--strict-mcp-config",
            "--settings",
        ];
        let mut command: Vec<String> = command.iter().map(|part| part.to_string()).collect();
        command.push(settings.to_string());
        Some(Closed {
            command,
            keeps: &["ANTHROPIC_BASE_URL"],
            keeps_places: &["CLAUDE_CONFIG_DIR"],
            sets: vec![("CLAUDE_CODE_TMPDIR", room.tmp.to_path_buf())],
            told_in_a_file: Some(("CLAUDE_ENV_FILE", BEFORE_EACH_COMMAND)),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_reads_the_tool_folders_that_are_there_and_nothing_beside_them() {
        let home = std::env::temp_dir().join(format!("pelta-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for folder in [
            ".nvm/versions/node/v22/bin",
            ".nvm/versions/node/v22/etc",
            ".nvm/versions/node/v24/lib",
            ".local/share/uv/python",
            ".local/share/uv/credentials",
        ] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        let mut found: Vec<PathBuf> = TOOLS
            .iter()
            .flat_map(|pattern| tools(&home, pattern))
            .map(|tool| tool.strip_prefix(&home).unwrap().to_path_buf())
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                ".local/share/uv/python",
                ".nvm/versions/node/v22/bin",
                ".nvm/versions/node/v24/lib"
            ]
            .map(PathBuf::from)
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[cfg(unix)]
    #[test]
    fn a_room_is_closed_to_everything_it_is_not_given() {
        let (tree, tmp, home) = (
            Path::new("/rooms/1a2b/tree"),
            Path::new("/rooms/1a2b/tmp"),
            Path::new("/nobody-lives-here"),
        );
        let closed = ClaudeCode.in_a_room(&Room { tree, tmp, home }).unwrap();
        let settings: Value = serde_json::from_str(closed.command.last().unwrap()).unwrap();
        let files = &settings["sandbox"]["filesystem"];
        assert_eq!(files["denyRead"], json!(["/"]));
        assert_eq!(files["allowWrite"], json!(["/rooms/1a2b/tmp"]));
        let read: Vec<&str> = files["allowRead"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(&read[..2], ["/rooms/1a2b/tree", "/rooms/1a2b/tmp"]);
        let whole = [
            "/", "/usr", "/var", "/opt", "/home", "/Users", "/System", "/Library", "/run",
        ];
        assert!(
            read.iter().all(|folder| !whole.contains(folder)),
            "{read:?}"
        );
        assert_eq!(
            settings["sandbox"]["network"]["allowLocalBinding"],
            json!(false)
        );
        assert_eq!(
            settings["sandbox"]["allowUnsandboxedCommands"],
            json!(false)
        );
        assert_eq!(settings["sandbox"]["failIfUnavailable"], json!(true));
        assert!(closed.command.contains(&"--restricted".to_string()));
        assert!(closed
            .command
            .contains(&"--no-session-persistence".to_string()));
    }
}
