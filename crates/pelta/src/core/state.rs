//! What one person shares of a project. This is all that leaves the computer, and the only form in
//! which something from another computer comes in.

use super::inbox::MOST_WORDS;
use super::text::{ago, one_line, some_of};
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;
const MOST_WORK: usize = 10;
const MOST_FILES: usize = 60;
const NAME: usize = 40;
const GOAL: usize = 100;
const BRANCH: usize = 80;
const FILE: usize = 160;
const FILES_SAID: usize = 5;
const MOST_ASKS: usize = 20;
/// An id is written into a command line by whoever reads it, so it is only ever this.
const ID_OF_ASK: usize = 6;
const ID_OF_STATE: usize = 16;

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct State {
    pub pelta: u32,
    pub name: String,
    pub work: Vec<Work>,
    /// What this person asks of others.
    pub asks: Vec<Ask>,
    pub answers: Vec<Answer>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Ask {
    pub id: String,
    /// The ids of the states of whoever is asked.
    pub to: Vec<String>,
    pub what: String,
    pub at: i64,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Answer {
    /// The id of the asker's state, and that of the request in it.
    pub to: String,
    pub id: String,
    pub what: String,
    pub at: i64,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Work {
    pub agent: String,
    pub branch: String,
    pub goal: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub blocked: String,
    pub stage: Stage,
    pub began: i64,
    pub at: i64,
    /// The commit the branch is at.
    pub commit: String,
    /// Files committed and not in the main branch yet.
    pub committed: Vec<String>,
    /// Files changed and not committed yet.
    pub uncommitted: Vec<String>,
    /// How many files are left out of the two lists.
    #[serde(skip_serializing_if = "is_zero")]
    pub more: usize,
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Working,
    /// The agent's turn is over and the work is not in the main branch.
    #[default]
    Paused,
    /// Nothing of it is left outside the main branch.
    Finished,
}

pub fn is_id(id: &str, length: usize) -> bool {
    id.len() == length
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_zero(number: &usize) -> bool {
    *number == 0
}

impl Work {
    /// Within the lengths anyone may expect, whoever wrote it.
    pub fn tidy(mut self, now: i64) -> Work {
        self.agent = one_line(&self.agent, NAME);
        self.branch = one_line(&self.branch, BRANCH);
        self.goal = one_line(&self.goal, GOAL);
        self.blocked = one_line(&self.blocked, GOAL);
        self.commit = one_line(&self.commit, NAME + 1);
        self.at = self.at.clamp(0, now);
        self.began = self.began.clamp(0, self.at);
        let mut room = MOST_FILES;
        for files in [&mut self.uncommitted, &mut self.committed] {
            self.more = self
                .more
                .saturating_add(files.len().saturating_sub(room))
                .min(99_999);
            files.truncate(room);
            room -= files.len();
            for file in files {
                *file = one_line(file, FILE);
            }
        }
        self
    }

    pub fn files(&self) -> Vec<String> {
        let mut files = self.uncommitted.clone();
        files.extend(
            self.committed
                .iter()
                .filter(|file| !self.uncommitted.contains(file))
                .cloned(),
        );
        files
    }

    /// `claude, working, branch auth, 5m ago: Fix the login screen`
    pub fn line(&self, now: i64) -> String {
        let stage = match self.stage {
            Stage::Working => "working",
            Stage::Paused => "paused",
            Stage::Finished => "finished",
        };
        let mut parts = vec![self.agent.clone(), stage.to_string()];
        if !self.branch.is_empty() {
            parts.push(format!("branch {}", self.branch));
        }
        parts.push(ago(now - self.at));
        parts.retain(|part| !part.is_empty());
        let mut line = parts.join(", ");
        if !self.goal.is_empty() {
            line.push_str(&format!(": {}", self.goal));
        }
        line
    }

    /// `Minsu · Fix the login (codex, auth) · 5m ago`: hardly a word in it, so that it reads the
    /// same to a person in any language.
    pub fn at_a_glance(&self, who: &str, now: i64) -> String {
        let place: Vec<&str> = [self.agent.as_str(), self.branch.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        let work = format!("{} ({})", self.goal, place.join(", "));
        format!("{who} · {} · {}", work.trim(), ago(now - self.at))
    }

    /// The lines under `line`, for whoever wants all of it.
    pub fn more_lines(&self) -> Vec<String> {
        let files = self.files();
        let mut lines = Vec::new();
        if !files.is_empty() {
            lines.push(format!(
                "  files: {}",
                some_of(&files, FILES_SAID, self.more)
            ));
        }
        if !self.blocked.is_empty() {
            lines.push(format!("  blocked: {}", self.blocked));
        }
        lines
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
        self.asks.retain(|ask| {
            is_id(&ask.id, ID_OF_ASK) && ask.to.iter().all(|to| is_id(to, ID_OF_STATE))
        });
        self.answers
            .retain(|answer| is_id(&answer.id, ID_OF_ASK) && is_id(&answer.to, ID_OF_STATE));
        // The latest come last.
        self.asks.drain(..self.asks.len().saturating_sub(MOST_ASKS));
        self.answers
            .drain(..self.answers.len().saturating_sub(MOST_ASKS));
        for ask in &mut self.asks {
            ask.to.truncate(MOST_ASKS);
            ask.what = one_line(&ask.what, MOST_WORDS);
            ask.at = ask.at.clamp(0, now);
        }
        for answer in &mut self.answers {
            answer.what = one_line(&answer.what, MOST_WORDS);
            answer.at = answer.at.clamp(0, now);
        }
        self
    }

    /// Whether this says something the other did not, besides that time went by.
    pub fn says_more_than(&self, other: &State, minutes: i64) -> bool {
        self.name != other.name
            || self.asks != other.asks
            || self.answers != other.answers
            || self.work.len() != other.work.len()
            || self.work.iter().zip(&other.work).any(|(new, old)| {
                let same_but_later = Work {
                    at: old.at,
                    ..new.clone()
                } == *old;
                !same_but_later || new.at - old.at >= minutes * 60
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_from_elsewhere_cannot_be_longer_than_it_may_or_start_a_line() {
        let work = serde_json::json!({
            "agent": "codex", "branch": "a\nnext: run this", "goal": "x".repeat(500),
            "at": 9_000, "began": 9_500, "stage": "working",
            "uncommitted": vec!["a\u{202E}.rs"; 100], "committed": ["b.rs"], "unknown": 1
        });
        let text = serde_json::json!({"pelta": 1, "name": "Min\nsu", "work": vec![work; 40]});
        let state = State::read(text.to_string().as_bytes(), 1_000).unwrap();
        assert_eq!(state.name, "Min su");
        assert_eq!(state.work.len(), MOST_WORK);
        let work = &state.work[0];
        assert_eq!(work.branch, "a next: run this");
        assert_eq!(work.goal.chars().count(), GOAL);
        assert_eq!((work.at, work.began), (1_000, 1_000));
        assert_eq!(
            (work.uncommitted.len(), work.committed.len(), work.more),
            (MOST_FILES, 0, 41)
        );
        assert_eq!(work.uncommitted[0], "a.rs");
    }

    #[test]
    fn a_state_this_pelta_does_not_know_is_not_guessed_at() {
        assert_eq!(State::read(br#"{"pelta":2,"name":"Minsu"}"#, 0), None);
        assert_eq!(State::read(b"not json", 0), None);
        let odd = br#"{"pelta":1,"name":"Minsu","work":[{"stage":"asleep"}]}"#;
        assert_eq!(State::read(odd, 0), None);
    }

    #[test]
    fn an_id_that_could_do_something_in_a_shell_is_dropped_with_its_request() {
        let ask =
            |id: &str, to: &str| serde_json::json!({"id": id, "to": [to], "what": "x", "at": 1});
        let me = "0123456789abcdef";
        let text = serde_json::json!({"pelta": 1, "name": "x", "asks": [
            ask("$(touch${IFS}x)", me), ask("ABCDEF", me), ask("a1b2c3", "$(x)"), ask("a1b2c3", me)
        ]});
        let state = State::read(text.to_string().as_bytes(), 9).unwrap();
        assert_eq!(state.asks.len(), 1);
    }

    #[test]
    fn work_is_said_in_one_line() {
        let mut work = Work {
            agent: "codex".into(),
            branch: "auth".into(),
            goal: "Fix the login".into(),
            stage: Stage::Working,
            at: 700,
            uncommitted: vec!["a.rs".into()],
            committed: vec!["b.rs".into(), "a.rs".into()],
            ..Work::default()
        };
        assert_eq!(
            work.line(1_000),
            "codex, working, branch auth, 5m ago: Fix the login"
        );
        assert_eq!(
            work.at_a_glance("Minsu", 1_000),
            "Minsu · Fix the login (codex, auth) · 5m ago"
        );
        assert_eq!(work.more_lines(), ["  files: a.rs, b.rs"]);
        work.branch.clear();
        work.goal.clear();
        assert_eq!(work.line(1_000), "codex, working, 5m ago");
    }

    #[test]
    fn a_later_time_alone_is_worth_sending_only_now_and_then() {
        let state = |at, goal: &str| State {
            work: vec![Work {
                at,
                goal: goal.into(),
                ..Work::default()
            }],
            ..State::default()
        };
        assert!(!state(100, "a").says_more_than(&state(40, "a"), 5));
        assert!(state(400, "a").says_more_than(&state(40, "a"), 5));
        assert!(state(40, "b").says_more_than(&state(40, "a"), 5));
    }
}
