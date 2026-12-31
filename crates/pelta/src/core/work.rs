//! The one kind of record Pelta keeps, a piece of work, and the notes that outlive one. A thing put
//! off is work without a session, and a request is work with someone it is put to.

use super::agent::title;
use super::text::{one_line, short_name};
use super::wire::{HandedOver, ANYONE};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub const GOAL: usize = 200;
pub const TOPIC: usize = 24;
pub const LINE: usize = 300;
/// How much of an agent's last answer goes to whoever carries the work on.
pub const LAST_WORDS: usize = 300;
const MODEL: usize = 40;
const ID: usize = 6;

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Working,
    /// The agent's turn is over, and the change is not in the main branch.
    Yours,
    /// Kept for later, or put to someone. No session is on it.
    Later,
    /// The same, until other work is finished.
    Waiting,
    /// The change is in the main branch, or a request was answered.
    Done,
    /// The change is gone, and the main branch does not have it.
    Dropped,
}

/// What the person said of it. Nobody is asked, so it is mostly not said.
#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Urgent,
    Low,
    #[default]
    #[serde(other)]
    Unsaid,
}

impl Priority {
    pub fn is_unsaid(&self) -> bool {
        *self == Priority::Unsaid
    }

    pub fn named(word: &str) -> Option<Priority> {
        match word {
            "urgent" => Some(Priority::Urgent),
            "low" => Some(Priority::Low),
            _ => None,
        }
    }
}

/// Where something comes in a list, the smallest first, and why it is not simply in its turn.
pub fn turn(priority: Priority, waiting: usize) -> (u8, String) {
    match (priority, waiting) {
        (Priority::Urgent, _) => (0, " (urgent)".to_string()),
        (Priority::Low, _) => (3, " (can wait)".to_string()),
        (_, 0) => (2, String::new()),
        (_, 1) => (1, " (1 other waits for it)".to_string()),
        (_, some) => (1, format!(" ({some} others wait for it)")),
    }
}

impl State {
    pub fn is_over(self) -> bool {
        matches!(self, State::Done | State::Dropped)
    }
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Work {
    pub id: String,
    pub agent: String,
    /// The model it runs on, where that is not one of the agent's own.
    pub model: String,
    pub session: String,
    pub folder: PathBuf,
    pub branch: String,
    /// What the change is for, as the agent said it.
    pub goal: String,
    pub topic: String,
    /// The goal is one for other projects too, and may name them. Teammates here get the topic alone.
    pub is_across: bool,
    /// When it was said what the change is for.
    pub said: i64,
    pub blocked: String,
    pub state: State,
    pub began: i64,
    pub at: i64,
    pub ended: i64,
    /// The files that are changed and not in the main branch, each with when it was first touched.
    pub files: BTreeMap<String, i64>,
    /// Those of them that an agent named and git was not asked about yet. One may be a file that git
    /// is told to ignore.
    pub unseen: BTreeSet<String>,
    /// The files the agent said it would change, or changed, whatever became of them.
    pub touched: BTreeMap<String, i64>,
    pub uncommitted: usize,
    /// Git has seen changes of this work outside the main branch.
    pub was_seen: bool,
    pub is_committed: bool,
    /// The last commit of its branch, and the commit that brought it to the main branch.
    pub tip: String,
    pub landed: String,
    /// When the turn began that it was last worked on in.
    pub resumed: i64,
    /// What was in its files that were not committed, by the name git has for that.
    pub left: BTreeMap<String, String>,
    pub left_at: i64,
    /// For which commit, and how many files, git was last asked what was made. Asking takes a while.
    pub looked_at: (String, usize),
    /// The last commit that its changes went into on this computer.
    pub made: String,
    /// What landed is what was made here, and not someone else's change of the same files.
    pub is_its_own: bool,
    pub check: Check,
    /// How the agent's last answer began. It never leaves this computer.
    pub last_words: String,
    /// The work this waits for.
    pub after: String,
    /// The agent this is put to, or the teammate, and the answer.
    pub to: String,
    /// The ids of that teammate, one for each of their computers, or that it is for anyone.
    pub person: Vec<String>,
    /// The work that goes to them with it.
    pub hands_over: String,
    /// What it was for, and how it stood, when they were asked. They agree to that, so it stays.
    pub given: HandedOver,
    pub answer: String,
    pub priority: Priority,
    /// The number of its issue on GitHub, or 0, and the repository the issue is in.
    pub issue: u64,
    pub issue_in: String,
    /// Whoever of those that go by the teammate's name gave it.
    pub answered_by: String,
}

/// The last command that shows whether the work holds, such as its tests.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Check {
    pub command: String,
    pub passed: bool,
    pub at: i64,
}

/// What a model is called, without the folder or the account it was taken from.
pub fn name_of_model(model: &str) -> String {
    let name = model.rsplit(['/', '\\']).next().unwrap_or(model);
    one_line(name.strip_suffix(".gguf").unwrap_or(name), MODEL)
}

impl Work {
    /// What people call whoever is at it.
    pub fn who(&self) -> String {
        let agent = title(&self.agent);
        match self.model.as_str() {
            "" => agent.to_string(),
            model => format!("{agent} ({model})"),
        }
    }

    pub fn is_on(&self, session: &str) -> bool {
        self.session == session && matches!(self.state, State::Working | State::Yours)
    }

    pub fn goes_on(&mut self, at: i64) {
        if self.state != State::Working {
            self.resumed = at;
        }
        self.state = State::Working;
        self.at = at;
    }

    /// Whether an agent is or was at it, and the end is not reached.
    pub fn is_under_way(&self) -> bool {
        matches!(self.state, State::Working | State::Yours)
    }

    pub fn is_kept(&self) -> bool {
        matches!(self.state, State::Later | State::Waiting)
    }

    pub fn is_put_to_a_person(&self) -> bool {
        !self.person.is_empty()
    }

    pub fn is_for_anyone(&self) -> bool {
        self.person == [ANYONE]
    }

    /// Whether a teammate was asked and has not said what came of it.
    pub fn is_open_with_a_person(&self) -> bool {
        self.is_put_to_a_person() && self.is_kept()
    }

    pub fn who_answered(&self) -> &str {
        match self.answered_by.as_str() {
            "" => &self.to,
            by => by,
        }
    }

    pub fn said_to_teammates(&self) -> &str {
        match self.is_across {
            true => &self.topic,
            false => &self.goal,
        }
    }

    /// The changed files that may be named to others.
    pub fn seen_files(&self) -> impl Iterator<Item = (&String, &i64)> {
        self.files
            .iter()
            .filter(|(file, _)| !self.unseen.contains(*file))
    }

    pub fn is_answered_by_a_person(&self) -> bool {
        self.is_put_to_a_person() && self.state == State::Done && !self.answer.is_empty()
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// The person said that it holds beyond one change.
    Rule,
    /// Why something failed before it worked.
    #[default]
    Fix,
    /// A way that was tried and does not work.
    DeadEnd,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Note {
    pub id: String,
    pub kind: Kind,
    pub line: String,
    pub agent: String,
    /// The work it came from.
    pub work: String,
    pub at: i64,
    /// When it was last told to someone.
    pub used: i64,
    pub files: Vec<String>,
    /// The code names in it, such as `render_many`.
    pub names: Vec<String>,
    /// The error it explains.
    pub error: String,
}

/// A name for something said, the same each time the same is said.
pub fn id_of(parts: &[&str]) -> String {
    let mut id = short_name(&parts.join("\u{1}"));
    id.truncate(ID);
    id
}

pub fn is_id(id: &str) -> bool {
    id.len() == ID && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Words that can only be the name of something in code: `render_many`, `payOut`, `Cart.total`.
/// Letters of other scripts end a name, since a particle often follows one without a space.
pub fn code_names(text: &str) -> Vec<String> {
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
    let mut names: Vec<String> = text
        .split(|c| !is_part(c))
        .map(|name| name.trim_matches('.'))
        .filter(|name| name.len() >= 4 && !name.starts_with(|c: char| c.is_ascii_digit()))
        .flat_map(|name| name.split('.'))
        .filter(|name| {
            let has_a_hump = name
                .as_bytes()
                .windows(2)
                .any(|two| two[0].is_ascii_lowercase() && two[1].is_ascii_uppercase());
            name.trim_matches('_').contains('_') || has_a_hump
        })
        .map(str::to_string)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// An error without what changes from one run to the next.
pub fn error_in(output: &str) -> String {
    let line = output.lines().map(str::trim).rfind(|line| {
        let lower = line.to_ascii_lowercase();
        ["error", "exception", "failed", "panicked"]
            .iter()
            .any(|word| lower.contains(word))
            && line.contains(' ')
    });
    let mut plain = String::new();
    for c in one_line(line.unwrap_or_default(), LINE).chars() {
        match c {
            '0'..='9' if plain.ends_with('#') => {}
            '0'..='9' => plain.push('#'),
            c => plain.push(c),
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_name_is_told_from_a_word() {
        assert_eq!(
            code_names("render_many는 Cart.payOut 뒤에. Use it with README.md and v1.2.3, not _x"),
            ["payOut", "render_many"]
        );
    }

    #[test]
    fn a_priority_this_pelta_does_not_know_is_one_nobody_said() {
        let read = |text| serde_json::from_str::<Priority>(text).unwrap();
        assert_eq!(read("\"urgent\""), Priority::Urgent);
        assert_eq!(read("\"p0\""), Priority::Unsaid);
    }

    #[test]
    fn the_same_error_reads_the_same_in_another_run() {
        let first = error_in("ran 3 tests\nValueError: line 12 at 0.31s\nmake: done");
        assert_eq!(first, "ValueError: line # at #.#s");
        assert_eq!(first, error_in("ValueError: line 7 at 12.4s\n"));
        assert_eq!(error_in("all good"), "");
    }
}
