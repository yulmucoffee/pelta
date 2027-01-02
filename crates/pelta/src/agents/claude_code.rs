use super::json_hooks::{self, Can, Hooks, EVERY_AGENT, TOLD_OF_FAILURES, WOKEN};
use crate::core::agent::{Agent, Event, Heard, Moment, Reply};
use crate::core::person::Tongue;
use crate::core::text::time;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct ClaudeCode;

/// One that an agent starts through its shell inherits what the environment says of that agent, so
/// only its own command line tells.
fn was_started_to_stay() -> bool {
    let Ok(process) = std::env::var("CLAUDE_PID") else {
        return false;
    };
    let line = Command::new("ps")
        .args(["-o", "args=", "-p", &process])
        .output();
    line.is_ok_and(|line| {
        let line = String::from_utf8_lossy(&line.stdout);
        let mut words = line.split_whitespace();
        !line.is_empty() && !words.any(|word| word == "-p" || word == "--print")
    })
}

/// Its hooks are not told the model, but each answer in its transcript is signed with one. An answer
/// that no model gave, such as an error, is signed `<synthetic>`.
fn model_of(line: &Value) -> Option<&str> {
    let model = line.pointer("/message/model")?.as_str()?;
    let is_its_own = line["type"] == "assistant" && line["isSidechain"] != true;
    (is_its_own && !model.starts_with('<')).then_some(model)
}

/// In the conversation that installed Pelta, no hook heard what the person asked for.
fn prompt_of(line: &Value) -> Option<&str> {
    line.get("lastPrompt")?.as_str()
}

/// What its person answered where it asked something or showed a plan.
fn chosen(given: &Value) -> Option<String> {
    if let Some(answers) = given["answers"].as_object() {
        let each = answers.iter();
        let each = each.map(|(asked, answer)| format!("{asked} → {}", json_hooks::words(answer)));
        return Some(each.collect::<Vec<_>>().join("; "));
    }
    let plan = given["filePath"].as_str()?;
    (given["isAgent"] == false).then(|| format!("yes to the plan in {plan}"))
}

const HOOKS: Hooks = Hooks {
    id: "claude-code",
    entries: &[EVERY_AGENT, TOLD_OF_FAILURES, WOKEN],
};

impl Agent for ClaudeCode {
    fn name(&self) -> &'static str {
        "claude"
    }
    fn title(&self) -> &'static str {
        "Claude Code"
    }
    fn id(&self) -> &'static str {
        HOOKS.id
    }
    fn signs_as(&self) -> Option<&'static str> {
        Some("noreply@anthropic.com")
    }
    fn begins_branches_with(&self) -> Option<&'static str> {
        Some("claude/")
    }
    fn signs_pulls_with(&self) -> Option<&'static str> {
        Some("[Claude Code](https://claude.")
    }
    fn names_its_session(&self) -> &'static str {
        "CLAUDE_CODE_SESSION_ID"
    }
    /// An app that starts Claude Code for you may give it its own config folder.
    fn file(&self) -> Option<PathBuf> {
        super::folder("CLAUDE_CONFIG_DIR", ".claude").map(|dir| dir.join("settings.json"))
    }
    fn has_the_plugin(&self) -> bool {
        super::is_run_by_the_plugin()
            || self
                .file()
                .is_some_and(|file| json_hooks::has_the_plugin(&file))
    }
    fn is_on_a_passing_computer(&self) -> bool {
        std::env::var_os("CLAUDE_CODE_REMOTE")
            .is_some_and(|is_in_the_cloud| is_in_the_cloud == "true")
    }
    fn shuts_its_commands_in(&self) -> bool {
        false
    }
    fn answers(&self) -> Option<Command> {
        let mut command = Command::new("claude");
        command
            .args(["-p", "--model", "sonnet", "--effort", "low", "--tools", ""])
            .args(["--safe-mode", "--no-session-persistence"])
            .args(["--system-prompt", "You sort lists."]);
        Some(command)
    }
    /// One that was started for a single answer would not end while something waits beside it.
    fn can_be_woken(&self) -> bool {
        let is_for_a_program = std::env::var("CLAUDE_CODE_ENTRYPOINT")
            .is_ok_and(|entrypoint| entrypoint.starts_with("sdk-"));
        !is_for_a_program && was_started_to_stay()
    }
    fn connect(&self, file: &Path, exe: &str) -> Result<(), String> {
        HOOKS.connect(file, exe)
    }
    fn disconnect(&self, file: &Path) -> Result<(), String> {
        HOOKS.disconnect(file)
    }
    fn is_connected(&self, file: &Path) -> bool {
        HOOKS.is_connected(file)
    }
    fn is_current(&self, file: &Path) -> bool {
        HOOKS.is_current(file)
    }
    fn connected(&self) -> &'static str {
        "connected, in conversations that are open too"
    }
    fn comes_with(&self, model: &str) -> bool {
        model.contains("claude")
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>> {
        if super::grok::is_running_this_hook() || super::is_heard_already(self) {
            return None;
        }
        let event = json_hooks::read(event, input)?;
        let model = json_hooks::last_in_transcript(input, model_of);
        if matches!(event.moment, Moment::Command { line, .. } if line.contains("pelta"))
            && !Tongue::is_known()
        {
            let said = json_hooks::last_in_transcript(input, prompt_of);
            Tongue::hear(&said.unwrap_or_default());
        }
        Some(Event { model, ..event })
    }
    fn heard(&self, line: &str) -> Option<(i64, Heard)> {
        // What its tools gave back stands there as said by the person too.
        let marks: &[&str] = match line.contains("\"toolUseResult\"") {
            true => &["\"answers\":{", "\"plan\":"],
            false => &[
                "\"type\":\"user\"",
                "\"queued_command\"",
                "\"isApiErrorMessage\":true",
            ],
        };
        let line = json_hooks::marked(line, marks)?;
        let at = time(&line["timestamp"])?;
        if let Some(given) = line.get("toolUseResult") {
            return Some((at, Heard::Asked(chosen(given)?)));
        }
        let is_added = ["isMeta", "isSidechain", "isCompactSummary"]
            .iter()
            .any(|mark| line[mark] == true);
        let (sent, words) = match line["type"].as_str()? {
            _ if is_added => return None,
            "user" => (&line, &line["message"]["content"]),
            // Typed while it worked.
            "attachment" => (&line["attachment"], &line["attachment"]["prompt"]),
            "assistant" if line["isApiErrorMessage"] == true => {
                let words = json_hooks::words(&line["message"]["content"]);
                return Some((at, Heard::Ended(words)));
            }
            _ => return None,
        };
        let words = json_hooks::words(words);
        if words.starts_with("[Request interrupted by user") {
            return Some((at, Heard::Ended(String::new())));
        }
        let is_typed = match sent.pointer("/origin/kind") {
            Some(kind) => kind == "human",
            // What was not typed is in a tag: `/model` and the like, and what a shell printed.
            None => !words.starts_with('<'),
        };
        is_typed.then_some((at, Heard::Asked(words)))
    }
    fn say(&self, event: &str, reply: Reply) -> Option<Value> {
        json_hooks::say(event, reply, Can::DecideOnCommands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_a_person_said_is_told_from_all_else_that_stands_as_theirs() {
        let typed = json!({"kind": "human"});
        let asked = |words: &str| Some(Heard::Asked(words.to_string()));
        let as_user = |words: &str| json!({"type": "user", "message": {"content": words}});
        for (line, heard) in [
            (as_user("Round refunds"), asked("Round refunds")),
            (
                json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": "And test it", "origin": typed}}),
                asked("And test it"),
            ),
            (
                json!({"type": "user", "origin": typed, "message": {"content": "<command-name>/fix</command-name> refunds"}}),
                asked("<command-name>/fix</command-name> refunds"),
            ),
            (
                json!({"type": "user", "toolUseResult": {"answers": {"How far?": "Half", "To whom?": "All"}}}),
                asked("How far? → Half; To whom? → All"),
            ),
            (
                json!({"type": "user", "toolUseResult": {"plan": "1. Round", "isAgent": false, "filePath": "/home/kim/.claude/plans/x.md"}}),
                asked("yes to the plan in /home/kim/.claude/plans/x.md"),
            ),
            (as_user("<command-name>/model</command-name>"), None),
            (
                json!({"type": "user", "origin": {"kind": "peer"}, "message": {"content": "From another agent"}}),
                None,
            ),
            (
                json!({"type": "user", "isMeta": true, "message": {"content": "Added"}}),
                None,
            ),
            (
                json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": "one"}]}, "toolUseResult": {"stdout": "one"}}),
                None,
            ),
        ] {
            let mut line = line;
            line["timestamp"] = json!("2027-01-02T11:04:22.639Z");
            let heard = heard.map(|heard| (1_798_887_862, heard));
            assert_eq!(ClaudeCode.heard(&line.to_string()), heard, "{line}");
        }
    }
}
