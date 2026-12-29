//! Connecting an agent: adds Pelta's hooks to the agent's own settings file and touches nothing else in it.

use crate::run;
use rusqlite::Connection;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// (event, matcher). PreToolUse is limited to the shell tool; the others have no matcher.
const CLAUDE_CODE_EVENTS: &[(&str, Option<&str>)] = &[
    ("SessionStart", None),
    ("PreToolUse", Some("Bash")),
    ("PostToolUse", None),
    ("Stop", None),
];

/// What a person agrees to by running `pelta init`: an agent asked by another may run commands, not edit files.
const CLAUDE_WHEN_ASKED: &[&str] = &["claude", "-p", "{prompt}", "--allowedTools", "Bash"];

pub fn init(db: &Connection, file: Option<&str>, remove: bool) -> Result<String, String> {
    let path = match file {
        Some(file) => PathBuf::from(file),
        None => {
            let dir = claude_config_dir()
                .ok_or("cannot find your home folder\nnext: pelta init --file <settings.json>")?;
            // Without its folder Claude Code is not on this computer, and Pelta does not leave one behind.
            if !dir.is_dir() {
                return Ok(format!(
                    "Claude Code: not found on this computer ({} is missing), so nothing was changed\n{}",
                    dir.display(),
                    what_to_try(db)
                ));
            }
            dir.join("settings.json")
        }
    };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut settings = read(&path)?;
    let root = settings.as_object_mut().ok_or_else(|| {
        format!(
            "{} is not a JSON object\nnext: fix the file, then run this again",
            path.display()
        )
    })?;
    edit(root, &exe.to_string_lossy(), remove);
    write(&path, &settings)?;
    if remove {
        return Ok(format!("removed Pelta's hooks from {}", path.display()));
    }
    let mut lines = vec![format!(
        "Claude Code: connected from its next session ({})",
        path.display()
    )];
    if !run::is_customised(db, "claude") {
        let argv: Vec<String> = CLAUDE_WHEN_ASKED
            .iter()
            .map(|part| part.to_string())
            .collect();
        run::set(db, "claude", &argv)?;
        lines.push("claude: when another agent asks it, it may run commands on its own, but not edit files".to_string());
    }
    lines.push(what_to_try(db));
    Ok(lines.join("\n"))
}

fn what_to_try(db: &Connection) -> String {
    format!(
        "agents you can ask:\n{}\ntry: tell your agent to have another agent run the tests with `pelta ask`",
        run::list(db)
    )
}

/// An app that starts Claude Code for you may give it its own config folder.
fn claude_config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|dir| !dir.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| PathBuf::from(home).join(".claude"))
}

fn read(path: &Path) -> Result<Value, String> {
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
fn write(path: &Path, settings: &Value) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())? + "\n";
    let temp = path.with_extension("json.pelta-tmp");
    std::fs::write(&temp, text).map_err(|e| format!("cannot write {}: {e}", temp.display()))?;
    std::fs::rename(&temp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn is_ours(group: &Value) -> bool {
    group
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|hooks| {
            hooks.iter().any(|hook| {
                hook.get("command")
                    .and_then(Value::as_str)
                    .is_some_and(|command| {
                        command.contains(" hook claude-code ") && command.contains("pelta")
                    })
            })
        })
}

fn edit(root: &mut Map<String, Value>, exe: &str, remove: bool) {
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let Some(hooks) = hooks.as_object_mut() else {
        return;
    };
    for (event, matcher) in CLAUDE_CODE_EVENTS {
        let groups = hooks.entry(*event).or_insert_with(|| json!([]));
        let Some(groups) = groups.as_array_mut() else {
            continue;
        };
        groups.retain(|group| !is_ours(group));
        if !remove {
            let mut group = Map::new();
            if let Some(matcher) = matcher {
                group.insert("matcher".into(), json!(matcher));
            }
            group.insert(
                "hooks".into(),
                json!([{"type": "command", "command": format!("\"{exe}\" hook claude-code {event}")}]),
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
        edit(root, "/bin/pelta", false);
        edit(root, "/bin/pelta", false);
        assert_eq!(root["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(root["hooks"]["PreToolUse"][0]["matcher"], "Bash");
        assert_eq!(
            root["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
            "\"/bin/pelta\" hook claude-code PreToolUse"
        );
        edit(root, "/bin/pelta", true);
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
        edit(root, "/bin/pelta", false);
        edit(root, "/bin/pelta", true);
        assert_eq!(settings, json!({"model": "x"}));
    }
}
