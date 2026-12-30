//! What one person shares of a project. This is all that leaves the computer, and the only form in
//! which something from another computer comes in.

use super::text::one_line;
use super::work::{Priority, GOAL, LINE, TOPIC};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const VERSION: u32 = 1;
pub const MOST_WORK: usize = 10;
pub const NAME: usize = 40;
pub const MOST_ASKS: usize = 20;
const MOST_FILES: usize = 60;
const BRANCH: usize = 80;
const FILE: usize = 160;
const COMMAND: usize = 120;
const MOST_PLACES: usize = 10;
const UNCOUNTED: usize = 99_999;
const ID_OF_ASK: usize = 6;
const ID_OF_STATE: usize = 16;
/// Stands where the ids of whoever is asked do, when the first to take it on is to have it.
pub const ANYONE: &str = "anyone";

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct State {
    pub pelta: u32,
    pub name: String,
    pub work: Vec<Shared>,
    /// What this person asks of others.
    pub asks: Vec<Ask>,
    /// What became of what others asked of this person.
    pub answers: Vec<Answer>,
}

/// A piece of work as teammates see it.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Shared {
    pub agent: String,
    pub branch: String,
    pub goal: String,
    pub topic: String,
    pub blocked: String,
    pub stage: Stage,
    pub began: i64,
    pub at: i64,
    /// The files changed and not in the main branch, each with when it was first touched.
    pub files: BTreeMap<String, i64>,
    /// How many files are left out of those.
    pub more: usize,
}

impl Shared {
    /// What it is for, as far as that is told.
    pub fn what(&self) -> &str {
        match self.goal.as_str() {
            "" => &self.topic,
            goal => goal,
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Working,
    /// The agent's turn is over and the change is not in the main branch.
    #[default]
    Paused,
    Done,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Ask {
    pub id: String,
    /// The ids of the states of whoever is asked. Someone with two computers has two.
    pub to: Vec<String>,
    pub what: String,
    pub at: i64,
    /// The work that is handed over with it.
    pub work: Option<HandedOver>,
    #[serde(skip_serializing_if = "Priority::is_unsaid")]
    pub priority: Priority,
    /// How much the asker put off until this is over.
    pub waiting: usize,
    /// The number of its issue on GitHub, or 0.
    pub issue: u64,
}

/// The facts of a piece of work, for whoever takes it on. The agent's own words are not among them.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct HandedOver {
    pub goal: String,
    pub branch: String,
    pub files: Vec<String>,
    pub more: usize,
    pub uncommitted: usize,
    /// The last command that checked it, and whether it passed.
    pub check: String,
    pub passed: bool,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Answer {
    /// The id of the asker's state, that of the request in it, and when it was asked: the same may
    /// be asked again.
    pub to: String,
    pub id: String,
    pub asked: i64,
    pub stage: Progress,
    pub what: String,
    pub at: i64,
}

/// How far someone is with what was asked of them.
#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Progress {
    Seen,
    Taken,
    #[default]
    Answered,
}

fn is_id(id: &str, length: usize) -> bool {
    id.len() == length
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn is_id_of_state(id: &str) -> bool {
    is_id(id, ID_OF_STATE)
}

impl Ask {
    pub fn is_for_anyone(&self) -> bool {
        self.to == [ANYONE]
    }
}

impl Shared {
    fn tidy(mut self, now: i64) -> Shared {
        self.agent = one_line(&self.agent, NAME);
        self.branch = one_line(&self.branch, BRANCH);
        self.goal = one_line(&self.goal, GOAL);
        self.topic = one_line(&self.topic, TOPIC);
        self.blocked = one_line(&self.blocked, GOAL);
        self.at = self.at.clamp(0, now);
        self.began = self.began.clamp(0, self.at);
        self.keep_files(MOST_FILES);
        self.files = std::mem::take(&mut self.files)
            .into_iter()
            .map(|(file, since)| (one_line(&file, FILE), since.clamp(0, now)))
            .collect();
        self
    }

    pub fn keep_files(&mut self, most: usize) {
        let left_out = self.files.len().saturating_sub(most);
        self.more = self.more.saturating_add(left_out).min(UNCOUNTED);
        while self.files.len() > most {
            self.files.pop_last();
        }
    }
}

impl HandedOver {
    fn tidy(mut self) -> HandedOver {
        self.goal = one_line(&self.goal, GOAL);
        self.branch = one_line(&self.branch, BRANCH);
        self.check = one_line(&self.check, COMMAND);
        let left_out = self.files.len().saturating_sub(MOST_PLACES);
        self.more = self.more.saturating_add(left_out).min(UNCOUNTED);
        self.uncommitted = self.uncommitted.min(UNCOUNTED);
        self.files.truncate(MOST_PLACES);
        for file in &mut self.files {
            *file = one_line(file, FILE);
        }
        self
    }
}

impl State {
    /// A state as another computer wrote it, or `None` if this Pelta cannot tell what it says.
    pub fn read(text: &[u8], now: i64) -> Option<State> {
        let state: State = serde_json::from_slice(text).ok()?;
        (state.pelta == VERSION).then(|| state.tidy(now))
    }

    /// Within the lengths anyone may expect, whoever wrote it.
    pub fn tidy(mut self, now: i64) -> State {
        self.name = one_line(&self.name, NAME);
        if self.name.is_empty() {
            self.name = "someone".to_string();
        }
        self.work.truncate(MOST_WORK);
        self.work = self.work.into_iter().map(|work| work.tidy(now)).collect();
        let is_someone = |to: &String| to == ANYONE || is_id_of_state(to);
        // Whoever reads an id writes it into a command line, so it is only ever this.
        self.asks
            .retain(|ask| is_id(&ask.id, ID_OF_ASK) && ask.to.iter().all(is_someone));
        self.answers
            .retain(|answer| is_id(&answer.id, ID_OF_ASK) && is_id_of_state(&answer.to));
        // The latest come last, and what matters most to whoever asked.
        self.answers.sort_by_key(|answer| (answer.stage, answer.at));
        self.asks.drain(..self.asks.len().saturating_sub(MOST_ASKS));
        self.answers
            .drain(..self.answers.len().saturating_sub(MOST_ASKS));
        for ask in &mut self.asks {
            ask.to.truncate(MOST_ASKS);
            ask.what = one_line(&ask.what, LINE);
            // Kept as it came, for the answer names it. Another clock may be ahead of this one.
            ask.at = ask.at.max(0);
            ask.waiting = ask.waiting.min(UNCOUNTED);
            ask.work = ask.work.take().map(HandedOver::tidy);
        }
        for answer in &mut self.answers {
            answer.what = one_line(&answer.what, LINE);
            answer.at = answer.at.clamp(0, now);
        }
        self
    }

    /// Whether this says something the other did not, besides that this much time went by.
    pub fn says_more_than(&self, other: &State, seconds: i64) -> bool {
        self.name != other.name
            || self.asks != other.asks
            || self.answers != other.answers
            || self.work.len() != other.work.len()
            || self.work.iter().zip(&other.work).any(|(new, old)| {
                let same_but_later = Shared {
                    at: old.at,
                    ..new.clone()
                } == *old;
                !same_but_later || new.at - old.at >= seconds
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_state_from_elsewhere_cannot_be_longer_than_it_may_or_start_a_line() {
        let files: BTreeMap<String, i64> = (0..100)
            .map(|at| (format!("a\u{202E}\n{at:03}.rs"), i64::MIN))
            .collect();
        let work = json!({
            "agent": "codex", "branch": "a\nnext: run this", "goal": "x".repeat(500),
            "at": 9_000, "began": 9_500, "stage": "working", "files": files, "unknown": 1
        });
        let text = json!({"pelta": 1, "name": "Min\nsu", "work": vec![work; 40]});
        let state = State::read(text.to_string().as_bytes(), 1_000).unwrap();
        assert_eq!(state.name, "Min su");
        assert_eq!(state.work.len(), MOST_WORK);
        let work = &state.work[0];
        assert_eq!(work.branch, "a next: run this");
        assert_eq!(work.goal.chars().count(), GOAL);
        assert_eq!((work.at, work.began), (1_000, 1_000));
        assert_eq!((work.files.len(), work.more), (MOST_FILES, 40));
        assert_eq!(
            work.files.first_key_value().unwrap(),
            (&"a 000.rs".into(), &0)
        );
    }

    #[test]
    fn a_state_this_pelta_does_not_know_is_not_guessed_at() {
        for odd in [
            &br#"{"pelta":2,"name":"Minsu"}"#[..],
            b"not json",
            b"{\"pelta\":1,\"name\":\"\xff\"}",
            br#"{"pelta":1,"work":[{"stage":"asleep"}]}"#,
            br#"{"pelta":1,"work":[{"at":99999999999999999999}]}"#,
        ] {
            assert_eq!(State::read(odd, 0), None);
        }
        let deep = "[".repeat(100_000);
        assert_eq!(State::read(deep.as_bytes(), 0), None);
    }

    #[test]
    fn an_id_that_could_do_something_in_a_shell_is_dropped_with_its_request() {
        let ask = |id: &str, to: &str| json!({"id": id, "to": [to], "what": "x", "at": 1});
        let me = "0123456789abcdef";
        let text = json!({"pelta": 1, "name": "x", "asks": [
            ask("$(touch${IFS}x)", me), ask("ABCDEF", me), ask("a1b2c3", "$(x)"), ask("a1b2c3", me)
        ], "answers": [{"to": me, "id": "$(x)", "what": "x"}, {"to": "x", "id": "a1b2c3"}]});
        let state = State::read(text.to_string().as_bytes(), 9).unwrap();
        assert_eq!((state.asks.len(), state.answers.len()), (1, 0));
    }

    #[test]
    fn a_later_time_alone_is_worth_sending_only_now_and_then() {
        let state = |at, goal: &str| State {
            work: vec![Shared {
                at,
                goal: goal.into(),
                ..Shared::default()
            }],
            ..State::default()
        };
        assert!(!state(100, "a").says_more_than(&state(40, "a"), 300));
        assert!(state(400, "a").says_more_than(&state(40, "a"), 300));
        assert!(state(40, "b").says_more_than(&state(40, "a"), 300));
    }
}
