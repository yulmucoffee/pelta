//! What the agents told of the work in a project, in the form the page reads.
//!
//! This is the only part of the screen that knows how the records are kept.

use crate::core::checkout::Checkout;
use crate::core::desk::Desk;
use crate::core::work::{Kind, Note};
use serde_json::{json, Value};
use std::path::Path;
use std::time::SystemTime;

pub use crate::core::work::{State as Stage, Work as Job};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Told {
    pub mine: Records,
    /// Whoever shares this project with the person at this computer.
    pub mates: Vec<Mate>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Mate {
    pub name: String,
    pub records: Records,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Records {
    pub work: Vec<Job>,
    pub notes: Vec<Note>,
}

/// When the records of a project were last written to.
pub type Written = [Option<SystemTime>; 2];

/// `None` where no agent has told anything yet.
pub fn desk(folder: &Path) -> Option<Desk> {
    Desk::of(&Checkout::around(folder)?).filter(|desk| desk.at.is_dir())
}

pub fn written(desk: &Desk) -> Written {
    [desk.journal(), desk.ledger_file()]
        .map(|file| file.metadata().and_then(|meta| meta.modified()).ok())
}

impl Told {
    pub fn of(desk: &Desk) -> Told {
        let ledger = desk.ledger();
        let mut work = desk.past();
        work.extend(ledger.work);
        Told {
            mine: Records {
                work,
                notes: ledger.notes,
            },
            mates: example(desk),
        }
    }

    pub fn drawn(&self) -> Value {
        let mates = self.mates.iter().map(|mate| {
            let mut drawn = mate.records.drawn();
            drawn["name"] = json!(mate.name);
            drawn
        });
        let mut drawn = self.mine.drawn();
        drawn["mates"] = mates.collect();
        drawn
    }
}

fn example(desk: &Desk) -> Vec<Mate> {
    #[derive(serde::Deserialize)]
    struct Line {
        name: String,
        work: Vec<Job>,
        notes: Vec<Note>,
    }
    let text = std::fs::read(desk.at.join("mates.json")).unwrap_or_default();
    let lines: Vec<Line> = serde_json::from_slice(&text).unwrap_or_default();
    let mate = |line: Line| Mate {
        name: line.name,
        records: Records {
            work: line.work,
            notes: line.notes,
        },
    };
    lines.into_iter().map(mate).collect()
}

impl Records {
    /// Why it was given up, where someone wrote that down.
    pub fn why(&self, job: &Job) -> &str {
        self.notes
            .iter()
            .rfind(|note| note.kind == Kind::DeadEnd && note.work == job.id)
            .map_or("", |note| &note.line)
    }

    /// What is over is drawn from the tasks, so the page is told of the rest.
    fn drawn(&self) -> Value {
        let work = self.work.iter().filter(|job| !job.state.is_over());
        json!({
            "work": work.map(|job| json!({
                "id": job.id, "goal": title(job), "blocked": job.blocked, "state": job.state,
                "at": job.at, "after": job.after, "files": job.files.keys().collect::<Vec<_>>(),
                "check": (!job.check.command.is_empty())
                    .then(|| json!({"command": job.check.command, "passed": job.check.passed})),
                "said": job.last_words,
            })).collect::<Vec<_>>(),
            "notes": self.notes.iter().map(|note| json!({
                "id": note.id, "kind": note.kind, "line": note.line, "agent": note.agent, "at": note.at,
            })).collect::<Vec<_>>(),
        })
    }
}

/// The goal, or for want of one the files.
pub fn title(job: &Job) -> String {
    if !job.goal.is_empty() {
        return job.goal.clone();
    }
    let names = job.files.keys().chain(job.touched.keys());
    let mut names: Vec<&str> = names.filter_map(|file| file.rsplit('/').next()).collect();
    names.dedup();
    names.truncate(2);
    names.join(", ")
}

/// Something put off, or put to someone, that nobody took on has no time to be drawn at.
pub fn is_begun(job: &Job) -> bool {
    !job.is_kept() && (job.was_seen || !job.touched.is_empty())
}
