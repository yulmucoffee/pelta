//! What runs beside an agent that does not wait for it. It brings the ledger of each project the
//! session works in up to date with the journal and with git.

use super::agent::{self, Moment};
use super::checkout::Checkout;
use super::desk::{self, now, Desk};
use super::git;
use super::hook::{self, changed_within, Hook};
use super::issues;
use super::journal::What;
use super::ledger::Ledger;
use super::open;
use super::settle;
use super::share;
use super::work::State;
use std::path::Path;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(10);
/// A journal longer than this is begun anew once all of it is in the ledger.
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
    if at.moment == Moment::Started {
        desk::add_folder(cwd);
        desk::forget_sessions(FORGOTTEN);
        open::begin(cwd);
    }
    if let Moment::Ran { took, .. } = at.moment {
        let hook = Hook {
            agent,
            session: at.session,
            cwd,
        };
        let _ = find_changes(&hook, took);
    }
    let desks = Desk::at_hand(at.session, cwd);
    for desk in &desks {
        let _ = tend(desk, Duration::ZERO);
    }
    share::beside(&at.moment, &desks);
    issues::beside(&desks);
    open::beside(&desks);
}

/// Files that a command changed without naming them, by a script of its own or a pattern. They are
/// this session's unless another one said that it is at them.
fn find_changes(hook: &Hook, took: Duration) -> Option<()> {
    // Only git can say, and by then it may be a while since the command ended.
    let began = Instant::now();
    let checkout = Checkout::around(hook.cwd)?;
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
    let line = hook.line(Some(&checkout), What::Touching(changed));
    desk.add(&line).ok()
}

/// One tends and one waits. A third would only repeat what the waiting one will do, so it stands in
/// that line no longer than its patience.
fn tend(desk: &Desk, patience: Duration) -> Result<(), String> {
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
        if std::fs::remove_file(desk.journal()).is_ok() {
            ledger.read_to = 0;
        }
    }
    desk.keep(&ledger)
}

/// The ledger as it is right now, git asked. Kept if it can be: an agent's sandbox may not let
/// its commands write here.
pub fn look(desk: &Desk) -> Ledger {
    if tend(desk, PATIENCE).is_ok() {
        return desk.ledger();
    }
    let mut ledger = desk.caught_up(true);
    settle::settle(&mut ledger, now());
    ledger
}
