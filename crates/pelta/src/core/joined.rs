//! Repositories that are one project to their person. What a change is for is noted in each of them
//! that it went through, and a rule given in one is told in the others. Which of them belong
//! together stays on this computer, and turns no sharing on.

use super::checkout::Checkout;
use super::commands;
use super::desk::{now, Desk};
use super::journal::{Line, What};
use super::ledger::Ledger;
use super::nearby;
use super::share;
use super::text::one_line;
use super::wire::NAME;
use super::work::{State, Work};
use super::{cannot, Outcome};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How many of them are looked at before a change.
const MOST: usize = 12;

/// Another repository, by the folder its records are in and the name its person knows.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Beside {
    pub desk: String,
    pub name: String,
}

impl Beside {
    fn of(desk: &Desk, folder: &Path) -> Beside {
        Beside {
            desk: desk.name(),
            name: name_of(folder),
        }
    }
}

/// A worktree goes by the name of its repository.
pub fn name_of(folder: &Path) -> String {
    let shared = Checkout::around(folder).map(|checkout| checkout.shared);
    let shared = shared.filter(|shared| shared.ends_with(".git"));
    let folder = shared.as_deref().and_then(Path::parent).unwrap_or(folder);
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    one_line(&name, NAME)
}

/// What a session is at in each project it works in.
fn at_hand(session: &str) -> Vec<(Desk, Work)> {
    let desks = Desk::of_session(session).into_iter();
    desks
        .filter_map(|desk| {
            let work = desk.ledger().work_of(session).cloned()?;
            Some((desk, work))
        })
        .collect()
}

/// The checkout that something said here is about, with the projects it names found. Agents that work
/// in several are often started in the folder around them, which is none itself.
pub fn placed(cwd: &Path, sessions: &[String], said: What) -> Result<(Checkout, What), Outcome> {
    let here = Checkout::around(cwd);
    match said {
        What::Joined(named) => {
            let (here, named) = all_named(here, cwd, &named)?;
            let mut all = vec![of(&here)?];
            add_new(&mut all, named);
            if all.len() == 1 {
                return Err(cannot(
                    "that is one repository alone",
                    "pelta learned --together <folder of the other>",
                ));
            }
            for one in all.clone() {
                let desk = Desk::named(&one.desk);
                add_new(
                    &mut all,
                    desk.map_or(Vec::new(), |desk| desk.ledger().joined()),
                );
            }
            Ok((here, What::Joined(all)))
        }
        What::Parted(named) => {
            let (here, named) = all_named(here, cwd, &named)?;
            Ok((here, What::Parted(named)))
        }
        What::Goal { ref goal, .. } => {
            let here = match here {
                Some(here) => here,
                None => at_work(sessions, goal)?,
            };
            Ok((here, said))
        }
        said => Ok((here.ok_or_else(commands::not_here)?, said)),
    }
}

/// Where a goal belongs that was said in no repository: to what was changed last. Where teammates
/// would read it, that is no guess to make unless all of the session's work is for it.
fn at_work(sessions: &[String], goal: &str) -> Result<Checkout, Outcome> {
    let all = sessions.iter().flat_map(|session| at_hand(session));
    let all: Vec<(Desk, Work)> = all.collect();
    // Said by a hook and then by the command itself, it is of the same work both times.
    let last = all
        .iter()
        .max_by_key(|(_, work)| (work.goal.is_empty(), !work.blocked.is_empty(), work.at));
    let is_for_it = |work: &Work| match work.goal.as_str() {
        "" => is_changed_now(work),
        own => own == goal,
    };
    let is_sure = all.iter().all(|(_, work)| is_for_it(work))
        || !all.iter().any(|(desk, _)| share::is_on(desk));
    if !is_sure {
        return Err(cannot(
            "this could be for another project than the one your person shares, where teammates would read it",
            "cd into the project it is for, then the same command",
        ));
    }
    let folder = last.map(|(_, work)| work.folder.as_path());
    folder
        .and_then(Checkout::around)
        .ok_or_else(commands::not_here)
}

fn add_new(all: &mut Vec<Beside>, more: Vec<Beside>) {
    for one in more {
        if all.iter().all(|known| known.desk != one.desk) {
            all.push(one);
        }
    }
}

fn of(checkout: &Checkout) -> Result<Beside, Outcome> {
    let desk = Desk::of(checkout).ok_or_else(commands::no_home)?;
    Ok(Beside::of(&desk, &checkout.folder))
}

fn all_named(
    here: Option<Checkout>,
    cwd: &Path,
    named: &[Beside],
) -> Result<(Checkout, Vec<Beside>), Outcome> {
    let mut found = Vec::new();
    for one in named {
        let checkout = find(here.as_ref(), cwd, &one.name).ok_or_else(|| {
            cannot(
                &format!("no repository {} is known here", one_line(&one.name, NAME)),
                "the same with the path of its folder",
            )
        })?;
        found.push(checkout);
    }
    let named = found.iter().map(of).collect::<Result<_, _>>()?;
    let first = found.into_iter().next();
    let here = here.or(first).ok_or_else(commands::not_here)?;
    Ok((here, named))
}

/// By its path, or by its name where only one has it.
fn find(here: Option<&Checkout>, cwd: &Path, name: &str) -> Option<Checkout> {
    if let Some(here) = here.filter(|_| name == ".") {
        return Some(here.clone());
    }
    let beside = here.and_then(|here| here.folder.parent());
    let mut folders = [Some(cwd), beside].into_iter().flatten();
    let is_one = |folder: &PathBuf| folder.join(".git").exists();
    if let Some(at) = folders.find_map(|at| Some(at.join(name)).filter(is_one)) {
        return Checkout::around(&at);
    }
    let mut known = nearby::checkouts().into_iter().filter(|checkout| {
        let folder = checkout.folder.file_name();
        folder.is_some_and(|folder| folder.eq_ignore_ascii_case(name))
    });
    known.next().filter(|_| known.next().is_none())
}

/// Adds what was said to the journal of its project, and to those of the others that it bears on.
pub fn note(
    desk: &Desk,
    checkout: &Checkout,
    agent: &str,
    session: &str,
    said: What,
) -> Result<(), String> {
    let add = |said| commands::note(desk, checkout, agent, session, said);
    let here = Beside::of(desk, &checkout.folder);
    match said {
        What::Goal {
            goal,
            topic,
            blocked,
            ..
        } => {
            let others = of_the_same(desk, session, &goal, &topic);
            // First, since what teammates are told goes by which others there are.
            let mut all = vec![here];
            all.extend(
                others
                    .iter()
                    .map(|(desk, work)| Beside::of(desk, &work.folder)),
            );
            join(&all, true)?;
            for (other, work) in &others {
                let first = |own: &str, said: &str| match own {
                    "" => said.to_string(),
                    own => own.to_string(),
                };
                let is_known = work.is_across && !work.goal.is_empty();
                if let Some(there) = Checkout::around(&work.folder).filter(|_| !is_known) {
                    let said = What::Goal {
                        goal: first(&work.goal, &goal),
                        topic: first(&work.topic, &topic),
                        blocked: None,
                        is_across: true,
                    };
                    commands::note(other, &there, agent, session, said)?;
                }
            }
            add(What::Goal {
                goal,
                topic,
                blocked,
                is_across: !others.is_empty(),
            })
        }
        What::Brought {
            ref id, ref from, ..
        } => {
            let there = Desk::named(&from.desk).ok_or("this computer names no home folder")?;
            let (id, from) = (id.clone(), from.clone());
            // The rules given there hold for it. Those of this project say nothing there yet: whoever
            // began this may work in a repository that the person does not trust.
            stand_by(&here, std::slice::from_ref(&from), true)?;
            add(said)?;
            there.add(&line(What::Moved(id)))
        }
        What::Joined(all) => join(&all, false),
        What::Parted(named) => part(&here, &named),
        What::Unlearned(id) => {
            for (one, there) in ledgers(&desk.ledger().joined()) {
                // One that was joined from here alone has not let this one in.
                let is_known =
                    there.is_one_with(&here) && there.notes.iter().any(|note| note.id == id);
                if let Some(there) = Desk::named(&one.desk).filter(|_| is_known) {
                    there.add(&line(What::Unlearned(id.clone())))?;
                }
            }
            add(What::Unlearned(id))
        }
        said => add(said),
    }
}

/// The other work of this session that a goal said now is for as well: what was changed in the same
/// turn and has none yet, and what it said the same of.
fn of_the_same(here: &Desk, session: &str, goal: &str, topic: &str) -> Vec<(Desk, Work)> {
    let is_the_same = |work: &Work| match work.goal.as_str() {
        "" => is_changed_now(work),
        own => own == goal || (!topic.is_empty() && work.topic == topic),
    };
    let known = here.ledger().beside;
    let is_apart = |desk: &Desk| known.get(&desk.name()).is_some_and(|other| !other.is_one);
    let mut all = at_hand(session);
    all.retain(|(desk, work)| {
        desk != here && !is_apart(desk) && !goal.is_empty() && is_the_same(work)
    });
    all
}

/// Whatever its person says, a session is at all of its work again. Only what it does in one moves
/// that on from there.
fn is_changed_now(work: &Work) -> bool {
    work.state == State::Working && !work.files.is_empty() && work.at > work.resumed
}

/// What was changed in one turn was for one thing, also where the agent never said for what.
pub fn changed_together(session: &str) {
    let mut all = at_hand(session);
    all.retain(|(_, work)| work.goal.is_empty() && is_changed_now(work));
    let all = all
        .iter()
        .map(|(desk, work)| Beside::of(desk, &work.folder));
    let _ = join(&all.collect::<Vec<_>>(), true);
}

fn line(what: What) -> Line {
    Line {
        at: now(),
        what,
        ..Line::default()
    }
}

/// Every two of them are one project from now on. Where that only shows from the work, the person's
/// word that two are not comes first.
fn join(all: &[Beside], is_a_guess: bool) -> Result<(), String> {
    all.iter()
        .try_for_each(|one| stand_by(one, all, is_a_guess))
}

fn stand_by(one: &Beside, all: &[Beside], is_a_guess: bool) -> Result<(), String> {
    let Some(desk) = Desk::named(&one.desk) else {
        return Ok(());
    };
    let known = desk.ledger().beside;
    let mut others: Vec<Beside> = Vec::new();
    for other in all.iter().filter(|other| other.desk != one.desk) {
        let is_new = match known.get(&other.desk) {
            Some(standing) => !standing.is_one && !is_a_guess,
            None => true,
        };
        if is_new && !others.contains(other) {
            others.push(other.clone());
        }
    }
    match others.is_empty() {
        true => Ok(()),
        false => desk.add(&line(What::Joined(others))),
    }
}

/// Each that is named is a project of its own again.
fn part(here: &Beside, named: &[Beside]) -> Result<(), String> {
    for one in named {
        let Some(desk) = Desk::named(&one.desk) else {
            continue;
        };
        let mut others = desk.ledger().joined();
        others.push(here.clone());
        others.extend(named.iter().cloned());
        others.retain(|other| other.desk != one.desk);
        for other in &others {
            if let Some(there) = Desk::named(&other.desk) {
                there.add(&line(What::Parted(vec![one.clone()])))?;
            }
        }
        if !others.is_empty() {
            desk.add(&line(What::Parted(others)))?;
        }
    }
    Ok(())
}

/// Something kept for later in another project, as it is begun in this one. `None` where no project
/// has it.
pub fn brought(id: &str) -> Option<Result<What, Outcome>> {
    let (desk, ledger) = Desk::all().into_iter().find_map(|desk| {
        let ledger = desk.ledger();
        let is_there = ledger.find(id).is_some_and(|work| !work.state.is_over());
        is_there.then_some((desk, ledger))
    })?;
    let work = ledger.find(id)?;
    let can_move = work.is_kept()
        && work.to.is_empty()
        && work.issue == 0
        && work.after.is_empty()
        && ledger.waiting_for(id) == 0;
    if !can_move {
        return Some(Err(cannot(
            &format!("{id} belongs to another project"),
            &format!("cd \"{}\" && pelta later start {id}", work.folder.display()),
        )));
    }
    Some(Ok(What::Brought {
        id: id.to_string(),
        goal: work.goal.clone(),
        topic: work.topic.clone(),
        priority: work.priority,
        from: Beside::of(&desk, &work.folder),
    }))
}

/// What is known in the projects that are one with this.
pub fn ledgers(beside: &[Beside]) -> impl Iterator<Item = (&Beside, Ledger)> {
    let some = beside.iter().take(MOST);
    some.filter_map(|one| Some((one, Desk::named(&one.desk)?.ledger())))
}

/// The repository beside this that has this note still.
pub fn still_told(ledger: &Ledger, id: &str) -> Option<String> {
    let beside = ledger.joined();
    let mut all = ledgers(&beside);
    let (one, _) = all.find(|(_, there)| there.notes.iter().any(|note| note.id == id))?;
    Some(one.name.clone())
}

/// A rule that is of use elsewhere is not forgotten where it was given.
pub fn was_used(one: &Beside, told: String) {
    if let Some(desk) = Desk::named(&one.desk) {
        let _ = desk.add(&Line {
            told: vec![told],
            ..line(What::Told)
        });
    }
}
