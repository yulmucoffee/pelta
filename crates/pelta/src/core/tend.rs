use super::agent::{self, Moment};
use super::altered;
use super::checkout::Checkout;
use super::desk::{self, now, Desk};
use super::git;
use super::hook::{self, changed_within, Hook};
use super::issues;
use super::journal::What;
use super::ledger::Ledger;
use super::newest;
use super::open;
use super::settle;
use super::share;
use super::work::State;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(10);
const LONG: u64 = 512 * 1024;
const FORGOTTEN: Duration = Duration::from_secs(14 * 24 * 60 * 60);

pub fn beside(id: &str, event: &str) {
    let (Some(agent), Some(input)) = (agent::hooked(id), hook::input()) else {
        return;
    };
    let Some(at) = agent.read(event, &input) else {
        return;
    };
    let cwd = Path::new(at.cwd);
    desk::hear(agent.id());
    let mut folders = vec![cwd.to_path_buf()];
    if agent.is_on_a_passing_computer() && Checkout::around(cwd).is_none() {
        // Such a session begins above the projects it was given, and nothing else lies there.
        folders.extend(beneath(cwd));
    }
    if at.moment == Moment::Started {
        desk::forget_sessions(FORGOTTEN);
        for folder in &folders {
            desk::add_folder(folder);
            open::begin(folder);
        }
    }
    if let Moment::Ran { line, took, .. } = at.moment {
        let hook = Hook::of(agent, &at);
        let _ = find_changes(&hook, line, took);
    }
    let mut desks = Desk::of_session(at.session);
    for desk in folders.iter().filter_map(|folder| Desk::around(folder)) {
        if desk.at.is_dir() && !desks.contains(&desk) {
            desks.push(desk);
        }
    }
    for desk in &desks {
        if at.moment == Moment::Compacted {
            let _ = desk.add(&Hook::of(agent, &at).line(None, What::Compacted));
        }
        let _ = tend(desk, Duration::ZERO, at.session);
    }
    share::beside(&at.moment, &desks);
    issues::beside(&desks);
    open::beside(&desks);
    if at.moment == Moment::Started {
        newest::look();
    }
}

fn beneath(folder: &Path) -> impl Iterator<Item = PathBuf> {
    let inside = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let inside = inside.map(|one| one.path());
    inside.filter(|one| one.join(".git").exists())
}

/// They are this session's unless another one said that it is at them.
fn find_changes(hook: &Hook, line: &str, took: Duration) -> Option<()> {
    // Only git can say, and by then it may be a while since the command ended.
    let (at, began) = (now(), Instant::now());
    let checkout = hook::checkout_of(line, hook.cwd)?;
    let desk = Desk::of(&checkout)?;
    let pending = git::pending(&checkout.folder, &checkout.branch(), true)?;
    let ledger = desk.ledger();
    let is_taken = |file: &String| {
        let mut at_work = ledger
            .work
            .iter()
            .filter(|work| work.state == State::Working);
        at_work.any(|work| work.files.contains_key(file))
            || ledger.may_be_of_another(hook.session, file, now(), took)
    };
    let took = took + began.elapsed();
    let changed: Vec<String> = pending
        .uncommitted
        .into_iter()
        .filter(|file| !pending.untracked.contains(file) && !is_taken(file))
        .filter(|file| changed_within(&checkout.folder.join(file), took))
        .collect();
    if changed.is_empty() {
        return None;
    }
    let mut found = hook.at_files(&ledger, &checkout, What::Found(changed));
    found.at = at;
    desk.add(&found).ok()
}

/// One tends and one waits. A third would only repeat what the waiting one will do, so it stands in
/// that line no longer than its patience.
fn tend(desk: &Desk, patience: Duration, session: &str) -> Result<(), String> {
    let next = desk.alone("next", patience)?;
    let _tending = desk.alone("tending", PATIENCE)?;
    drop(next);
    let mut ledger = desk.caught_up(true);
    let away = settle::settle(&mut ledger, now());
    if !away.is_empty() {
        let mut past = desk.past();
        settle::put_away(&mut past, away, now());
        desk.keep_past(&past)?;
    }
    let is_long = ledger.read_to > LONG
        && std::fs::metadata(desk.journal()).is_ok_and(|meta| meta.len() == ledger.read_to);
    if is_long {
        // Whoever still has the old one open adds to it after this. What git can see is found anyway.
        if std::fs::rename(desk.journal(), desk.journal_before()).is_ok() {
            ledger.read_to = 0;
        }
    }
    desk.keep(&ledger)?;
    altered::look(desk, &ledger, session);
    Ok(())
}

/// Kept if it can be: an agent's sandbox may not let its commands write here.
pub fn look(desk: &Desk) -> Ledger {
    if tend(desk, PATIENCE, "").is_ok() {
        return desk.ledger();
    }
    let mut ledger = desk.caught_up(true);
    settle::settle(&mut ledger, now());
    ledger
}
