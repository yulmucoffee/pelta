//! What the records say of the work in a project, in the form the page reads.
//!
//! This is the only part of the screen that knows how the records are kept.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Told {
    pub shared: bool,
    pub work: Vec<Job>,
    pub notes: Vec<Note>,
    pub asks: Vec<Ask>,
}

/// One piece of work, as whoever does it told of it.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Job {
    pub id: String,
    pub agent: String,
    /// Nobody is named where it is the person at this computer.
    pub person: Option<String>,
    pub goal: String,
    pub topic: String,
    pub state: Stage,
    pub blocked: String,
    pub began: i64,
    pub at: i64,
    pub files: Vec<String>,
    /// The last commit of its branch, and the one that brought it to the main branch.
    pub tip: String,
    pub landed: String,
    /// Why it was dropped.
    pub why: String,
    pub handoff: Option<Handoff>,
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Working,
    #[default]
    Yours,
    Waiting,
    Done,
    Dropped,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Handoff {
    pub uncommitted: usize,
    pub test: Option<Test>,
    /// How the agent's last answer began.
    pub said: String,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Test {
    pub command: String,
    pub passed: bool,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Note {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub agent: String,
    pub person: Option<String>,
    pub at: i64,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Ask {
    pub id: String,
    pub from: String,
    pub what: String,
    pub at: i64,
}

impl Told {
    pub fn of(folder: &Path) -> Told {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        std::env::var("PELTA_EXAMPLE")
            .ok()
            .and_then(|at| std::fs::read(format!("{at}/{name}.json")).ok())
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }
}

impl Job {
    pub fn is_mine(&self) -> bool {
        self.person.is_none()
    }

    /// Work that nobody has begun has no time of its own to be drawn at.
    pub fn is_begun(&self) -> bool {
        self.state != Stage::Waiting && self.began > 0
    }
}
