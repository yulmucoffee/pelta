//! The hooks Claude Code and Codex both have: the same events, written in a JSON file under a
//! `hooks` key, each receiving and answering in JSON with the same field names.

use crate::core::agent::{Event, Moment, Reply};
use serde_json::{json, Map, Value};
use std::path::Path;

/// The tools that change files, and the shell. Claude Code and Codex both match these names, though
/// Codex then calls the tool that ran `apply_patch`.
const CHANGES_FILES: &str = "Bash|Edit|Write|NotebookEdit";

/// (event, matcher)
const EVENTS: &[(&str, Option<&str>)] = &[
    ("SessionStart", None),
    ("UserPromptSubmit", None),
    ("PreToolUse", Some(CHANGES_FILES)),
    ("PostToolUse", Some(CHANGES_FILES)),
    ("Stop", None),
];

pub fn connect(file: &Path, id: &str, exe: &str) -> Result<(), String> {
    change(file, id, Some(exe))
}

pub fn disconnect(file: &Path, id: &str) -> Result<(), String> {
    change(file, id, None)
}

/// Pelta's own entries in a settings file, as (event, matcher).
fn ours<'a>(settings: &'a Value, id: &'a str) -> impl Iterator<Item = (&'a str, Option<&'a str>)> {
    settings
        .get("hooks")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(event, groups)| Some((event, groups.as_array()?)))
        .flat_map(|(event, groups)| groups.iter().map(move |group| (event, group)))
        .filter(move |(_, group)| is_ours(group, id))
        .map(|(event, group)| (event.as_str(), group.get("matcher").and_then(Value::as_str)))
}

pub fn is_connected(file: &Path, id: &str) -> bool {
    read_file(file).is_ok_and(|settings| ours(&settings, id).next().is_some())
}

/// True when the file holds exactly the entries `connect` would write.
pub fn is_current(file: &Path, id: &str) -> bool {
    read_file(file).is_ok_and(|settings| {
        let mut found: Vec<_> = ours(&settings, id).collect();
        let mut wanted = EVENTS.to_vec();
        found.sort_unstable();
        wanted.sort_unstable();
        found == wanted
    })
}

/// The plugin counts whichever marketplace it came from.
pub fn has_the_plugin(file: &Path) -> bool {
    read_file(file).is_ok_and(|settings| {
        settings["enabledPlugins"]
            .as_object()
            .is_some_and(|plugins| {
                plugins
                    .iter()
                    .any(|(name, is_on)| name.starts_with("pelta@") && is_on == true)
            })
    })
}

pub fn read<'a>(event: &str, input: &'a Value) -> Option<Event<'a>> {
    let text = |name: &str| input.get(name).and_then(Value::as_str);
    let moment = match event {
        "SessionStart" => Moment::Started {
            // A resumed session already carries what it was told when it started.
            fresh: matches!(text("source"), Some("startup" | "clear" | "compact")),
        },
        "UserPromptSubmit" => Moment::Asked {
            words: text("prompt").unwrap_or(""),
        },
        "PreToolUse" if text("tool_name") == Some("Bash") => Moment::Command {
            line: input
                .pointer("/tool_input/command")
                .and_then(Value::as_str)
                .unwrap_or(""),
        },
        "PreToolUse" => Moment::Editing {
            files: files(input),
        },
        "PostToolUse" => Moment::Stepped {
            files: files(input),
        },
        "Stop" => Moment::Ended,
        _ => return None,
    };
    Some(Event {
        session: text("session_id")?,
        cwd: text("cwd").unwrap_or(""),
        moment,
    })
}

/// The files a tool changes: one it names, or those a patch names line by line.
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

/// What an agent lets a hook do besides telling it something.
#[derive(PartialEq)]
pub enum Can {
    /// Let a command run, or put it to the person.
    DecideOnCommands,
    OnlyTell,
}

pub fn say(event: &str, reply: Reply, can: Can) -> Option<Value> {
    let decision = |decision: &str| {
        json!({"hookSpecificOutput": {
            "hookEventName": event,
            "permissionDecision": decision,
        }})
    };
    match reply {
        Reply::Tell { agent, person } => {
            let mut said = match agent {
                "" => json!({}),
                agent => json!({"hookSpecificOutput": {
                    "hookEventName": event,
                    "additionalContext": agent
                }}),
            };
            if let Some(person) = person {
                said["systemMessage"] = json!(person);
            }
            Some(said)
        }
        _ if can == Can::OnlyTell => None,
        Reply::Let { person } => {
            let mut said = decision("allow");
            if let Some(person) = person {
                said["systemMessage"] = json!(person);
            }
            Some(said)
        }
        Reply::AskPerson(why) => {
            let mut said = decision("ask");
            said["hookSpecificOutput"]["permissionDecisionReason"] = json!(why);
            Some(said)
        }
    }
}

fn change(file: &Path, id: &str, exe: Option<&str>) -> Result<(), String> {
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
    let temp = path.with_extension(format!("json.pelta-{}", std::process::id()));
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

/// Takes Pelta's hooks out, and with a program puts today's in. Everything else stays as it was.
fn edit(root: &mut Map<String, Value>, id: &str, exe: Option<&str>) {
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let Some(hooks) = hooks.as_object_mut() else {
        return;
    };
    for groups in hooks.values_mut().filter_map(Value::as_array_mut) {
        groups.retain(|group| !is_ours(group, id));
    }
    if let Some(exe) = exe {
        for (event, matcher) in EVENTS {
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
        let before = json!({
            "model": "x",
            "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "other-tool stop"}]}]}
        });
        let mut settings = before.clone();
        let root = settings.as_object_mut().unwrap();
        edit(root, "claude-code", Some("/bin/pelta"));
        edit(root, "claude-code", Some("/bin/pelta"));
        assert_eq!(root["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(
            root["hooks"]["PreToolUse"],
            json!([{
                "matcher": "Bash|Edit|Write|NotebookEdit",
                "hooks": [{"type": "command", "command": "\"/bin/pelta\" hook claude-code PreToolUse"}]
            }])
        );
        edit(root, "claude-code", None);
        assert_eq!(settings, before);
    }

    #[test]
    fn the_plugin_hears_the_same_events() {
        let plugin: Value =
            serde_json::from_str(include_str!("../../../../plugin/hooks/hooks.json")).unwrap();
        let mut ours = json!({});
        edit(ours.as_object_mut().unwrap(), "claude-code", Some("p"));
        let ours = ours.to_string().replace(
            r#"\"p\" hook claude-code"#,
            r#"\"${CLAUDE_PLUGIN_ROOT}/bin/pelta\" hook"#,
        );
        assert_eq!(plugin, serde_json::from_str::<Value>(&ours).unwrap());
    }

    #[test]
    fn the_plugin_and_the_program_are_released_together() {
        let plugin: Value = serde_json::from_str(include_str!(
            "../../../../plugin/.claude-plugin/plugin.json"
        ))
        .unwrap();
        assert_eq!(plugin["version"], env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn leaves_no_empty_hooks_behind_and_never_touches_those_of_another() {
        let mut settings = json!({"model": "x"});
        let root = settings.as_object_mut().unwrap();
        edit(root, "claude-code", Some("/bin/pelta"));
        edit(root, "codex", Some("/bin/pelta"));
        edit(root, "codex", None);
        assert_eq!(root["hooks"]["Stop"].as_array().unwrap().len(), 1);
        edit(root, "claude-code", None);
        assert_eq!(settings, json!({"model": "x"}));
    }

    #[test]
    fn what_a_hook_is_handed_is_read_as_one_moment() {
        let with = |tool: &str, input: Value| json!({"session_id": "s1", "cwd": "/w", "prompt": "hi", "tool_name": tool, "tool_input": input});
        let command = with("Bash", json!({"command": "ls"}));
        let moment = |event: &str, input| read(event, input).unwrap().moment;
        assert_eq!(
            moment("PreToolUse", &command),
            Moment::Command { line: "ls" }
        );
        assert_eq!(
            moment("PostToolUse", &command),
            Moment::Stepped { files: vec![] }
        );
        assert_eq!(
            moment("UserPromptSubmit", &command),
            Moment::Asked { words: "hi" }
        );
        let edit = with("Edit", json!({"file_path": "/w/a.rs"}));
        assert_eq!(
            moment("PreToolUse", &edit),
            Moment::Editing {
                files: vec!["/w/a.rs"]
            }
        );
        let patch = "*** Begin Patch\n*** Update File: src/a.rs\n*** Move to: src/b.rs\n@@\n-x\n+*** y: z\n*** Add File: c.md\n+hi\n*** End Patch";
        assert_eq!(
            moment(
                "PreToolUse",
                &with("apply_patch", json!({"command": patch}))
            ),
            Moment::Editing {
                files: vec!["src/a.rs", "src/b.rs", "c.md"]
            }
        );
        assert!(read("SubagentStart", &command).is_none());
    }

    #[test]
    fn an_agent_that_only_listens_is_not_sent_a_decision() {
        assert_eq!(
            say("PreToolUse", Reply::Let { person: None }, Can::OnlyTell),
            None
        );
        assert_eq!(
            say(
                "PreToolUse",
                Reply::Let { person: Some("p") },
                Can::DecideOnCommands
            )
            .unwrap(),
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "allow"
                },
                "systemMessage": "p"
            })
        );
        assert_eq!(
            say("PreToolUse", Reply::AskPerson("why"), Can::DecideOnCommands).unwrap(),
            json!({"hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "ask",
                "permissionDecisionReason": "why"
            }})
        );
        assert_eq!(
            say(
                "PostToolUse",
                Reply::Tell {
                    agent: "a",
                    person: Some("p")
                },
                Can::OnlyTell
            )
            .unwrap(),
            json!({
                "hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": "a"},
                "systemMessage": "p"
            })
        );
    }
}
