use crate::core::checkout::Checkout;
use crate::core::desk::Desk;
use crate::core::open::{Merged, Open, Pull};
use crate::core::team::Others;
use crate::core::wire::{known_as, Shared, Stage as Progress};
use crate::core::work::{id_of, Kind, Note};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

pub use crate::core::work::{State as Stage, Work as Job};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Told {
    pub mine: Records,
    pub mates: Vec<Mate>,
    /// The open pull requests of whoever is signed in to GitHub, from wherever they came.
    pub pulls: Vec<Pull>,
    pub merged: Vec<Pull>,
    pub desk: String,
    pub beside: Vec<String>,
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
    /// By the id of the work: what it is known as, and what it is for.
    pub is_for: BTreeMap<String, [String; 2]>,
}

pub type Written = [Option<SystemTime>; 5];

pub fn desk(folder: &Path) -> Option<Desk> {
    Desk::of(&Checkout::around(folder)?).filter(|desk| desk.at.is_dir())
}

pub fn written(desk: &Desk) -> Written {
    let files = [
        desk.journal(),
        desk.ledger_file(),
        Others::file(desk),
        Open::file(desk),
        Merged::file(desk),
    ];
    files.map(|file| file.metadata().and_then(|meta| meta.modified()).ok())
}

impl Told {
    pub fn of(desk: &Desk) -> Told {
        let ledger = desk.ledger();
        let beside = ledger.joined().into_iter().map(|one| one.desk).collect();
        let is_for = Others::of(desk).map(|others| {
            let work = ledger.work.iter();
            work.map(|work| {
                let known_as = known_as(&others.me, &work.id);
                (work.id.clone(), [known_as, others.is_for(&ledger, work)])
            })
            .collect()
        });
        let mut work = desk.past();
        work.extend(ledger.work);
        let mut pulls = Open::of(desk).pulls;
        pulls.retain(|pull| pull.is_mine);
        Told {
            mine: Records {
                work,
                notes: ledger.notes,
                is_for: is_for.unwrap_or_default(),
            },
            mates: mates(desk),
            pulls,
            merged: Merged::of(desk).pulls,
            desk: desk.name(),
            beside,
        }
    }

    pub fn drawn(&self, face: impl Fn(&str) -> Option<String>) -> Value {
        let mates = self.mates.iter().map(|mate| {
            let mut drawn = mate.records.drawn();
            drawn["name"] = json!(mate.name);
            drawn["face"] = json!(face(&mate.name));
            drawn
        });
        let mut drawn = self.mine.drawn();
        drawn["mates"] = mates.collect();
        drawn["desk"] = json!(self.desk);
        drawn["beside"] = json!(self.beside);
        drawn
    }
}

/// Several computers of one person are one.
fn mates(desk: &Desk) -> Vec<Mate> {
    let others = Others::of(desk).unwrap_or_default();
    let mut mates: BTreeMap<String, Mate> = BTreeMap::new();
    for (id, person) in &others.people {
        let mate = mates
            .entry(person.state.name.clone())
            .or_insert_with(|| Mate {
                name: person.state.name.clone(),
                ..Mate::default()
            });
        for shared in &person.state.work {
            let job = job(id, shared);
            let is_for = (job.id.clone(), [shared.known_as(id), shared.is_for.clone()]);
            mate.records.is_for.extend([is_for]);
            mate.records.work.push(job);
        }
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
        began: shared.began.min(shared.at),
        at: shared.at,
        files: shared.files.clone(),
        touched: shared.files.clone(),
        was_seen: true,
        ..Job::default()
    }
}

impl Records {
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

pub fn is_begun(job: &Job) -> bool {
    !job.is_kept() && (job.was_seen || !job.touched.is_empty())
}
