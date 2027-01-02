use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// An agent runs `pelta hook <id> <event>` at its own events and waits for it, and
/// `pelta tend <id> <event>` beside them.
pub trait Agent: Sync {
    fn name(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn id(&self) -> &'static str;
    fn signs_as(&self) -> Option<&'static str>;
    /// Of work done elsewhere only this and the next are known: how the names of its branches begin.
    fn begins_branches_with(&self) -> Option<&'static str> {
        None
    }
    fn signs_pulls_with(&self) -> Option<&'static str> {
        None
    }
    fn names_its_session(&self) -> &'static str;
    fn file(&self) -> Option<PathBuf>;
    fn folder(&self) -> Option<PathBuf> {
        self.file()?.parent().map(Path::to_path_buf)
    }
    fn has_the_plugin(&self) -> bool {
        false
    }
    /// Whether words handed to it when its person sends something reach it. If not, what came in
    /// meanwhile is told at the first tool it uses.
    fn hears_at_a_prompt(&self) -> bool {
        true
    }
    /// Whether this computer was lent to one session and goes with it, and what is kept here too.
    fn is_on_a_passing_computer(&self) -> bool {
        false
    }
    /// Starts it for the one question it is sent on its input, with its cheapest model, no tools and
    /// nothing of this left among its conversations.
    fn answers(&self) -> Option<Command> {
        None
    }
    fn can_be_woken(&self) -> bool {
        false
    }
    /// Whether the commands it runs may be kept from writing where Pelta does. Its hooks are not.
    fn shuts_its_commands_in(&self) -> bool {
        true
    }
    fn connect(&self, file: &Path, exe: &str) -> Result<(), String>;
    fn disconnect(&self, file: &Path) -> Result<(), String>;
    fn is_connected(&self, file: &Path) -> bool;
    fn is_current(&self, file: &Path) -> bool;
    fn connected(&self) -> &'static str {
        "connected from its next session"
    }
    fn comes_with(&self, model: &str) -> bool;
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>>;
    /// What a line of the file in which it keeps a conversation tells, and when that was.
    fn heard(&self, _line: &str) -> Option<(i64, Heard)> {
        None
    }
    fn say(&self, event: &str, reply: Reply) -> Option<Value>;
}

pub struct Event<'a> {
    pub session: &'a str,
    pub cwd: &'a str,
    pub model: Option<String>,
    pub conversation: &'a str,
    pub moment: Moment<'a>,
}

#[derive(Debug, PartialEq)]
pub enum Heard {
    Asked(String),
    Ended(String),
}

#[derive(Debug, PartialEq)]
pub enum Moment<'a> {
    Started,
    /// Its conversation was put into fewer words, and what it was told may be gone.
    Compacted,
    Prompted(&'a str),
    Command {
        line: &'a str,
        can_ask: bool,
    },
    Editing {
        files: Vec<&'a str>,
        text: &'a str,
    },
    Reading(&'a str),
    Ran {
        line: &'a str,
        failed: bool,
        output: String,
        took: Duration,
    },
    Ended(&'a str),
    Stepped,
}

#[derive(Debug, PartialEq)]
pub enum Reply<'a> {
    Tell { agent: &'a str, person: &'a str },
    Let,
    Ask(&'a str),
}

pub fn all() -> &'static [&'static dyn Agent] {
    crate::agents::ALL
}

pub fn named(name: &str) -> Option<&'static dyn Agent> {
    all().iter().copied().find(|agent| agent.name() == name)
}

pub fn hooked(id: &str) -> Option<&'static dyn Agent> {
    all().iter().copied().find(|agent| agent.id() == id)
}

pub fn is_on_a_passing_computer() -> bool {
    running_this().any(|(agent, _)| agent.is_on_a_passing_computer())
}

pub fn title(name: &str) -> &str {
    match name {
        "" => "an agent",
        name => named(name).map_or(name, |agent| agent.title()),
    }
}

/// An agent that another one started finds the name of that one's session in its environment too.
pub fn running_this() -> impl Iterator<Item = (&'static dyn Agent, String)> {
    all().iter().filter_map(|agent| {
        let session = std::env::var(agent.names_its_session()).ok()?;
        (!session.is_empty()).then_some((*agent, session))
    })
}
