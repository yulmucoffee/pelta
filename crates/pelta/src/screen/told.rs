use crate::core::checkout::Checkout;
use crate::core::desk::Desk;
use crate::core::journal::{self, What};
use crate::core::open::{Ended, Open, Pull};
use crate::core::team::Others;
use crate::core::wire::{known_as, Shared, Stage as Progress};
use crate::core::work::{id_of, Kind, Note};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

pub use crate::core::work::{State as Stage, Work as Job};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Told {
    pub mine: Records,
    pub mates: Vec<Mate>,
    /// The open pull requests of whoever is signed in to GitHub, from wherever they came.
    pub pulls: Vec<Pull>,
    pub ended: Vec<Pull>,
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
    /// By the id of the work.
    pub steps: BTreeMap<String, Vec<Step>>,
}

/// Something that was done in the course of a piece of work.
#[derive(Clone, PartialEq, Debug)]
pub struct Step {
    pub at: i64,
    pub did: Did,
    /// The files, the command, or the title.
    pub what: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Did {
    Edit,
    Commit,
    Pass,
    Fail,
}

/// Edits this close to each other are one step.
const AT_ONCE: i64 = 5 * 60;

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
        Ended::file(desk),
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
        let steps = steps(desk, &work);
        let mut pulls = Open::of(desk).pulls;
        pulls.retain(|pull| pull.is_mine);
        let mut ended = Ended::of(desk).pulls;
        tell_once(pulls.iter_mut().chain(&mut ended).collect());
        Told {
            mine: Records {
                work,
                notes: ledger.notes,
                is_for: is_for.unwrap_or_default(),
                steps,
            },
            mates: mates(desk),
            pulls,
            ended,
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

/// One that goes on from another on GitHub has the commits of that one too. They were made once.
fn tell_once(mut pulls: Vec<&mut Pull>) {
    pulls.sort_unstable_by_key(|pull| pull.number);
    let mut told = HashSet::new();
    for pull in pulls {
        pull.worked.retain(|made| told.insert(made.clone()));
    }
}

fn steps(desk: &Desk, work: &[Job]) -> BTreeMap<String, Vec<Step>> {
    let mut steps: BTreeMap<String, Vec<Step>> = BTreeMap::new();
    let files = [desk.journal_before(), desk.journal()];
    for line in files.iter().flat_map(|file| journal::read(file, 0, true).0) {
        let (did, what) = match line.what {
            What::Touching(files) | What::Found(files) => (Did::Edit, files),
            What::Ran {
                command, passed, ..
            } => match passed {
                true => (Did::Pass, vec![command]),
                false => (Did::Fail, vec![command]),
            },
            _ => continue,
        };
        // A session goes from one piece of work to the next, and work from one session to another.
        let is_then = |job: &&Job| job.began <= line.at && line.at <= job.at.max(job.ended);
        let is_its = |job: &&Job| job.session == line.session;
        let is_there = |job: &&Job| !line.branch.is_empty() && job.branch == line.branch;
        let then = || work.iter().filter(is_then);
        let job = then().filter(is_its).max_by_key(|job| job.began);
        let Some(job) = job.or_else(|| then().filter(is_there).max_by_key(|job| job.began)) else {
            continue;
        };
        let of_it = steps.entry(job.id.clone()).or_default();
        match of_it.last_mut() {
            Some(last) if did == Did::Edit && last.did == did && line.at - last.at < AT_ONCE => {
                let new = what.into_iter().filter(|file| !last.what.contains(file));
                let new: Vec<String> = new.collect();
                last.what.extend(new);
            }
            _ => of_it.push(Step {
                at: line.at,
                did,
                what,
            }),
        }
    }
    steps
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::open::Made;

    #[test]
    fn a_pull_request_that_goes_on_from_another_is_not_told_as_the_work_of_both() {
        let made = |at, title: &str| Made {
            at,
            title: title.to_string(),
            took: String::new(),
        };
        let pull = |number, worked: &[Made]| {
            let mut pull = Pull::default();
            pull.number = number;
            pull.worked = worked.to_vec();
            pull
        };
        let (first, next) = (made(1, "Draw lines"), made(2, "Bend lines"));
        let mut later = pull(100, &[first.clone(), next.clone()]);
        let mut earlier = pull(94, std::slice::from_ref(&first));
        tell_once(vec![&mut later, &mut earlier]);
        assert_eq!((earlier.worked, later.worked), (vec![first], vec![next]));
    }
}
