//! What the core asks of an agent program. Each agent answers in one file under `agents/`.

use serde_json::Value;
use std::path::{Path, PathBuf};

pub trait Agent: Sync {
    /// Its name in `pelta ask <name>`, which is also the name of its program.
    fn name(&self) -> &'static str;
    /// What people call it.
    fn title(&self) -> &'static str;
    /// Its own command for one request with nobody watching. `{prompt}` becomes the request.
    fn command(&self) -> &'static [&'static str];
    fn sign_in(&self) -> Option<SignIn> {
        None
    }
    /// Names it sets in the environment of the commands it runs, so Pelta can tell an agent's
    /// command from one a person typed.
    fn marks(&self) -> &'static [&'static str] {
        &[]
    }
    /// The email it signs commits with, as their author or beside the person's name.
    fn signs_as(&self) -> Option<&'static str> {
        None
    }
    /// The name under which the commands it runs find the session that ran them, where it sets one.
    fn names_its_session(&self) -> Option<&'static str> {
        None
    }
    /// True for the arguments that make its program do one piece of work and leave, the way one
    /// agent starts another: by default, those `command` gives it.
    fn works_alone(&self, args: &[String]) -> bool {
        self.command()[1..]
            .iter()
            .filter(|word| !word.contains("{prompt}"))
            .all(|word| args.iter().any(|arg| arg == word))
    }
    /// What its person should know before giving it this command, where a word of the command
    /// takes away a question the agent would otherwise put to them.
    fn asks_less_with(&self, _command: &[&str]) -> Option<&'static str> {
        None
    }
    fn hooks(&self) -> Option<&dyn Hooks> {
        None
    }
}

/// How to ask an agent's own program whether its owner is signed in.
pub struct SignIn {
    pub check: &'static [&'static str],
    /// What the check prints when nobody is signed in, compared without spaces or case.
    pub signed_out: &'static str,
    pub fix: &'static str,
}

/// An agent whose sessions Pelta can live in: it runs `pelta hook <id> <event>` at its own events.
pub trait Hooks: Sync {
    /// Its name in `pelta hook <id> <event>`.
    fn id(&self) -> &'static str;
    /// Where it keeps its hooks, or `None` when this computer has no home folder to look in.
    fn file(&self) -> Option<PathBuf>;
    fn connect(&self, file: &Path, exe: &str) -> Result<(), String>;
    fn disconnect(&self, file: &Path) -> Result<(), String>;
    fn is_connected(&self, file: &Path) -> bool;
    /// False when the hooks in its file are those of an earlier Pelta, which heard fewer of its events.
    fn hears_everything(&self, _file: &Path) -> bool {
        true
    }
    /// What follows its name once it is connected, for the person who ran `pelta init`.
    fn connected(&self) -> &'static str {
        "connected from its next session"
    }
    /// Its command once its owner ran `pelta init`, and what they agreed to by it.
    fn command_when_connected(&self) -> &'static [&'static str];
    fn may(&self) -> &'static str;
    /// Commands earlier versions gave it at `pelta init`. A store that still holds one gets today's.
    fn commands_before(&self) -> &'static [&'static [&'static str]] {
        &[]
    }
    /// The command that answers without the sandbox of the connected one, where that one has a
    /// sandbox. Only a person sets it.
    fn command_without_sandbox(&self) -> Option<&'static [&'static str]> {
        None
    }
    /// Programs the connected command cannot do without on this computer, besides the agent itself.
    fn also_needs(&self) -> &'static [&'static str] {
        &[]
    }
    /// True for the event that comes before a shell command, the only one too frequent to parse each time.
    fn is_before_a_command(&self, event: &str) -> bool;
    fn read<'a>(&self, event: &str, input: &'a Value) -> Option<Event<'a>>;
    /// `input` is what the agent sent for this event, for a reply that hands part of it back.
    fn say(&self, event: &str, input: &Value, reply: Reply) -> Value;
    /// Lets the commands this session runs later know which session they belong to, where the agent has a way.
    fn remember(&self, _session: &str) {}
    /// True when a person sits at this session and is shown a question put to them. `input` is
    /// what the agent sent for the event.
    fn has_a_person(&self, _input: &Value) -> bool {
        false
    }
    /// How it answers a request about code that is not trusted here: closed in a room, of whose
    /// owner's files it reads nothing but the tools it names, and reaching no network. `None`
    /// where it cannot be closed in.
    fn in_a_room(&self, _room: &Room) -> Option<Closed> {
        None
    }
}

/// An agent's command for a run in a room, and all of the environment the run is given besides
/// the few names every program needs.
pub struct Closed {
    pub command: Vec<String>,
    /// Names handed on as they are, because the agent cannot start without them.
    pub keeps: &'static [&'static str],
    /// The same for names that say where files are: handed on only when they say it in full.
    pub keeps_places: &'static [&'static str],
    pub sets: Vec<(&'static str, PathBuf)>,
    /// A name the agent reads a file by, and what that file holds. The run's commands do not see it.
    pub told_in_a_file: Option<(&'static str, &'static str)>,
}

/// A place made for one run and gone after it.
pub struct Room<'a> {
    /// The code to work on. The run may read and write it.
    pub tree: &'a Path,
    /// The only folder for temporary files.
    pub tmp: &'a Path,
    /// The owner's home folder, of which the run sees nothing but the tools it names.
    pub home: &'a Path,
}

pub struct Event<'a> {
    pub session: &'a str,
    pub cwd: &'a str,
    /// The subagent of that session the event comes from, when it is not the session itself.
    pub within: Option<&'a str>,
    /// Where the agent keeps its own record of that session.
    pub record: Option<&'a str>,
    pub moment: Moment<'a>,
}

pub enum Moment<'a> {
    /// A session began. `fresh` when nothing it carries over already holds Pelta's introduction.
    Started { fresh: bool },
    /// The agent is about to run this shell command. `call` is its own name for this one run of it.
    Command {
        line: &'a str,
        call: Option<&'a str>,
    },
    /// A step of the agent's turn just ended. `returned` names the command that came back, when
    /// the step was one and whatever it started has ended with it.
    Step { returned: Option<&'a str> },
    /// The agent is about to end its turn.
    Ending,
    /// The session handed work to a subagent of its own. `kind` is what the agent calls such a one.
    SubagentStarted { id: &'a str, kind: &'a str },
    /// That subagent finished. `record` is where the agent keeps what it did.
    SubagentEnded {
        id: &'a str,
        record: Option<&'a str>,
    },
}

pub enum Reply<'a> {
    /// Words added to what the agent reads next.
    Tell(&'a str),
    /// The command it is about to run is its person's call. `command` is the same command carrying
    /// a pass, for an agent that can put it in front of its person, and `why` is what a yes gives.
    PersonDecides { command: &'a str, why: &'a str },
    /// The command it is about to run must not run. The words say what to do instead.
    Refuse(&'a str),
    /// The turn should not end yet: here is something to act on.
    KeepGoing(&'a str),
}

pub fn all() -> &'static [&'static dyn Agent] {
    crate::agents::ALL
}

pub fn named(name: &str) -> Option<&'static dyn Agent> {
    all().iter().copied().find(|agent| agent.name() == name)
}

/// An agent Pelta sees start but gives no command of its own.
pub fn from_outside(name: &str) -> Option<&'static dyn Agent> {
    crate::agents::FROM_OUTSIDE
        .iter()
        .copied()
        .find(|agent| agent.name() == name)
}

/// Every agent whose program Pelta can tell from another when a command starts it.
pub fn told_apart() -> impl Iterator<Item = &'static dyn Agent> {
    all().iter().chain(crate::agents::FROM_OUTSIDE).copied()
}

pub fn hooked(id: &str) -> Option<(&'static dyn Agent, &'static dyn Hooks)> {
    all()
        .iter()
        .filter_map(|agent| agent.hooks().map(|hooks| (*agent, hooks)))
        .find(|(_, hooks)| hooks.id() == id)
}
