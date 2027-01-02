use super::json_hooks::{self, Can, Hooks, EVERY_AGENT, TOLD_OF_FAILURES, WOKEN};
use crate::core::agent::{Agent, Event, Moment, Reply};
use crate::core::person::Tongue;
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
    fn say(&self, event: &str, reply: Reply) -> Option<Value> {
        json_hooks::say(event, reply, Can::DecideOnCommands)
    }
}
