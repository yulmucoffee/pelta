//! What the core asks of an agent program. Each agent answers in one file under `agents/`.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// An agent runs `pelta hook <id> <event>` at its own events and waits for it, and
/// `pelta tend <id> <event>` beside them.
pub trait Agent: Sync {
    fn name(&self) -> &'static str;
    /// What people call it.
    fn title(&self) -> &'static str;
    /// Its name in the commands it runs.
    fn id(&self) -> &'static str;
    /// The email it signs commits with, as their author or beside the person's name.
    /// `None` for one that signs nothing.
    fn signs_as(&self) -> Option<&'static str>;
    /// Where the commands it runs find the name of the session that ran them.
    fn names_its_session(&self) -> &'static str;
    /// Where it keeps its hooks, or `None` when this computer has no home folder to look in.
    fn file(&self) -> Option<PathBuf>;
    /// Its own folder, which is there when the agent is on this computer.
    fn folder(&self) -> Option<PathBuf> {
        self.file()?.parent().map(Path::to_path_buf)
    }
    /// Whether Pelta's plugin is in it, which brings the hooks along.
    fn has_the_plugin(&self) -> bool {
        false
    }
    /// Whether words handed to it when its person sends something reach it. If not, what came in
    /// meanwhile is told at the first tool it uses.
    fn hears_at_a_prompt(&self) -> bool {
        true
    }
    /// Whether something that comes in after its turn can start another one.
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
    /// False when the hooks in its file are those of an earlier Pelta, which heard other events.
    fn is_current(&self, file: &Path) -> bool;
    /// What follows its name once it is connected, for the person who ran `pelta init`.
    fn connected(&self) -> &'static str {
        "connected from its next session"
    }
    /// Whether its maker made this model too. Any other is one its person chose, such as one they
    /// serve themselves.
    fn comes_with(&self, model: &str) -> bool;
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>>;
    /// `None` where the agent has no way to be told this.
    fn say(&self, event: &str, reply: Reply) -> Option<Value>;
}

pub struct Event<'a> {
    pub session: &'a str,
    pub cwd: &'a str,
    /// The model it runs on, where that can be known by now.
    pub model: Option<String>,
    pub moment: Moment<'a>,
}

#[derive(Debug, PartialEq)]
pub enum Moment<'a> {
    Started,
    /// The person sent this.
    Prompted(&'a str),
    /// The agent is about to run this shell command. `can_ask` where its person answers questions
    /// about commands, and did not turn those off.
    Command {
        line: &'a str,
        can_ask: bool,
    },
    /// The agent is about to change these files, and this is what it writes.
    Editing {
        files: Vec<&'a str>,
        text: &'a str,
    },
    Reading(&'a str),
    /// A command ended. `failed` where the agent was told so.
    Ran {
        line: &'a str,
        failed: bool,
        output: String,
        took: Duration,
    },
    /// The agent ends its turn, with these last words.
    Ended(&'a str),
    /// Something else happened that may have changed files.
    Stepped,
}

#[derive(Debug, PartialEq)]
pub enum Reply<'a> {
    /// Words added to what the agent reads next, and what its person sees of them.
    Tell { agent: &'a str, person: &'a str },
    /// The command may run without asking the person.
    Let,
    /// The person decides whether the command runs, whatever else they allowed, and this is why.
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

/// What people call the agent of this name.
pub fn title(name: &str) -> &str {
    match name {
        "" => "an agent",
        name => named(name).map_or(name, |agent| agent.title()),
    }
}

/// The agents and sessions that may have run this command. An agent that another one started finds
/// the name of that one's session in its environment too.
pub fn running_this() -> impl Iterator<Item = (&'static dyn Agent, String)> {
    all().iter().filter_map(|agent| {
        let session = std::env::var(agent.names_its_session()).ok()?;
        (!session.is_empty()).then_some((*agent, session))
    })
}
