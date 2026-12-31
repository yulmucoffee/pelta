//! The one kind of record Pelta keeps, a piece of work, and the notes that outlive one. A thing put
//! off is work without a session, and a request is work with someone it is put to.

use super::agent::title;
use super::text::{is_a_word_in, one_line, short_name};
use super::wire::{HandedOver, ANYONE};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const MERGED: &str = "it is in the main branch";
pub const GOAL: usize = 200;
pub const TOPIC: usize = 24;
pub const LINE: usize = 300;
pub const LAST_WORDS: usize = 300;
const MODEL: usize = 40;
pub const ID: usize = 6;

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Working,
    Yours,
    Later,
    Waiting,
    Done,
    Dropped,
}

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
    pub model: String,
    pub session: String,
    pub folder: PathBuf,
    pub branch: String,
    pub goal: String,
    pub topic: String,
    /// The goal is one for other projects too, and may name them. Teammates here get the topic alone.
    pub is_across: bool,
    pub said: i64,
    pub blocked: String,
    pub blocked_at: i64,
    pub state: State,
    pub began: i64,
    pub at: i64,
    pub ended: i64,
    pub files: BTreeMap<String, i64>,
    /// Those of them that an agent named and git was not asked about yet. One may be a file that git
    /// is told to ignore.
    pub unseen: BTreeSet<String>,
    pub touched: BTreeMap<String, i64>,
    pub uncommitted: usize,
    pub was_seen: bool,
    pub is_committed: bool,
    pub tip: String,
    pub landed: String,
    pub resumed: i64,
    pub left: BTreeMap<String, String>,
    pub left_at: i64,
    /// For which commit, and how many files, git was last asked what was made. Asking takes a while.
    pub looked_at: (String, usize),
    pub made: String,
    pub is_its_own: bool,
    pub check: Check,
    /// How the agent's last answer began. It never leaves this computer.
    pub last_words: String,
    pub after: String,
    pub to: String,
    pub person: Vec<String>,
    pub hands_over: String,
    /// What it was for, and how it stood, when they were asked. They agree to that, so it stays.
    pub given: HandedOver,
    pub answer: String,
    pub priority: Priority,
    pub issue: u64,
    pub issue_in: String,
    /// The work of a teammate that this is done together with, as everyone who shares it calls that.
    pub with: String,
    pub answered_by: String,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Check {
    pub command: String,
    pub passed: bool,
    pub at: i64,
}

pub fn name_of_model(model: &str) -> String {
    let name = model.rsplit(['/', '\\']).next().unwrap_or(model);
    one_line(name.strip_suffix(".gguf").unwrap_or(name), MODEL)
}

impl Work {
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
    Rule,
    #[default]
    Fix,
    DeadEnd,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Note {
    pub id: String,
    pub kind: Kind,
    pub line: String,
    pub agent: String,
    pub work: String,
    pub at: i64,
    pub used: i64,
    pub files: Vec<String>,
    pub names: Vec<String>,
    pub error: String,
    /// Those of its names that its files held when it was kept. A note is about them as long as
    /// one of them is still there.
    pub held: Vec<String>,
    pub is_placed: bool,
}

/// A file longer than this is not read to see what it names.
const LONG_FILE: u64 = 512 * 1024;

impl Note {
    pub fn held_in(&self, folder: &Path) -> Vec<String> {
        let texts: Vec<String> = self
            .files
            .iter()
            .map(|file| folder.join(file))
            .filter(|path| std::fs::metadata(path).is_ok_and(|file| file.len() <= LONG_FILE))
            .filter_map(|path| std::fs::read_to_string(path).ok())
            .collect();
        let names = self.names.iter();
        names
            .filter(|name| texts.iter().any(|text| is_a_word_in(name, text)))
            .cloned()
            .collect()
    }

    /// Whether the code it was said of is no longer in its files here.
    pub fn is_of_what_is_gone(&self, folder: &Path) -> bool {
        let here = Note {
            names: self.held.clone(),
            ..self.clone()
        };
        !self.held.is_empty() && here.held_in(folder).is_empty()
    }
}

pub fn id_of(parts: &[&str]) -> String {
    let mut id = short_name(&parts.join("\u{1}"));
    id.truncate(ID);
    id
}

pub fn is_id(id: &str) -> bool {
    id.len() == ID && id.bytes().all(|b| b.is_ascii_hexdigit())
}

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

/// The last line of most checks is the same whatever went wrong.
fn only_says_that_it_failed(lower: &str) -> bool {
    const SAID_OF_ANY: &[&str] = &[
        "make: ***",
        "make[",
        "npm err",
        "error: test failed, to rerun",
        "error: could not compile",
        "error: aborting due to",
    ];
    const COUNTED: &[&str] = &[
        "assertionerror",
        "test",
        "tests",
        "suite",
        "suites",
        "files",
        "result",
        "results",
        "ran",
        "total",
        "passed",
        "failed",
        "failure",
        "failures",
        "error",
        "errors",
        "skipped",
        "ignored",
        "measured",
        "filtered",
        "finished",
        "warnings",
        "found",
        "out",
        "in",
        "and",
        "of",
        "with",
        "ok",
        "s",
        "ms",
    ];
    let mut words = lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty());
    SAID_OF_ANY.iter().any(|said| lower.starts_with(said))
        || words.all(|word| COUNTED.contains(&word))
}

pub fn error_in(output: &str) -> String {
    let line = output.lines().map(str::trim).rfind(|line| {
        let lower = line.to_ascii_lowercase();
        ["error", "exception", "failed", "panicked"]
            .iter()
            .any(|word| lower.contains(word))
            && line.contains(' ')
            && !only_says_that_it_failed(&lower)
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
        for end in [
            "Ran 3 tests in 0.1s\n\nFAILED (failures=1, errors=1)\nmake: *** [test] Error 1",
            "test result: FAILED. 1 passed; 1 failed; 0 ignored; finished in 0.00s\nerror: test failed, to rerun pass `--lib`",
            "=== 1 failed, 2 passed in 0.12s ===",
            "Tests: 1 failed, 2 total\nnpm error Test failed.",
            "AssertionError: 18000 != 21000",
        ] {
            let output = format!("ValueError: line 12 at 0.31s\n{end}");
            assert_eq!(error_in(&output), first, "{end}");
        }
    }
}
