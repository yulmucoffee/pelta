//! What the agents told of the work in a project, in the form the page reads.
//!
//! This is the only part of the screen that knows how the records are kept.

use crate::core::checkout::Checkout;
use crate::core::desk::Desk;
use crate::core::team::Others;
use crate::core::wire::{Shared, Stage as Progress};
use crate::core::work::{id_of, Kind, Note};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

pub use crate::core::work::{State as Stage, Work as Job};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Told {
    pub mine: Records,
    /// Whoever shares this project with the person at this computer.
    pub mates: Vec<Mate>,
    pub desk: String,
    /// The desks of the projects that are one with this.
    pub beside: Vec<String>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Mate {
    /// What tells this one from the others.
    pub name: String,
    /// The name they gave themselves, which is likely the one on their commits.
    pub signs_as: String,
    pub records: Records,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Records {
    pub work: Vec<Job>,
    pub notes: Vec<Note>,
}

/// When the records of a project were last written to.
pub type Written = [Option<SystemTime>; 3];

/// `None` where no agent has told anything yet.
pub fn desk(folder: &Path) -> Option<Desk> {
    Desk::of(&Checkout::around(folder)?).filter(|desk| desk.at.is_dir())
}

pub fn written(desk: &Desk) -> Written {
    [desk.journal(), desk.ledger_file(), Others::file(desk)]
        .map(|file| file.metadata().and_then(|meta| meta.modified()).ok())
}

impl Told {
    pub fn of(desk: &Desk) -> Told {
        let ledger = desk.ledger();
        let beside = ledger.joined().into_iter().map(|one| one.desk).collect();
        let mut work = desk.past();
        work.extend(ledger.work);
        Told {
            mine: Records {
                work,
                notes: ledger.notes,
            },
            mates: mates(desk),
            desk: desk.name(),
            beside,
        }
    }

    pub fn drawn(&self) -> Value {
        let mates = self.mates.iter().map(|mate| {
            let mut drawn = mate.records.drawn();
            drawn["name"] = json!(mate.name);
            drawn["known"] = json!(mate.signs_as);
            drawn
        });
        let mut drawn = self.mine.drawn();
        drawn["mates"] = mates.collect();
        drawn["desk"] = json!(self.desk);
        drawn["beside"] = json!(self.beside);
        drawn
    }
}

/// Several computers of one person are one, but for a name that came from a new one: that may be
/// someone else.
fn mates(desk: &Desk) -> Vec<Mate> {
    let others = Others::of(desk).unwrap_or_default();
    let mut mates: BTreeMap<String, Mate> = BTreeMap::new();
    for (id, person) in &others.people {
        let mate = mates.entry(person.called()).or_insert_with(|| Mate {
            name: person.called(),
            signs_as: person.state.name.clone(),
            ..Mate::default()
        });
        let work = person.state.work.iter().map(|shared| job(id, shared));
        mate.records.work.extend(work);
    }
    mates.into_values().collect()
}

fn job(person: &str, shared: &Shared) -> Job {
    Job {
        id: id_of(&[
            person,
            &shared.branch,
            &shared.goal,
            &shared.began.to_string(),
        ]),
        agent: shared.agent.clone(),
        branch: shared.branch.clone(),
        goal: shared.what().to_string(),
        topic: shared.topic.clone(),
        blocked: shared.blocked.clone(),
        state: match shared.stage {
            Progress::Working => Stage::Working,
            Progress::Paused => Stage::Yours,
            Progress::Done => Stage::Done,
        },
        began: shared.began,
        at: shared.at,
        files: shared.files.clone(),
        touched: shared.files.clone(),
        was_seen: true,
        ..Job::default()
    }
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
