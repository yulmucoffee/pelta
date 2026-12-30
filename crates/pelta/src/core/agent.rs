//! What the core asks of an agent program. Each agent answers in one file under `agents/`.

use serde_json::Value;
use std::path::{Path, PathBuf};

/// An agent runs `pelta hook <id> <event>` at its own events, and Pelta lives in those.
pub trait Agent: Sync {
    fn name(&self) -> &'static str;
    /// What people call it.
    fn title(&self) -> &'static str;
    /// Its name in `pelta hook <id> <event>`.
    fn id(&self) -> &'static str;
    /// The email it signs commits with, as their author or beside the person's name.
    fn signs_as(&self) -> &'static str;
    /// The names under which the commands it runs may find the session that ran them.
    fn names_its_session(&self) -> &'static [&'static str];
    /// Where it keeps its hooks, or `None` when this computer has no home folder to look in.
    fn file(&self) -> Option<PathBuf>;
    fn connect(&self, file: &Path, exe: &str) -> Result<(), String>;
    fn disconnect(&self, file: &Path) -> Result<(), String>;
    fn is_connected(&self, file: &Path) -> bool;
    /// False when the hooks in its file are those of an earlier Pelta, which heard other events.
    fn is_current(&self, file: &Path) -> bool;
    /// What follows its name once it is connected, for the person who ran `pelta init`.
    fn connected(&self) -> &'static str {
        "connected from its next session"
    }
    /// Whether a plugin of Pelta's connects it already.
    fn has_the_plugin(&self) -> bool {
        false
    }
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>>;
    /// `None` where the agent has no way to be told this.
    fn say(&self, event: &str, reply: Reply) -> Option<Value>;
    /// Whether `Reply::AskPerson` reaches the person. If not, only the agent can ask them.
    fn can_ask_the_person(&self) -> bool;
    /// Lets the commands this session runs later know which session they belong to, where the agent has a way.
    fn remember(&self, _session: &str) {}
}

pub struct Event<'a> {
    pub session: &'a str,
    pub cwd: &'a str,
    pub moment: Moment<'a>,
}

#[derive(Debug, PartialEq)]
pub enum Moment<'a> {
    /// A session began. `fresh` when nothing it carries over already holds what Pelta says then.
    Started { fresh: bool },
    /// The person sent these words.
    Asked { words: &'a str },
    /// The agent is about to run this shell command.
    Command { line: &'a str },
    /// The agent is about to change these files.
    Editing { files: Vec<&'a str> },
    /// A command or a change just ended.
    Stepped { files: Vec<&'a str> },
    /// The agent ends its turn.
    Ended,
}

#[derive(Debug, PartialEq)]
pub enum Reply<'a> {
    /// Words added to what the agent reads next, and a line its person sees beside them.
    Tell {
        agent: &'a str,
        person: Option<&'a str>,
    },
    /// The command may run without asking the person, who may see a line about it.
    Let { person: Option<&'a str> },
    /// The person decides on the command, knowing this.
    AskPerson(&'a str),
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

/// The agent and the session that ran this command, when one did.
pub fn running_this() -> Option<(&'static dyn Agent, String)> {
    all().iter().find_map(|agent| {
        agent.names_its_session().iter().find_map(|name| {
            let session = std::env::var(name).ok().filter(|value| !value.is_empty())?;
            Some((*agent, session))
        })
    })
}
