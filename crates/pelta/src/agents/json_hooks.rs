//! The hooks Claude Code and Codex both have: the same events, written in a JSON file under a
//! `hooks` key, each receiving and answering in JSON with the same field names.

use crate::core::agent::{Event, Moment, Reply};
use serde_json::{json, Map, Value};
use std::path::Path;

type Events = &'static [(&'static str, Option<&'static str>)];

/// (event, matcher). Those around a tool are limited to the shell tool, except the one after a
/// tool that worked: an answer that arrived is handed over after any of them.
const FROM_THE_START: Events = &[
    ("SessionStart", None),
    ("PreToolUse", Some("Bash")),
    ("PostToolUse", None),
    ("Stop", None),
];
const ADDED_SINCE: Events = &[
    ("PostToolUseFailure", Some("Bash")),
    ("SubagentStart", None),
    ("SubagentStop", None),
];

/// Which of an agent's events Pelta's hooks are put on.
#[derive(Clone, Copy)]
pub enum Hears {
    /// A session, the commands it runs and the end of its turns.
    Sessions,
    /// Those, the commands that fail, and its subagents.
    All,
}

impl Hears {
    fn events(self) -> impl Iterator<Item = &'static (&'static str, Option<&'static str>)> {
        let added_since = match self {
            Hears::Sessions => &[],
            Hears::All => ADDED_SINCE,
        };
        FROM_THE_START.iter().chain(added_since)
    }
}

pub const BEFORE_A_COMMAND: &str = "PreToolUse";

pub fn connect(file: &Path, id: &str, exe: &str, hears: Hears) -> Result<(), String> {
    change(file, id, Some((exe, hears)))
}

pub fn disconnect(file: &Path, id: &str) -> Result<(), String> {
    change(file, id, None)
}

/// True when each of these events has Pelta's hook in the file.
pub fn hears(file: &Path, id: &str, hears: Hears) -> bool {
    read_file(file).is_ok_and(|settings| {
        hears.events().all(|(event, _)| {
            settings
                .pointer(&format!("/hooks/{event}"))
                .and_then(Value::as_array)
                .is_some_and(|groups| groups.iter().any(|group| is_ours(group, id)))
        })
    })
}

pub fn is_connected(file: &Path, id: &str) -> bool {
    read_file(file).is_ok_and(|settings| {
        settings
            .get("hooks")
            .and_then(Value::as_object)
            .is_some_and(|hooks| {
                hooks
                    .values()
                    .filter_map(Value::as_array)
                    .flatten()
                    .any(|group| is_ours(group, id))
            })
    })
}

pub fn read<'a>(event: &str, input: &'a Value) -> Option<Event<'a>> {
    let text = |name: &str| input.get(name).and_then(Value::as_str);
    let moment = match event {
        "SessionStart" => Moment::Started {
            // A resumed session already carries what it was told when it started.
            fresh: matches!(
                input.get("source").and_then(Value::as_str),
                Some("startup" | "clear" | "compact")
            ),
        },
        "PreToolUse" => Moment::Command {
            line: input
                .pointer("/tool_input/command")
                .and_then(Value::as_str)
                .unwrap_or(""),
            call: text("tool_use_id"),
        },
        "PostToolUse" | "PostToolUseFailure" => Moment::Step {
            // A command left running in the background comes back at once. What it started has not ended.
            returned: text("tool_use_id").filter(|_| !went_on_in_the_background(input)),
        },
        "UserPromptSubmit" => Moment::Step { returned: None },
        "Stop" => Moment::Ending,
        "SubagentStart" => Moment::SubagentStarted {
            id: text("agent_id")?,
            kind: text("agent_type").unwrap_or(""),
        },
        "SubagentStop" => Moment::SubagentEnded {
            id: text("agent_id")?,
            record: text("agent_transcript_path"),
        },
        _ => return None,
    };
    Some(Event {
        session: text("session_id")?,
        cwd: text("cwd").unwrap_or(""),
        within: text("agent_id"),
        record: text("transcript_path"),
        moment,
    })
}

fn went_on_in_the_background(input: &Value) -> bool {
    input.pointer("/tool_input/run_in_background") == Some(&Value::Bool(true))
        || input.pointer("/tool_response/backgroundTaskId").is_some()
}

/// How an agent leaves a command to its person.
pub enum Person {
    /// It shows the person the command and what a yes gives, and runs the command only on their yes.
    Asked,
    /// It cannot ask from a hook: the command is refused with these words.
    Told(&'static str),
}

pub fn say(event: &str, input: &Value, reply: Reply, person: Person) -> Value {
    let decision = |decision: &str, reason: &str| {
        json!({"hookSpecificOutput": {
            "hookEventName": event,
            "permissionDecision": decision,
            "permissionDecisionReason": reason
        }})
    };
    match reply {
        Reply::Tell(text) => json!({"hookSpecificOutput": {
            "hookEventName": event,
            "additionalContext": text
        }}),
        Reply::PersonDecides { command, why } => match person {
            Person::Asked => {
                let mut said = decision("ask", why);
                let mut tool_input = input
                    .get("tool_input")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                tool_input["command"] = json!(command);
                said["hookSpecificOutput"]["updatedInput"] = tool_input;
                said
            }
            Person::Told(reason) => decision("deny", reason),
        },
        Reply::Refuse(reason) => decision("deny", reason),
        Reply::KeepGoing(text) => json!({"decision": "block", "reason": text}),
    }
}

fn change(file: &Path, id: &str, with: Option<(&str, Hears)>) -> Result<(), String> {
    let exe = with.map(|(exe, _)| exe);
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
    edit(root, id, with);
    write_file(file, &settings)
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
fn write_file(path: &Path, settings: &Value) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())? + "\n";
    let temp = path.with_extension("json.pelta-tmp");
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

fn is_ours(group: &Value, id: &str) -> bool {
    let marker = format!(" hook {id} ");
    group
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|hooks| {
            hooks.iter().any(|hook| {
                hook.get("command")
                    .and_then(Value::as_str)
                    .is_some_and(|command| command.contains(&marker) && command.contains("pelta"))
            })
        })
}

/// Takes Pelta's hooks out, and with a program and its events puts today's in. Everything else stays as it was.
fn edit(root: &mut Map<String, Value>, id: &str, with: Option<(&str, Hears)>) {
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let Some(hooks) = hooks.as_object_mut() else {
        return;
    };
    for groups in hooks.values_mut().filter_map(Value::as_array_mut) {
        groups.retain(|group| !is_ours(group, id));
    }
    if let Some((exe, hears)) = with {
        for (event, matcher) in hears.events() {
            let mut group = Map::new();
            if let Some(matcher) = matcher {
                group.insert("matcher".into(), json!(matcher));
            }
            group.insert(
                "hooks".into(),
                json!([{"type": "command", "command": format!("\"{exe}\" hook {id} {event}")}]),
            );
            if let Some(groups) = hooks
                .entry(*event)
                .or_insert_with(|| json!([]))
                .as_array_mut()
            {
                groups.push(Value::Object(group));
            }
        }
    }
    hooks.retain(|_, groups| groups.as_array().is_none_or(|groups| !groups.is_empty()));
    if hooks.is_empty() {
        root.remove("hooks");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_once_and_removes_only_its_own() {
        let mut settings = json!({
            "model": "x",
            "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "other-tool stop"}]}]}
        });
        let root = settings.as_object_mut().unwrap();
        edit(root, "claude-code", Some(("/bin/pelta", Hears::Sessions)));
        edit(root, "claude-code", Some(("/bin/pelta", Hears::Sessions)));
        assert_eq!(root["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(root["hooks"]["PreToolUse"][0]["matcher"], "Bash");
        assert_eq!(
            root["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
            "\"/bin/pelta\" hook claude-code PreToolUse"
        );
        edit(root, "claude-code", None);
        assert_eq!(
            settings,
            json!({
                "model": "x",
                "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "other-tool stop"}]}]}
            })
        );
    }

    #[test]
    fn hooks_from_an_earlier_pelta_are_told_from_todays() {
        let file = std::env::temp_dir().join(format!("hears-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        connect(&file, "claude-code", "/bin/pelta", Hears::Sessions).unwrap();
        assert!(hears(&file, "claude-code", Hears::Sessions));
        assert!(!hears(&file, "claude-code", Hears::All));
        connect(&file, "claude-code", "/bin/pelta", Hears::All).unwrap();
        assert!(hears(&file, "claude-code", Hears::All));
        disconnect(&file, "claude-code").unwrap();
        let left = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_file(&file);
        assert_eq!(left, "{}\n");
    }

    #[test]
    fn what_a_hook_is_handed_is_read_as_one_moment() {
        let input = json!({
            "session_id": "s1", "cwd": "/w", "transcript_path": "/t/s1.jsonl",
            "agent_id": "a7", "agent_type": "Explore", "agent_transcript_path": "/t/a7.jsonl",
            "tool_use_id": "call-1", "tool_input": {"command": "codex exec hi"}
        });
        let at = read("PreToolUse", &input).unwrap();
        assert_eq!((at.within, at.record), (Some("a7"), Some("/t/s1.jsonl")));
        assert!(matches!(
            at.moment,
            Moment::Command {
                line: "codex exec hi",
                call: Some("call-1")
            }
        ));
        assert!(matches!(
            read("PostToolUse", &input).unwrap().moment,
            Moment::Step {
                returned: Some("call-1")
            }
        ));
        assert!(matches!(
            read("SubagentStart", &input).unwrap().moment,
            Moment::SubagentStarted {
                id: "a7",
                kind: "Explore"
            }
        ));
        assert!(matches!(
            read("SubagentStop", &input).unwrap().moment,
            Moment::SubagentEnded {
                id: "a7",
                record: Some("/t/a7.jsonl")
            }
        ));
        let mut left_running = input.clone();
        left_running["tool_input"]["run_in_background"] = json!(true);
        assert!(matches!(
            read("PostToolUse", &left_running).unwrap().moment,
            Moment::Step { returned: None }
        ));
    }

    #[test]
    fn leaves_no_empty_hooks_behind() {
        let mut settings = json!({"model": "x"});
        let root = settings.as_object_mut().unwrap();
        edit(root, "codex", Some(("/bin/pelta", Hears::Sessions)));
        edit(root, "codex", None);
        assert_eq!(settings, json!({"model": "x"}));
    }

    #[test]
    fn one_agent_never_touches_the_hooks_of_another() {
        let mut settings = json!({});
        let root = settings.as_object_mut().unwrap();
        edit(root, "claude-code", Some(("/bin/pelta", Hears::Sessions)));
        edit(root, "codex", Some(("/bin/pelta", Hears::Sessions)));
        edit(root, "codex", None);
        assert_eq!(root["hooks"]["Stop"].as_array().unwrap().len(), 1);
    }
}
