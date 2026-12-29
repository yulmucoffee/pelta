//! The hooks Claude Code and Codex both have: the same events, written in a JSON file under a
//! `hooks` key, each receiving and answering in JSON with the same field names.

use crate::core::agent::{Event, Moment, Reply};
use serde_json::{json, Map, Value};
use std::path::Path;

/// (event, matcher). The one before a tool is limited to the shell tool; the others have no matcher.
const EVENTS: &[(&str, Option<&str>)] = &[
    ("SessionStart", None),
    ("PreToolUse", Some("Bash")),
    ("PostToolUse", None),
    ("Stop", None),
];

pub const BEFORE_A_COMMAND: &str = "PreToolUse";

pub fn connect(file: &Path, id: &str, exe: &str) -> Result<(), String> {
    change(file, id, Some(exe))
}

pub fn disconnect(file: &Path, id: &str) -> Result<(), String> {
    change(file, id, None)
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
    let moment = match event {
        "SessionStart" => Moment::Started {
            // A resumed session already carries what it was told when it started.
            fresh: matches!(
                input.get("source").and_then(Value::as_str),
                Some("startup" | "clear" | "compact")
            ),
        },
        "PreToolUse" => Moment::Command(
            input
                .pointer("/tool_input/command")
                .and_then(Value::as_str)
                .unwrap_or(""),
        ),
        "PostToolUse" | "UserPromptSubmit" => Moment::Step,
        "Stop" => Moment::Ending,
        _ => return None,
    };
    Some(Event {
        session: input.get("session_id").and_then(Value::as_str)?,
        cwd: input.get("cwd").and_then(Value::as_str).unwrap_or(""),
        moment,
    })
}

/// `person` is how this agent leaves a command to its person: the decision it understands, and the reason shown with it.
pub fn say(event: &str, reply: Reply, person: (&str, &str)) -> Value {
    match reply {
        Reply::Tell(text) => json!({"hookSpecificOutput": {
            "hookEventName": event,
            "additionalContext": text
        }}),
        Reply::PersonDecides => json!({"hookSpecificOutput": {
            "hookEventName": event,
            "permissionDecision": person.0,
            "permissionDecisionReason": person.1
        }}),
        Reply::KeepGoing(text) => json!({"decision": "block", "reason": text}),
    }
}

fn change(file: &Path, id: &str, exe: Option<&str>) -> Result<(), String> {
    let mut settings = read_file(file)?;
    let root = settings.as_object_mut().ok_or_else(|| {
        format!(
            "{} is not a JSON object\nnext: fix the file, then run this again",
            file.display()
        )
    })?;
    edit(root, id, exe);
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
    std::fs::write(&temp, text).map_err(|e| format!("cannot write {}: {e}", temp.display()))?;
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

/// Takes Pelta's hooks out, and with `exe` puts the current ones in. Everything else stays as it was.
fn edit(root: &mut Map<String, Value>, id: &str, exe: Option<&str>) {
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let Some(hooks) = hooks.as_object_mut() else {
        return;
    };
    for (event, matcher) in EVENTS {
        let groups = hooks.entry(*event).or_insert_with(|| json!([]));
        let Some(groups) = groups.as_array_mut() else {
            continue;
        };
        groups.retain(|group| !is_ours(group, id));
        if let Some(exe) = exe {
            let mut group = Map::new();
            if let Some(matcher) = matcher {
                group.insert("matcher".into(), json!(matcher));
            }
            group.insert(
                "hooks".into(),
                json!([{"type": "command", "command": format!("\"{exe}\" hook {id} {event}")}]),
            );
            groups.push(Value::Object(group));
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
        edit(root, "claude-code", Some("/bin/pelta"));
        edit(root, "claude-code", Some("/bin/pelta"));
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
    fn leaves_no_empty_hooks_behind() {
        let mut settings = json!({"model": "x"});
        let root = settings.as_object_mut().unwrap();
        edit(root, "codex", Some("/bin/pelta"));
        edit(root, "codex", None);
        assert_eq!(settings, json!({"model": "x"}));
    }

    #[test]
    fn one_agent_never_touches_the_hooks_of_another() {
        let mut settings = json!({});
        let root = settings.as_object_mut().unwrap();
        edit(root, "claude-code", Some("/bin/pelta"));
        edit(root, "codex", Some("/bin/pelta"));
        edit(root, "codex", None);
        assert_eq!(root["hooks"]["Stop"].as_array().unwrap().len(), 1);
    }
}
