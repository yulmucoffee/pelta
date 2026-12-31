//! What git says became of the work. Nobody has to say that something is finished: its changes are
//! outside the main branch, or in it, or gone.

use super::checkout::Checkout;
use super::git::{self, Made, Pending};
use super::ledger::{Ledger, TURN};
use super::wire::Progress;
use super::work::{Kind, State, Work};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// An agent says which file it is about to change, and then its person may be asked first.
const UNTIL_CHANGED: i64 = 10 * 60;
/// An agent may open the first file before it says that it takes something on.
const JUST_BEFORE: i64 = 2 * 60;
const DAY: i64 = 24 * 60 * 60;
const AT_HAND: i64 = 3 * DAY;
const PAST: i64 = 90 * DAY;
const UNUSED_NOTE: i64 = 90 * DAY;
const REPLY: i64 = 31 * DAY;
const SESSION: i64 = 14 * DAY;
const MOST_FILES: usize = 200;

type Place = (PathBuf, String);

pub fn settle(ledger: &mut Ledger, now: i64) -> Vec<Work> {
    let mut places: HashMap<Place, Option<Pending>> = HashMap::new();
    let mut latest: HashMap<Place, (i64, String)> = HashMap::new();
    for work in ledger.work.iter_mut().filter(|work| work.is_under_way()) {
        come_along(work);
        let place = (work.folder.clone(), work.branch.clone());
        places
            .entry(place.clone())
            .or_insert_with(|| pending(&work.folder, &work.branch));
        let last = latest.entry(place).or_default();
        if (work.at, &work.id) >= (last.0, &last.1) {
            *last = (work.at, work.id.clone());
        }
    }
    let somewhere = ledger
        .work
        .iter()
        .map(|work| work.folder.clone())
        .find(|folder| Checkout::around(folder).is_some() && folder.is_dir());

    ledger.work.retain_mut(|work| {
        if !work.is_under_way() {
            return true;
        }
        let place = (work.folder.clone(), work.branch.clone());
        let takes_the_rest = latest.get(&place).is_some_and(|(_, id)| *id == work.id);
        let left = places.get(&place).and_then(Option::as_ref);
        look(work, left, takes_the_rest, now);
        if work.state == State::Working && now - work.at >= TURN {
            work.state = State::Yours;
        }
        if !work.files.is_empty() {
            return true;
        }
        let ended = end(work, somewhere.as_deref());
        if ended != Some(State::Done) && is_put_away(work) {
            return true;
        }
        match ended {
            Some(ended) => {
                work.state = ended;
                if work.ended == 0 {
                    work.ended = now;
                }
                true
            }
            // It changed nothing yet, or its person said no.
            None => {
                // It was taken back. What is committed after that is not this change.
                if std::mem::take(&mut work.was_seen) {
                    work.touched.clear();
                }
                now - work.at
                    < if work.goal.is_empty() {
                        UNTIL_CHANGED
                    } else {
                        DAY
                    }
            }
        }
    });

    let over: BTreeSet<String> = ledger
        .work
        .iter()
        .filter(|work| work.state.is_over())
        .map(|work| work.id.clone())
        .collect();
    let known: BTreeSet<String> = ledger.work.iter().map(|work| work.id.clone()).collect();
    for work in &mut ledger.work {
        if work.state == State::Waiting
            && (over.contains(&work.after) || !known.contains(&work.after))
        {
            work.state = State::Later;
        }
    }

    for reply in ledger.replies.values_mut() {
        let mut done = ledger.work.iter().filter(|work| work.is_its_own);
        // The session may have been at the work before it took this on as well.
        let is_what_was_asked = |work: &Work| {
            let mut touched = work.touched.values();
            touched.any(|since| *since + JUST_BEFORE >= reply.at)
        };
        if let Some(work) = done.find(|work| work.id == reply.work) {
            if reply.stage == Progress::Taken && is_what_was_asked(work) {
                reply.stage = Progress::Answered;
                reply.at = work.ended;
            }
        }
    }

    // What came of it is asked for once more when that begins.
    let kept = ledger.work.iter().filter(|work| work.is_kept());
    let waited_for: BTreeSet<String> = kept.map(|work| work.after.clone()).collect();
    let (away, here) = std::mem::take(&mut ledger.work)
        .into_iter()
        .partition(|work| {
            let is_waited_for = waited_for.contains(&work.id);
            work.state.is_over() && now - work.ended >= AT_HAND && !is_waited_for
        });
    ledger.work = here;
    ledger.replies.retain(|_, reply| now - reply.at < REPLY);
    // What a person said holds until a person says otherwise.
    ledger
        .notes
        .retain(|note| note.kind == Kind::Rule || now - note.used < UNUSED_NOTE);
    place_notes(ledger, somewhere.as_deref());
    ledger
        .sessions
        .retain(|_, session| now - session.at < SESSION);
    away
}

/// What a note names is looked for once, where it was said, when its files are known.
fn place_notes(ledger: &mut Ledger, somewhere: Option<&Path>) {
    let work = &ledger.work;
    let unplaced = ledger.notes.iter_mut().filter(|note| !note.is_placed);
    for note in unplaced.filter(|note| !note.files.is_empty() && !note.names.is_empty()) {
        let of_it = work.iter().find(|work| work.id == note.work);
        let Some(folder) = of_it.map(|work| work.folder.as_path()).or(somewhere) else {
            continue;
        };
        note.held = note.held_in(folder);
        note.is_placed = true;
    }
}

pub fn put_away(past: &mut Vec<Work>, away: Vec<Work>, now: i64) {
    past.retain(|work| now - work.ended < PAST && away.iter().all(|new| new.id != work.id));
    past.extend(away);
}

/// What was not committed yet goes to the new branch with whoever makes one, often in the command
/// that commits it. A branch that was only looked at has none of it.
fn come_along(work: &mut Work) {
    let is_loose = !work.is_committed && !work.files.is_empty();
    let here = Checkout::around(&work.folder).map(|checkout| checkout.branch());
    let is_new = |here: &String| is_loose && !here.is_empty() && *here != work.branch;
    let Some(here) = here.filter(is_new) else {
        return;
    };
    let is_there = |file: &String| work.files.contains_key(file);
    let came = git::pending(&work.folder, &here, true)
        .is_some_and(|pending| pending.uncommitted.iter().any(is_there));
    if came || made(work, &work.folder, &here).is_some() {
        work.branch = here;
    }
}

fn pending(folder: &Path, branch: &str) -> Option<Pending> {
    let checkout = Checkout::around(folder)?;
    git::pending(folder, branch, checkout.branch() == branch)
}

/// An agent changes many through its shell, so what nobody named counts for whoever was last at
/// work on the branch.
fn look(work: &mut Work, left: Option<&Pending>, takes_the_rest: bool, now: i64) {
    let none = Pending::default();
    let left_here = left.unwrap_or(&none);
    let is_new_since = |file: &String| {
        let at = changed_at(&work.folder.join(file));
        // What changed after its turn was over is someone else's doing.
        let is_in_its_time = work.state == State::Working || at <= work.at;
        !left_here.untracked.contains(file) && at >= work.began && is_in_its_time
    };
    let uncommitted: BTreeSet<&String> = left_here
        .uncommitted
        .iter()
        .filter(|file| work.touched.contains_key(*file) || (takes_the_rest && is_new_since(file)))
        .collect();
    let committed = left_here
        .committed
        .iter()
        .filter(|file| work.touched.contains_key(*file) || (takes_the_rest && work.was_seen))
        .collect::<BTreeSet<_>>();

    let mut files: BTreeMap<String, i64> = BTreeMap::new();
    for file in uncommitted.iter().chain(&committed).take(MOST_FILES) {
        let since = work.files.get(*file).or(work.touched.get(*file));
        files.insert(file.to_string(), since.copied().unwrap_or(work.at));
    }
    let is_changed = !files.is_empty();
    if !is_changed && !work.was_seen && left.is_some() && now - work.at < UNTIL_CHANGED {
        // One command may change a file, commit it and push it.
        match newly_made(work, left_here) {
            Some(made) => work.made = made,
            None => return,
        }
    }
    work.uncommitted = uncommitted.len();
    work.is_committed = !committed.is_empty();
    if let Some(made) = newly_made(work, left_here) {
        work.made = made;
    }
    if work.left_at != work.at || uncommitted.is_empty() {
        let loose: Vec<&str> = uncommitted.iter().map(|file| file.as_str()).collect();
        work.left = git::contents(&work.folder, &loose);
        work.left_at = work.at;
    }
    if is_changed {
        work.was_seen = true;
        work.tip.clone_from(&left_here.commit);
        // What the shell changed is this work's too, wherever it is found later.
        for (file, since) in &files {
            work.touched.entry(file.clone()).or_insert(*since);
        }
    }
    work.files = files;
    work.unseen.clear();
}

fn newly_made(work: &mut Work, left_here: &Pending) -> Option<String> {
    let here = (left_here.commit.clone(), work.touched.len());
    if std::mem::replace(&mut work.looked_at, here.clone()) == here {
        return None;
    }
    made(work, &work.folder, &work.branch)
}

/// One made while no agent was at it may hold something else, so it has to have what was left
/// there.
fn made(work: &Work, folder: &Path, branch: &str) -> Option<String> {
    let first = work.touched.values().min()?;
    let files: Vec<&str> = work.touched.keys().map(String::as_str).collect();
    let made = git::made_since(folder, branch, *first, &files);
    let is_this = |made: &Made| {
        let is_as_left = |(file, blob): (&String, &String)| work.left.get(file) == Some(blob);
        let is_at_work = work.state == State::Working || made.at <= work.at;
        (is_at_work && made.at >= work.resumed) || made.files.iter().all(is_as_left)
    };
    made.into_iter().find(is_this).map(|made| made.commit)
}

fn end(work: &mut Work, somewhere: Option<&Path>) -> Option<State> {
    if work.touched.is_empty() {
        return None;
    }
    let folder = match work.folder.is_dir() {
        true => &work.folder,
        false => somewhere?,
    };
    let files: Vec<&str> = work.touched.keys().map(String::as_str).collect();
    if let Some((commit, at)) = git::landed(folder, &work.branch, work.began, &files) {
        work.is_its_own = !work.made.is_empty()
            && git::is_what_landed(folder, &work.branch, &work.made, &commit, &files);
        work.landed = commit;
        work.ended = at;
        return Some(State::Done);
    }
    let was_meant = work.was_seen && !work.goal.is_empty();
    was_meant.then_some(State::Dropped)
}

/// What `git stash` holds was not taken back, and comes back as it went.
fn is_put_away(work: &Work) -> bool {
    let files: Vec<&str> = work.touched.keys().map(String::as_str).collect();
    work.was_seen && git::is_put_away(&work.folder, work.began, &files)
}

fn changed_at(file: &Path) -> i64 {
    std::fs::metadata(file)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |at| at.as_secs() as i64)
}
