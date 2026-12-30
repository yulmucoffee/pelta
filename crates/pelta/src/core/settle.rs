//! What git says became of the work. Nobody has to say that something is finished: its changes are
//! outside the main branch, or in it, or gone.

use super::checkout::Checkout;
use super::git::{self, Pending};
use super::ledger::{Ledger, TURN};
use super::wire::Progress;
use super::work::{State, Work};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// An agent says which file it is about to change, and then its person may be asked first.
const UNTIL_CHANGED: i64 = 10 * 60;
/// An agent may open the first file before it says that it takes something on.
const JUST_BEFORE: i64 = 2 * 60;
const DAY: i64 = 24 * 60 * 60;
/// Ended work stays at hand this long, for whoever asks what became of it.
const AT_HAND: i64 = 3 * DAY;
const PAST: i64 = 90 * DAY;
const UNUSED_NOTE: i64 = 90 * DAY;
/// Longer than a request is shown to whoever was asked.
const REPLY: i64 = 31 * DAY;
const SESSION: i64 = 14 * DAY;
const MOST_FILES: usize = 200;

type Place = (PathBuf, String);

/// Returns the work that ended long enough ago to be put away.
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
        match end(work, somewhere.as_deref()) {
            Some(ended) => {
                work.state = ended;
                if work.ended == 0 {
                    work.ended = now;
                }
                true
            }
            // It changed nothing yet, or its person said no.
            None => {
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

    let (away, here) = std::mem::take(&mut ledger.work)
        .into_iter()
        .partition(|work| work.state.is_over() && now - work.ended >= AT_HAND);
    ledger.work = here;
    ledger.replies.retain(|_, reply| now - reply.at < REPLY);
    ledger.notes.retain(|note| now - note.used < UNUSED_NOTE);
    ledger
        .sessions
        .retain(|_, session| now - session.at < SESSION);
    away
}

/// Adds work to what is past, and lets go of what is too long ago.
pub fn put_away(past: &mut Vec<Work>, away: Vec<Work>, now: i64) {
    past.retain(|work| now - work.ended < PAST && away.iter().all(|new| new.id != work.id));
    past.extend(away);
}

/// What was not committed yet goes to the new branch with whoever makes one, often in the command
/// that commits it.
fn come_along(work: &mut Work) {
    let is_loose = !work.is_committed && !work.files.is_empty();
    let here = Checkout::around(&work.folder).map(|checkout| checkout.branch());
    if let Some(branch) = here.filter(|branch| is_loose && !branch.is_empty()) {
        work.branch = branch;
    }
}

/// `None` where the folder or the branch is gone, and with it the work.
fn pending(folder: &Path, branch: &str) -> Option<Pending> {
    let checkout = Checkout::around(folder)?;
    git::pending(folder, branch, checkout.branch() == branch)
}

/// Which files hold changes of this work outside the main branch. An agent changes many through
/// its shell, so what nobody named counts for whoever was last at work on the branch.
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
        work.made = made(work, &work.folder).unwrap_or_default();
        if work.made.is_empty() {
            return;
        }
    }
    work.uncommitted = uncommitted.len();
    work.is_committed = !committed.is_empty();
    if work.is_committed {
        work.made.clone_from(&left_here.commit);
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

/// The commit that this work's changes went into on its branch.
fn made(work: &Work, folder: &Path) -> Option<String> {
    let first = work.touched.values().min()?;
    let files: Vec<&str> = work.touched.keys().map(String::as_str).collect();
    git::made_since(folder, &work.branch, *first, &files)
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
        let made = match work.made.is_empty() {
            true => made(work, folder),
            false => Some(work.made.clone()),
        };
        work.is_its_own = made
            .is_some_and(|made| git::is_what_landed(folder, &work.branch, &made, &commit, &files));
        work.landed = commit;
        work.ended = at;
        return Some(State::Done);
    }
    let was_meant = work.was_seen && !work.goal.is_empty();
    was_meant.then_some(State::Dropped)
}

fn changed_at(file: &Path) -> i64 {
    std::fs::metadata(file)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |at| at.as_secs() as i64)
}
