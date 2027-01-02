use crate::core::agent::{Event, Moment, Reply};
use crate::core::conversation;
use serde_json::{json, Map, Value};
use std::path::Path;
use std::time::Duration;

/// How long an agent waits for a hook that hangs, in seconds. One that works takes a few milliseconds,
/// and Codex warns its person of more at the end of a session.
const PATIENCE: u32 = 3;

const WAKING: u32 = 8 * 60 * 60;

const UNTOLD: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Entry {
    event: &'static str,
    tools: Option<&'static str>,
    how: How,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum How {
    InFront,
    Beside,
    Waking,
}

impl How {
    fn command(self) -> &'static str {
        match self {
            How::InFront => "hook",
            How::Beside => "tend",
            How::Waking => "wait",
        }
    }

    fn of(command: &str) -> How {
        let is = |how: &How| command.contains(&format!(" {} ", how.command()));
        [How::Beside, How::Waking]
            .into_iter()
            .find(is)
            .unwrap_or(How::InFront)
    }
}

pub const fn hook(event: &'static str, tools: Option<&'static str>) -> Entry {
    Entry {
        event,
        tools,
        how: How::InFront,
    }
}

impl Entry {
    pub const fn beside(self) -> Entry {
        Entry {
            how: How::Beside,
            ..self
        }
    }
}

/// Codex matches these names too, though it then calls the tool that ran `apply_patch`.
pub const EVERY_AGENT: &[Entry] = &[
    hook("SessionStart", None).beside(),
    hook("UserPromptSubmit", None),
    hook("UserPromptSubmit", None).beside(),
    hook("PreToolUse", Some("Edit|Write|NotebookEdit|Read|Bash")),
    hook("PostToolUse", Some("Bash")),
    hook("PostToolUse", Some("Edit|Write|NotebookEdit|Bash")).beside(),
    hook("Stop", None),
    hook("Stop", None).beside(),
    hook("SessionEnd", None),
];
pub const TOLD_OF_FAILURES: &[Entry] = &[
    hook("PostToolUseFailure", Some("Bash")),
    hook("PostToolUseFailure", Some("Bash")).beside(),
];

pub const WOKEN: &[Entry] = &[Entry {
    event: "Stop",
    tools: None,
    how: How::Waking,
}];

pub struct Hooks {
    pub id: &'static str,
    pub entries: &'static [&'static [Entry]],
}

impl Hooks {
    fn wanted(&self) -> impl Iterator<Item = &'static Entry> {
        self.entries.iter().copied().flatten()
    }

    pub fn connect(&self, file: &Path, exe: &str) -> Result<(), String> {
        change(file, self, Some(exe))
    }

    pub fn disconnect(&self, file: &Path) -> Result<(), String> {
        change(file, self, None)
    }

    pub fn remove(&self, file: &Path) -> Result<(), String> {
        self.disconnect(file)?;
        if read_file(file)? == json!({}) && file.exists() {
            std::fs::remove_file(file)
                .map_err(|e| format!("cannot remove {}: {e}", file.display()))?;
        }
        Ok(())
    }

    pub fn is_connected(&self, file: &Path) -> bool {
        read_file(file).is_ok_and(|settings| !self.found(&settings).is_empty())
    }

    pub fn is_current(&self, file: &Path) -> bool {
        read_file(file).is_ok_and(|settings| {
            let mut wanted: Vec<_> = self
                .wanted()
                .map(|entry| (entry.event, entry.tools, entry.how))
                .collect();
            let mut found = self.found(&settings);
            wanted.sort_unstable();
            found.sort_unstable();
            found == wanted
        })
    }

    fn found<'a>(&self, settings: &'a Value) -> Vec<(&'a str, Option<&'a str>, How)> {
        let events = settings.get("hooks").and_then(Value::as_object);
        events
            .into_iter()
            .flatten()
            .filter_map(|(event, groups)| Some((event, groups.as_array()?)))
            .flat_map(|(event, groups)| groups.iter().map(move |group| (event, group)))
            .flat_map(|(event, group)| {
                let tools = group.get("matcher").and_then(Value::as_str);
                let commands = commands_in(group).filter(|command| is_ours(command, self.id));
                commands.map(move |command| (event.as_str(), tools, How::of(command)))
            })
            .collect()
    }
}

pub fn has_the_plugin(file: &Path) -> bool {
    read_file(file).is_ok_and(|settings| {
        let plugins = settings.get("enabledPlugins").and_then(Value::as_object);
        plugins
            .into_iter()
            .flatten()
            .any(|(name, is_on)| name.starts_with("pelta@") && is_on == true)
    })
}

pub fn read<'a>(event: &str, input: &'a Value) -> Option<Event<'a>> {
    let text = |name: &str| input.get(name).and_then(Value::as_str);
    let given = |name: &str| input.pointer(name).and_then(Value::as_str);
    let tool = text("tool_name").unwrap_or_default();
    let command = given("/tool_input/command").unwrap_or_default();
    let moment = match (event, tool) {
        ("SessionStart", _) if text("source") == Some("compact") => Moment::Compacted,
        ("SessionStart", _) => Moment::Started,
        ("UserPromptSubmit", _) => Moment::Prompted(text("prompt").unwrap_or_default()),
        ("PreToolUse", "Bash" | "run_terminal_command") => Moment::Command {
            line: command,
            can_ask: matches!(
                text("permission_mode"),
                Some("default" | "acceptEdits" | "plan" | "auto")
            ),
        },
        ("PreToolUse", "Read") => Moment::Reading(given("/tool_input/file_path")?),
        ("PreToolUse", "read_file") => Moment::Reading(given("/tool_input/target_file")?),
        ("PreToolUse", _) => Moment::Editing {
            files: files(input),
            text: ["content", "new_string", "new_source", "command"]
                .iter()
                .find_map(|name| input.get("tool_input")?.get(name)?.as_str())
                .unwrap_or_default(),
        },
        ("PostToolUse" | "PostToolUseFailure", "Bash" | "run_terminal_command") => Moment::Ran {
            line: command,
            failed: event == "PostToolUseFailure" || exit_code(input).is_some_and(|code| code != 0),
            output: output(input),
            took: input
                .get("duration_ms")
                .and_then(Value::as_u64)
                .map_or(UNTOLD, Duration::from_millis),
        },
        ("PostToolUse", _) => Moment::Stepped,
        ("Stop", _) => Moment::Ended(text("last_assistant_message").unwrap_or_default()),
        ("SessionEnd", _) => Moment::Ended(""),
        _ => return None,
    };
    Some(Event {
        session: text("session_id")?,
        cwd: text("cwd").unwrap_or(""),
        model: text("model").map(str::to_string),
        conversation: transcript(input).unwrap_or_default(),
        moment,
    })
}

fn transcript(input: &Value) -> Option<&str> {
    let file = input.get("transcript_path");
    file.or(input.get("transcriptPath"))?.as_str()
}

pub fn last_in_transcript(input: &Value, find: impl Fn(&Value) -> Option<&str>) -> Option<String> {
    conversation::last(Path::new(transcript(input)?), |line| {
        let line: Value = serde_json::from_str(line).ok()?;
        find(&line).map(str::to_string)
    })
}

/// Most of a transcript is what the tools gave back, so a line is taken apart only if it is marked.
pub fn marked(line: &str, marks: &[&str]) -> Option<Value> {
    let is_marked = marks.iter().any(|mark| line.contains(mark));
    is_marked.then(|| serde_json::from_str(line).ok())?
}

/// What a person sent is one text, or several with pictures among them.
pub fn words(sent: &Value) -> String {
    match sent {
        Value::Array(parts) => parts.iter().map(words).collect::<Vec<_>>().join("\n"),
        sent => sent
            .as_str()
            .or(sent["text"].as_str())
            .unwrap_or_default()
            .to_string(),
    }
}

fn output(input: &Value) -> String {
    let printed = [
        "/tool_response",
        "/tool_response/stdout",
        "/tool_response/stderr",
        "/tool_response/output_for_prompt",
        "/error",
    ];
    let printed: Vec<&str> = printed
        .iter()
        .filter_map(|part| input.pointer(part)?.as_str())
        .collect();
    printed.join("\n")
}

fn exit_code(input: &Value) -> Option<i64> {
    input.pointer("/tool_response/exit_code")?.as_i64()
}

fn files(input: &Value) -> Vec<&str> {
    let given = |name: &str| input.pointer(name).and_then(Value::as_str);
    if let Some(file) = given("/tool_input/file_path").or(given("/tool_input/notebook_path")) {
        return vec![file];
    }
    if given("/tool_name") != Some("apply_patch") {
        return Vec::new();
    }
    given("/tool_input/command")
        .unwrap_or("")
        .lines()
        .filter_map(|line| line.strip_prefix("*** "))
        .filter_map(|line| line.split_once(": "))
        .filter(|(what, _)| {
            matches!(
                *what,
                "Add File" | "Update File" | "Delete File" | "Move to"
            )
        })
        .map(|(_, file)| file.trim())
        .collect()
}

#[derive(PartialEq)]
pub enum Can {
    DecideOnCommands,
    OnlyTell,
}

pub fn say(event: &str, reply: Reply, can: Can) -> Option<Value> {
    match reply {
        Reply::Tell { agent, person } => {
            let mut said = json!({});
            if !agent.is_empty() {
                said["hookSpecificOutput"] =
                    json!({"hookEventName": event, "additionalContext": agent});
            }
            if !person.is_empty() {
                said["systemMessage"] = json!(person);
            }
            Some(said)
        }
        Reply::Let | Reply::Ask(_) if can == Can::OnlyTell => None,
        Reply::Ask(why) => Some(json!({"hookSpecificOutput": {
            "hookEventName": event,
            "permissionDecision": "ask",
            "permissionDecisionReason": why,
        }})),
        Reply::Let => Some(json!({"hookSpecificOutput": {
            "hookEventName": event,
            "permissionDecision": "allow",
        }})),
    }
}

fn change(file: &Path, hooks: &Hooks, exe: Option<&str>) -> Result<(), String> {
    // The agent runs the hook through a shell, with Pelta's path in double quotes.
    let changed_by_a_shell = if cfg!(windows) { "\"$`\n" } else { "\"$`\\\n" };
    if let Some(odd) = exe.and_then(|exe| exe.chars().find(|c| changed_by_a_shell.contains(*c))) {
        return Err(format!(
            "pelta is installed under a path with `{odd}` in it, which a shell would change\nnext: move pelta to a plain path such as ~/.local/bin, then run this again"
        ));
    }
    // A settings file that is a link stays a link: the change goes to the file it points at.
    let file = &std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let mut settings = read_file(file)?;
    let root = settings.as_object_mut().ok_or_else(|| {
        format!(
            "{} is not a JSON object\nnext: fix the file, then run this again",
            file.display()
        )
    })?;
    let before = root.clone();
    edit(root, hooks, exe);
    if *root == before {
        return Ok(());
    }
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())? + "\n";
    write_file(file, &text)
}

fn read_file(path: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(json!({})),
        Ok(text) => serde_json::from_str(&text).map_err(|e| {
            format!(
                "{} is not valid JSON ({e})\nnext: fix the file, then run this again",
                path.display()
            )
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

/// Writes beside the file and renames over it, so a crash never leaves half a settings file.
pub fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let temp = path.with_extension(format!("pelta-{}", std::process::id()));
    let cannot = |e: std::io::Error| format!("cannot write {}: {e}", temp.display());
    let _ = std::fs::remove_file(&temp);
    let mut new = std::fs::OpenOptions::new();
    new.write(true).create_new(true);
    // People keep keys in these files. A new one is theirs alone, and an old one keeps the mode it had.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mode = std::fs::metadata(path).map_or(0o600, |meta| meta.permissions().mode() & 0o777);
        new.mode(mode);
    }
    std::io::Write::write_all(&mut new.open(&temp).map_err(cannot)?, text.as_bytes())
        .map_err(cannot)?;
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&temp, meta.permissions());
    }
    std::fs::rename(&temp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn commands_in(group: &Value) -> impl Iterator<Item = &str> {
    let hooks = group.get("hooks").and_then(Value::as_array);
    let commands = hooks.into_iter().flatten();
    commands.filter_map(|hook| hook.get("command")?.as_str())
}

fn is_ours(command: &str, id: &str) -> bool {
    let calls = ["hook", "tend", "wait"].map(|call| format!(" {call} {id} "));
    command.contains("pelta") && calls.iter().any(|call| command.contains(call))
}

fn edit(root: &mut Map<String, Value>, ours: &Hooks, exe: Option<&str>) {
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let Some(hooks) = hooks.as_object_mut() else {
        return;
    };
    // A person may have put a hook of their own into a group beside Pelta's. That one stays.
    for groups in hooks.values_mut().filter_map(Value::as_array_mut) {
        groups.retain_mut(|group| {
            let Some(in_group) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let all = in_group.len();
            in_group.retain(|hook| {
                let command = hook.get("command").and_then(Value::as_str);
                !command.is_some_and(|command| is_ours(command, ours.id))
            });
            in_group.len() == all || !in_group.is_empty()
        });
    }
    for entry in ours.wanted().filter(|_| exe.is_some()) {
        let groups = hooks.entry(entry.event).or_insert_with(|| json!([]));
        if let Some(groups) = groups.as_array_mut() {
            groups.push(group(entry, ours.id, exe.unwrap_or_default()));
        }
    }
    hooks.retain(|_, groups| groups.as_array().is_none_or(|groups| !groups.is_empty()));
    if hooks.is_empty() {
        root.remove("hooks");
    }
}

fn group(entry: &Entry, id: &str, exe: &str) -> Value {
    let (what, event) = (entry.how.command(), entry.event);
    let mut command = format!("\"{exe}\" {what} {id} {event}");
    if entry.how == How::Beside {
        // Not every agent has a word for a hook it does not wait for, and those that do end it when
        // they end. The shell puts it aside in all of them. What a shell puts aside has nothing to
        // read, unless it is handed over under another number.
        command = format!("{{ {command} <&3 >/dev/null 2>&1 & }} 3<&0");
    }
    let mut hook = json!({"type": "command", "command": command, "timeout": PATIENCE});
    if entry.how == How::Waking {
        hook["asyncRewake"] = json!(true);
        hook["timeout"] = json!(WAKING);
    }
    let mut group = Map::new();
    if let Some(tools) = entry.tools {
        group.insert("matcher".into(), json!(tools));
    }
    group.insert("hooks".into(), json!([hook]));
    Value::Object(group)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: Hooks = Hooks {
        id: "claude-code",
        entries: &[EVERY_AGENT, TOLD_OF_FAILURES, WOKEN],
    };
    const CODEX: Hooks = Hooks {
        id: "codex",
        entries: &[EVERY_AGENT],
    };

    #[test]
    fn adds_once_and_removes_only_its_own() {
        let before = json!({
            "model": "x",
            "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "other-tool stop"}]}]}
        });
        let mut settings = before.clone();
        let root = settings.as_object_mut().unwrap();
        edit(root, &CLAUDE, Some("/bin/pelta"));
        edit(root, &CLAUDE, Some("/bin/pelta"));
        edit(root, &CODEX, Some("/bin/pelta"));
        assert_eq!(
            root["hooks"]["SessionEnd"],
            json!([
                {"hooks": [{"type": "command", "command": "\"/bin/pelta\" hook claude-code SessionEnd", "timeout": 3}]},
                {"hooks": [{"type": "command", "command": "\"/bin/pelta\" hook codex SessionEnd", "timeout": 3}]},
            ])
        );
        assert_eq!(
            root["hooks"]["PostToolUseFailure"][1],
            json!({
                "matcher": "Bash",
                "hooks": [{"type": "command", "command": "{ \"/bin/pelta\" tend claude-code PostToolUseFailure <&3 >/dev/null 2>&1 & } 3<&0", "timeout": 3}]
            })
        );
        edit(root, &CODEX, None);
        edit(root, &CLAUDE, None);
        assert_eq!(settings, before);
    }

    #[test]
    fn a_hook_that_a_person_put_beside_one_of_pelta_stays() {
        let file = std::env::temp_dir().join(format!("hooks-beside-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        CODEX.connect(&file, "/bin/pelta").unwrap();
        let mut settings = read_file(&file).unwrap();
        let theirs = json!({"type": "command", "command": "prettier --write ."});
        let beside = settings["hooks"]["PostToolUse"][1]["hooks"].as_array_mut();
        beside.unwrap().insert(0, theirs.clone());
        std::fs::write(&file, settings.to_string()).unwrap();
        assert!(CODEX.is_current(&file));

        CODEX.connect(&file, "/bin/pelta").unwrap();
        CODEX.disconnect(&file).unwrap();
        assert_eq!(
            read_file(&file).unwrap(),
            json!({"hooks": {"PostToolUse": [
                {"matcher": "Edit|Write|NotebookEdit|Bash", "hooks": [theirs]}
            ]}})
        );
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn the_hooks_of_an_earlier_version_are_told_from_todays_and_replaced() {
        let file = std::env::temp_dir().join(format!("hooks-{}.json", std::process::id()));
        let old = json!({"hooks": {"PreToolUse": [
            {"matcher": "Bash", "hooks": [{"type": "command", "command": "\"/bin/pelta\" hook codex PreToolUse"}]}
        ]}});
        std::fs::write(&file, old.to_string()).unwrap();
        assert!(CODEX.is_connected(&file) && !CODEX.is_current(&file));
        CODEX.connect(&file, "/bin/pelta").unwrap();
        assert!(CODEX.is_current(&file));
        CODEX.disconnect(&file).unwrap();
        assert_eq!(read_file(&file).unwrap(), json!({}));
        std::fs::remove_file(file).unwrap();
    }

    fn in_the_plugin(hooks: &Hooks) -> Value {
        const NONE_HERE: &str = r#"echo '{"systemMessage":"Pelta: one step is left. Tell your agent: Install Pelta (Pelta 설치해줘)"}'"#;
        // A session in the cloud gets a new computer each time, and nobody is there to install it.
        const FETCHED: &str = r#"{ [ "$CLAUDE_CODE_REMOTE" = true ] && PELTA_PLUGIN=1 sh "$CLAUDE_PLUGIN_ROOT/skills/pelta/install.sh" </dev/null >/dev/null 2>&1 && p="$HOME/.local/bin/pelta"; } || "#;
        let mut root = Map::new();
        edit(&mut root, hooks, Some("$p"));
        let events = root["hooks"].as_object_mut().unwrap();
        for (event, groups) in events {
            for group in groups.as_array_mut().unwrap() {
                let command = &mut group["hooks"][0]["command"];
                let run = command
                    .as_str()
                    .unwrap()
                    .replace("\"$p\"", "PELTA_PLUGIN=1 \"$p\"");
                let none = match (event.as_str(), hooks.id) {
                    ("SessionStart", "claude-code") => {
                        format!("{FETCHED}{{ {NONE_HERE}; exit 0; }}")
                    }
                    ("SessionStart", _) => format!("{{ {NONE_HERE}; exit 0; }}"),
                    _ => "exit 0".to_string(),
                };
                *command = json!(format!(
                    "p=\"$HOME/.local/bin/pelta\"; [ -x \"$p\" ] || p=$(command -v pelta) || {none}; {run}"
                ));
            }
        }
        Value::Object(root)
    }

    #[test]
    fn the_plugin_has_the_hooks_that_init_writes() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugin");
        for hooks in [CLAUDE, CODEX] {
            let file = folder.join(format!("hooks/{}.json", hooks.id));
            let wanted = in_the_plugin(&hooks);
            if std::env::var_os("PELTA_WRITE_PLUGIN").is_some() {
                write_file(
                    &file,
                    &(serde_json::to_string_pretty(&wanted).unwrap() + "\n"),
                )
                .unwrap();
            }
            assert_eq!(
                read_file(&file).unwrap(),
                wanted,
                "PELTA_WRITE_PLUGIN=1 cargo test the_plugin_has writes them anew"
            );
        }
    }

    #[test]
    fn the_plugin_says_one_version_everywhere() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugin");
        let version = |agent: &str| {
            let file = folder.join(format!(".{agent}-plugin/plugin.json"));
            read_file(&file).unwrap()["version"].clone()
        };
        assert_eq!(version("claude"), version("codex"));
        if let Ok(release) = std::fs::read_to_string(folder.join("skills/pelta/release.txt")) {
            let tag = format!("v{}", version("claude").as_str().unwrap());
            assert_eq!(release.lines().next(), Some(tag.as_str()));
        }
    }

    /// `main` may hold hooks that call what no release knows yet.
    #[test]
    fn the_plugin_is_installed_from_one_commit_and_not_from_main() {
        let file =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.claude-plugin/marketplace.json");
        let source = &read_file(&file).unwrap()["plugins"][0]["source"];
        assert_eq!(source["sha"].as_str().map(str::len), Some(40), "{source}");
    }

    fn moment(event: &str, input: &Value) -> Option<String> {
        read(event, input).map(|event| format!("{:?}", event.moment))
    }

    #[test]
    fn what_a_hook_is_handed_is_read_as_one_moment() {
        let with = |tool: &str, input: Value| json!({"session_id": "s1", "cwd": "/w", "tool_name": tool, "tool_input": input});
        let edit = with(
            "Edit",
            json!({"file_path": "/w/a.rs", "old_string": "x", "new_string": "y"}),
        );
        let patch = "*** Begin Patch\n*** Update File: src/a.rs\n*** Move to: src/b.rs\n@@\n-x\n+*** y: z\n*** Add File: c.md\n+hi\n*** End Patch";
        let patch = with("apply_patch", json!({"command": patch}));
        let command = with("Bash", json!({"command": "ls"}));
        assert_eq!(
            moment("PreToolUse", &command).unwrap(),
            "Command { line: \"ls\", can_ask: false }"
        );
        assert_eq!(
            moment("PreToolUse", &edit).unwrap(),
            "Editing { files: [\"/w/a.rs\"], text: \"y\" }"
        );
        assert!(moment("PreToolUse", &patch).unwrap().starts_with(
            "Editing { files: [\"src/a.rs\", \"src/b.rs\", \"c.md\"], text: \"*** Begin"
        ));
        assert_eq!(moment("PostToolUse", &edit).unwrap(), "Stepped");
        assert_eq!(moment("SubagentStart", &command), None);
    }

    #[test]
    fn what_a_command_printed_is_found_wherever_the_agent_puts_it() {
        let ran = |more: Value| {
            let mut input =
                json!({"session_id": "s1", "tool_name": "Bash", "tool_input": {"command": "make"}});
            input
                .as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            input
        };
        for (event, more, expected) in [
            (
                "PostToolUse",
                json!({"tool_response": {"stdout": "a", "stderr": "b"}, "duration_ms": 2000}),
                "failed: false, output: \"a\\nb\"",
            ),
            (
                "PostToolUse",
                json!({"tool_response": "a"}),
                "failed: false, output: \"a\"",
            ),
            (
                "PostToolUseFailure",
                json!({"error": "Exit code 1\nb"}),
                "failed: true, output: \"Exit code 1\\nb\"",
            ),
        ] {
            let expected = format!("Ran {{ line: \"make\", {expected}, took: 2s }}");
            assert_eq!(moment(event, &ran(more)).unwrap(), expected);
        }
    }

    #[test]
    fn an_agent_that_only_listens_is_not_sent_a_decision() {
        assert_eq!(say("PreToolUse", Reply::Let, Can::OnlyTell), None);
        assert_eq!(
            say("PreToolUse", Reply::Let, Can::DecideOnCommands).unwrap(),
            json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "allow"}})
        );
        let told = |person| {
            let reply = Reply::Tell { agent: "a", person };
            say("PostToolUse", reply, Can::OnlyTell).unwrap()
        };
        let mut expected = json!({"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": "a"}});
        assert_eq!(told(""), expected);
        expected["systemMessage"] = json!("p");
        assert_eq!(told("p"), expected);
    }
}
