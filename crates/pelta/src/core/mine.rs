//! What this person's sessions are doing in a project, each with the files that are not in the
//! main branch yet. Git says which those are, so a change made from a shell counts, and work that
//! was merged is over without anyone saying so.

use super::git::{self, Pending};
use super::records::{Project, Session};
use super::secrets::Secrets;
use super::state::{Stage, Work};
use std::collections::HashMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// Longer ago than this, a session says nothing of what is going on.
const SHOWN: i64 = 3 * 24 * 60 * 60;
/// An agent that was closed in the middle of a turn never says that the turn is over.
pub const TURN: i64 = 2 * 60 * 60;

#[derive(Clone, Copy, PartialEq)]
pub enum Reader {
    /// Everything, with the person's own words where the agent named no goal.
    Me,
    /// Only work that changed something or was given a goal, and none of the person's words.
    Others,
}

impl Session {
    pub fn is_working(&self, now: i64) -> bool {
        self.working && now - self.at < TURN
    }
}

/// Latest first, each with the id of its session.
pub fn work(project: &Project, reader: Reader, now: i64) -> Vec<(String, Work)> {
    let mut sessions: Vec<(&String, &Session)> = project
        .sessions
        .iter()
        .filter(|(_, session)| now - session.at < SHOWN)
        .collect();
    sessions.sort_by_key(|(_, session)| std::cmp::Reverse(session.at));

    let mut branches: HashMap<(&Path, &str), Option<Pending>> = HashMap::new();
    for (_, session) in &sessions {
        branches
            .entry((&session.folder, &session.branch))
            .or_insert_with(|| pending(&session.folder, &session.branch));
    }
    let of_branch = |branch: (&Path, &str)| {
        let mut on_it = sessions.iter().filter(move |(_, session)| {
            (session.folder.as_path(), session.branch.as_str()) == branch
        });
        let first = on_it.clone().next();
        on_it
            .find(|(_, session)| !session.files.is_empty() || !session.goal.is_empty())
            .or(first)
            .map(|(id, _)| *id)
    };
    sessions
        .iter()
        .filter_map(|(id, session)| {
            let branch = (session.folder.as_path(), session.branch.as_str());
            let pending = branches.get(&branch).and_then(Option::as_ref);
            let takes_the_rest = of_branch(branch) == Some(id);
            let work = one(session, pending, takes_the_rest, reader, now)?;
            Some((id.to_string(), work.tidy(now)))
        })
        .collect()
}

/// `None` where the folder or the branch is gone, and with it the work.
pub fn pending(folder: &Path, branch: &str) -> Option<Pending> {
    let checkout = super::checkout::Checkout::around(folder)?;
    git::pending(folder, branch, checkout.branch() == branch)
}

fn one(
    session: &Session,
    pending: Option<&Pending>,
    takes_the_rest: bool,
    reader: Reader,
    now: i64,
) -> Option<Work> {
    let none = Pending::default();
    let left = pending.unwrap_or(&none);
    let is_own = |file: &String| session.files.contains(file);
    let changed_since = |file: &String| {
        !left.untracked.contains(file) && changed_at(&session.folder.join(file)) >= session.began
    };
    let uncommitted: Vec<String> = left
        .uncommitted
        .iter()
        .filter(|file| is_own(file) || (takes_the_rest && changed_since(file)))
        .cloned()
        .collect();
    let committed: Vec<String> = left
        .committed
        .iter()
        .filter(|file| is_own(file) || takes_the_rest)
        .cloned()
        .collect();

    let is_working = session.is_working(now);
    let changed_nothing =
        session.files.is_empty() && uncommitted.is_empty() && committed.is_empty();
    let has_nothing_to_say = changed_nothing && session.goal.is_empty();
    if has_nothing_to_say && (reader == Reader::Others || !is_working) {
        return None;
    }
    let is_over = !changed_nothing && uncommitted.is_empty() && committed.is_empty();
    let asked = session.asked.last().map_or("", |(_, words)| words);
    let goal = match reader {
        Reader::Me => [session.goal.as_str(), asked, &left.subject],
        Reader::Others => [session.goal.as_str(), &left.subject, ""],
    };
    let goal = goal.into_iter().find(|goal| !goal.is_empty());
    let secrets = Secrets::of(&session.folder);
    Some(Work {
        agent: session.agent.clone(),
        branch: session.branch.clone(),
        goal: goal.map(|goal| secrets.hide(goal)).unwrap_or_default(),
        blocked: secrets.hide(&session.blocked),
        stage: match (is_working, is_over) {
            (true, _) => Stage::Working,
            (false, true) => Stage::Finished,
            (false, false) => Stage::Paused,
        },
        began: session.began,
        at: session.at,
        commit: left.commit.clone(),
        committed,
        uncommitted,
        more: 0,
    })
}

fn changed_at(file: &Path) -> i64 {
    std::fs::metadata(file)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |at| at.as_secs() as i64)
}
