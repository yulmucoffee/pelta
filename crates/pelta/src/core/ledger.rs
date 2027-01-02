//! Only rules that need no git are here, so a hook can bring an older ledger up to this moment
//! itself.

use super::check::known_by;
use super::issues;
use super::joined::Beside;
use super::journal::{Line, What};
use super::say::NOTE;
use super::team::is_number;
use super::wire::{HandedOver, Progress};
use super::work::{code_names, id_of, is_id, AskedIn, Check, Kind, Note, State, Work, MERGED};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

/// An agent that was closed in the middle of a turn never says that the turn is over.
pub const TURN: i64 = 2 * 60 * 60;
const AT_ONCE: i64 = 2;
const MOST_FILES: usize = 300;
const MOST_FAILED: usize = 12;
/// A note is about a few files. One from work that changed many would be told everywhere.
const FILES_OF_NOTE: usize = 12;
const MOST_TOLD: usize = 200;
/// What fails now and passes much later was another matter.
const SAME_MATTER: i64 = 2 * 60 * 60;

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Ledger {
    pub read_to: u64,
    pub work: Vec<Work>,
    pub notes: Vec<Note>,
    /// What was taken out, and when: a teammate's agent may still keep the same line.
    pub dropped: BTreeMap<String, i64>,
    pub sessions: BTreeMap<String, Session>,
    pub replies: BTreeMap<String, Reply>,
    pub beside: BTreeMap<String, Standing>,
    pub parts: Vec<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Standing {
    pub name: String,
    pub is_one: bool,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Reply {
    pub stage: Progress,
    pub answer: String,
    pub at: i64,
    pub work: String,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Session {
    pub agent: String,
    pub model: String,
    pub at: i64,
    /// Its turn is over, and nothing came after that.
    pub is_at_rest: bool,
    pub conversation: PathBuf,
    pub work: String,
    /// From when on what its person says is about that work.
    pub asked_since: i64,
    pub took_over: Option<TookOver>,
    /// Since its person last spoke, or since it took over what another left off.
    pub touched: BTreeSet<String>,
    pub told: Vec<String>,
    pub failed: Vec<Failed>,
    pub got_over: String,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct TookOver {
    pub agent: String,
    pub model: String,
    pub session: String,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Failed {
    pub command: String,
    pub error: String,
    pub times: usize,
    pub at: i64,
    pub changed_work: bool,
    pub changed_tests: bool,
}

impl Failed {
    /// A pass that came of changing the tests alone is no success.
    pub fn is_worth_a_note(&self) -> bool {
        self.changed_work || !self.changed_tests
    }
}

impl Ledger {
    pub fn work_of(&self, session: &str) -> Option<&Work> {
        let id = &self.sessions.get(session)?.work;
        self.work
            .iter()
            .find(|work| work.id == *id && work.is_on(session))
    }

    pub fn find(&self, id: &str) -> Option<&Work> {
        self.work.iter().find(|work| work.id == id)
    }

    pub fn joined(&self) -> Vec<Beside> {
        let ones = self.beside.iter().filter(|(_, standing)| standing.is_one);
        ones.map(|(desk, standing)| Beside {
            desk: desk.clone(),
            name: standing.name.clone(),
        })
        .collect()
    }

    pub fn is_one_with(&self, other: &Beside) -> bool {
        let standing = self.beside.get(&other.desk);
        standing.is_some_and(|standing| standing.is_one)
    }

    pub fn waiting_for(&self, id: &str) -> usize {
        let waits = |work: &&Work| work.state == State::Waiting && work.after == id;
        self.work.iter().filter(waits).count()
    }

    /// An answer may be a no. What Pelta says itself, once the change is in the main branch, is not.
    pub fn is_done_before(&self, work: &Work) -> bool {
        let before = self.find(&work.after);
        before.is_none_or(|before| matches!(before.answer.as_str(), "" | MERGED))
    }

    pub fn is_waited_for(&self, id: &str) -> bool {
        self.work
            .iter()
            .any(|work| work.after == id && work.is_kept())
    }

    pub fn topics(&self) -> Vec<&str> {
        let mut topics: Vec<&str> = Vec::new();
        let said = self.work.iter().rev().map(|work| &work.topic);
        for topic in said.chain(&self.parts) {
            if !topic.is_empty() && !topics.contains(&topic.as_str()) {
                topics.push(topic);
            }
        }
        topics
    }

    pub fn left_off<'a>(&'a self, line: &Line, files: &[String]) -> Option<&'a Work> {
        if self.work_of(&line.session).is_some() {
            return None;
        }
        self.work
            .iter()
            .filter(|work| work.state == State::Yours && work.session != line.session)
            .filter(|work| work.folder == line.folder && work.branch == line.branch)
            .filter(|work| files.iter().any(|file| work.files.contains_key(file)))
            .max_by_key(|work| work.at)
    }

    pub fn told_of(&self, session: &str, work: &Work) -> Option<&Work> {
        let told = &self.sessions.get(session)?.told;
        told.iter()
            .rev()
            .filter_map(|told| self.find(told.strip_prefix("card ")?))
            .find(|left| {
                left.state == State::Yours
                    && left.folder == work.folder
                    && left.branch == work.branch
            })
    }

    /// Whether another session was at a file while something ran that took this long. What changed
    /// in that time may then be its doing.
    pub fn may_be_of_another(&self, session: &str, file: &str, now: i64, took: Duration) -> bool {
        let since = now - took.as_secs() as i64 - AT_ONCE;
        let mut others = self.work.iter().filter(|work| work.session != session);
        others.any(|work| work.at >= since && work.files.contains_key(file))
    }

    pub fn apply(&mut self, line: &Line) {
        if !line.session.is_empty() {
            let session = self.sessions.entry(line.session.clone()).or_default();
            session.agent.clone_from(&line.agent);
            if let Some(model) = &line.model {
                session.model.clone_from(model);
            }
            if !line.conversation.as_os_str().is_empty() {
                session.conversation.clone_from(&line.conversation);
            }
            if !(session.is_at_rest && matches!(line.what, What::Found(_))) {
                session.at = line.at;
                session.is_at_rest = matches!(line.what, What::Ended(_));
            }
            session.told.extend(line.told.iter().cloned());
            let old = session.told.len().saturating_sub(MOST_TOLD);
            session.told.drain(..old);
        }
        for told in &line.told {
            let of_it = |note: &&mut Note| told.strip_prefix(NOTE) == Some(&note.id);
            for note in self.notes.iter_mut().filter(of_it) {
                note.used = line.at;
            }
        }
        match &line.what {
            What::Told => {}
            What::Compacted => {
                if let Some(session) = self.sessions.get_mut(&line.session) {
                    session.told.retain(|told| !told.starts_with(NOTE));
                }
            }
            What::Prompted => {
                if let Some(session) = self.sessions.get_mut(&line.session) {
                    session.got_over.clear();
                    if session.took_over.is_none() {
                        session.touched.clear();
                    }
                }
                match self.own(line) {
                    Some(work) => work.goes_on(line.at),
                    None => {
                        if let Some(session) = self.sessions.get_mut(&line.session) {
                            if !std::mem::take(&mut session.work).is_empty() {
                                session.asked_since = line.at;
                            }
                        }
                    }
                }
            }
            What::Touching(files) | What::Found(files) => self.touch(line, files),
            What::Ran {
                command,
                passed,
                error,
            } => self.ran(line, command, *passed, error),
            What::Ended(words) => {
                for work in self
                    .work
                    .iter_mut()
                    .filter(|work| work.is_on(&line.session))
                {
                    if work.state == State::Working {
                        work.at = line.at;
                    }
                    work.state = State::Yours;
                    if !words.is_empty() {
                        work.last_words.clone_from(words);
                    }
                }
            }
            What::Goal {
                goal,
                topic,
                blocked,
                is_across,
                with,
            } => {
                self.part_ways(line, goal);
                let same = self.work.iter().rev().filter(|work| work.goal == *goal);
                let known = same.map(|work| &work.topic).find(|topic| !topic.is_empty());
                let known = known.filter(|_| !goal.is_empty()).cloned();
                let is_of_it = |work: &Work| work.goal.is_empty() || work.goal == *goal;
                let work = match self.just_landed(line).filter(|work| is_of_it(work)) {
                    Some(landed) => landed,
                    None => self.begin(line),
                };
                work.is_across |= is_across;
                // Something else is not done together because what came before it was.
                if !with.is_empty() || (!goal.is_empty() && work.goal != *goal) {
                    work.with.clone_from(with);
                }
                if !goal.is_empty() {
                    work.goal.clone_from(goal);
                    work.said = line.at;
                    work.blocked.clear();
                }
                if !topic.is_empty() {
                    work.topic.clone_from(topic);
                } else if let Some(known) = known.filter(|_| work.topic.is_empty()) {
                    work.topic = known;
                }
                if let Some(blocked) = blocked {
                    work.blocked.clone_from(blocked);
                    work.blocked_at = line.at;
                }
            }
            What::Learned {
                id,
                kind,
                line: words,
            } => {
                let session = self.sessions.get(&line.session);
                // A rule may be said right after a failure that has nothing to do with it.
                let error = session
                    .filter(|_| *kind == Kind::Fix)
                    .map_or(String::new(), |session| session.got_over.clone());
                let undone = self.undone_by(&line.session);
                // A rule is often said before anything is changed. What it bears on comes after.
                let work = match self.just_landed(line) {
                    Some(landed) => landed,
                    None => self.begin(line),
                };
                let touched = match work.touched.is_empty() {
                    true => undone,
                    false => work.touched.keys().cloned().collect(),
                };
                let note = Note {
                    id: id.clone(),
                    kind: *kind,
                    line: words.clone(),
                    agent: line.agent.clone(),
                    work: work.id.clone(),
                    at: line.at,
                    used: line.at,
                    files: touched.into_iter().take(FILES_OF_NOTE).collect(),
                    names: code_names(words),
                    error,
                    by: String::new(),
                };
                self.notes.retain(|old| {
                    let is_about_the_same = !note.names.is_empty() && old.names == note.names;
                    old.id != note.id && !(old.kind == note.kind && is_about_the_same)
                });
                self.dropped.remove(id);
                self.notes.push(note);
            }
            What::Unlearned(id) => {
                self.notes.retain(|note| note.id != *id);
                self.dropped.insert(id.clone(), line.at);
            }
            What::Kept {
                id,
                goal,
                after,
                to,
                person,
                hands_over,
                priority,
            } => {
                let again = |work: &&mut Work| work.id == *id && !work.state.is_over();
                if let Some(work) = self.work.iter_mut().find(again) {
                    if !priority.is_unsaid() {
                        work.priority = *priority;
                    }
                } else if is_id(id) {
                    self.work.retain(|work| work.id != *id);
                    let state = match after.as_str() {
                        "" => State::Later,
                        _ => State::Waiting,
                    };
                    let given = self.find(hands_over).map(|work| HandedOver {
                        goal: work.said_to_teammates().to_string(),
                        branch: work.branch.clone(),
                        check: known_by(&work.check.command),
                        passed: work.check.passed,
                        ..HandedOver::default()
                    });
                    self.work.push(Work {
                        given: given.unwrap_or_default(),
                        id: id.clone(),
                        goal: goal.clone(),
                        after: after.clone(),
                        to: to.clone(),
                        person: person.clone(),
                        hands_over: hands_over.clone(),
                        priority: *priority,
                        state,
                        folder: line.folder.clone(),
                        agent: line.agent.clone(),
                        session: line.session.clone(),
                        began: line.at,
                        at: line.at,
                        ..Work::default()
                    });
                }
            }
            What::Taken(id) if is_number(id) => {
                let work = self.begin(line).id.clone();
                let reply = Reply {
                    stage: Progress::Taken,
                    at: line.at,
                    work,
                    ..Reply::default()
                };
                // Said a second time, it was still taken on the first.
                self.replies.entry(id.clone()).or_insert(reply);
            }
            What::Taken(id) => self.take_on(line, id),
            What::Picked { id, issue } => {
                if self.find(id).is_none_or(|work| work.state.is_over()) && is_id(id) {
                    self.work.retain(|work| work.id != *id);
                    self.work.push(Work {
                        id: id.clone(),
                        // Its title is a stranger's words. The agent says in its own what it is for.
                        goal: issues::name(*issue),
                        state: State::Later,
                        began: line.at,
                        ..Work::default()
                    });
                }
                self.take_on(line, id);
            }
            What::Brought {
                id,
                goal,
                topic,
                priority,
                ..
            } => {
                if self.find(id).is_none() && is_id(id) {
                    self.work.push(Work {
                        id: id.clone(),
                        goal: goal.clone(),
                        topic: topic.clone(),
                        priority: *priority,
                        is_across: true,
                        state: State::Later,
                        began: line.at,
                        ..Work::default()
                    });
                }
                self.take_on(line, id);
            }
            What::Moved(id) => self.work.retain(|work| work.id != *id || !work.is_kept()),
            What::Joined(others) => self.stand(others, true),
            What::Parted(others) => self.stand(others, false),
            What::Sorted(parts) => self.parts.clone_from(parts),
            What::Linked { id, issue, place } => {
                if let Some(work) = self.work.iter_mut().find(|work| work.id == *id) {
                    work.issue = *issue;
                    work.issue_in.clone_from(place);
                }
            }
            What::Answered { id, answer, .. } if is_number(id) => {
                let reply = Reply {
                    answer: answer.clone(),
                    at: line.at,
                    ..Reply::default()
                };
                self.replies.insert(id.clone(), reply);
            }
            What::Answered { id, answer, by } => {
                if let Some(work) = self.work.iter_mut().find(|work| work.id == *id) {
                    work.answered_by.clone_from(by);
                }
                self.end(id, line.at, State::Done, answer);
            }
            What::Crossed(id) => self.end(id, line.at, State::Dropped, ""),
        }
        let session = self.sessions.get(&line.session);
        let model = session.map(|session| session.model.clone());
        if let Some((work, model)) = self.own(line).zip(model) {
            work.model = model;
        }
    }

    fn stand(&mut self, others: &[Beside], is_one: bool) {
        for other in others {
            let name = other.name.clone();
            let standing = Standing { name, is_one };
            self.beside.insert(other.desk.clone(), standing);
        }
    }

    fn take_on(&mut self, line: &Line, id: &str) {
        self.take(line, id);
        if let Some(work) = self.own(line) {
            // What it then says is the same work in its own words.
            work.said = line.at;
        }
        if let Some(session) = self.sessions.get_mut(&line.session) {
            session.took_over = None;
        }
    }

    fn end(&mut self, id: &str, at: i64, state: State, answer: &str) {
        let kept = |work: &&mut Work| work.id == id && (work.is_kept() || work.is_under_way());
        if let Some(work) = self.work.iter_mut().find(kept) {
            work.state = state;
            work.ended = at;
            work.answer = answer.to_string();
        }
    }

    /// What this session did last that is over, under its name.
    pub fn done_by(&self, session: &str) -> Option<&Work> {
        let was_last_at = |work: &&Work| {
            let last = work.asked_in.last();
            last.is_some_and(|part| part.session == session)
        };
        let mut its_own = self.work.iter().rev().filter(was_last_at);
        its_own.find(|work| work.state == State::Done && !work.goal.is_empty())
    }

    /// The files of the change this session took back last. Why is mostly said after it is gone.
    fn undone_by(&self, session: &str) -> Vec<String> {
        let mut work = self.work.iter().rev();
        work.find(|work| work.session == session && work.state == State::Dropped)
            .map_or(Vec::new(), |work| work.touched.keys().cloned().collect())
    }

    fn own(&mut self, line: &Line) -> Option<&mut Work> {
        let id = self.sessions.get(&line.session)?.work.clone();
        self.work
            .iter_mut()
            .find(|work| work.id == id && work.is_on(&line.session))
    }

    /// An agent may change, check and commit in one command, and only then say what it was for.
    fn just_landed(&mut self, line: &Line) -> Option<&mut Work> {
        let id = &self.sessions.get(&line.session)?.work;
        let mut work = self.work.iter_mut();
        work.find(|work| work.id == *id && work.state == State::Done)
    }

    fn begin(&mut self, line: &Line) -> &mut Work {
        let goes_on = self.own(line).is_some_and(|work| {
            let is_elsewhere = !line.folder.as_os_str().is_empty()
                && !work.folder.as_os_str().is_empty()
                && work.folder != line.folder;
            // What was committed stays with its branch. What was not came along to the new one.
            let is_left_behind = work.is_committed && work.branch != line.branch;
            !is_elsewhere && !is_left_behind
        });
        if !goes_on {
            self.turn_away(line);
            let id = id_of(&[
                &line.session,
                &line.at.to_string(),
                &line.folder.to_string_lossy(),
            ]);
            self.work.retain(|work| work.id != id);
            self.work.push(Work {
                id: id.clone(),
                began: line.at,
                at: line.at,
                ..Work::default()
            });
            let session = self.sessions.entry(line.session.clone()).or_default();
            session.work = id;
            session.took_over = None;
        }
        let session = &self.sessions[&line.session];
        let (id, asked_since) = (session.work.clone(), session.asked_since);
        let is_over = session.is_at_rest;
        let at = self
            .work
            .iter()
            .position(|work| work.id == id)
            .unwrap_or_default();
        let work = &mut self.work[at];
        work.agent.clone_from(&line.agent);
        work.session.clone_from(&line.session);
        match is_over {
            true => work.state = State::Yours,
            false => work.goes_on(line.at),
        }
        if !line.folder.as_os_str().is_empty() {
            work.folder.clone_from(&line.folder);
            work.branch.clone_from(&line.branch);
        }
        let goes_on_here = |last: &AskedIn| last.session == line.session && last.to.is_none();
        if !work.asked_in.last().is_some_and(goes_on_here) {
            work.asked_in.push(AskedIn {
                session: line.session.clone(),
                from: asked_since,
                to: None,
            });
        }
        work
    }

    fn touch(&mut self, line: &Line, files: &[String]) {
        if let Some(id) = self.left_off(line, files).map(|work| work.id.clone()) {
            self.take(line, &id);
        }
        self.mark(line, files);
    }

    fn mark(&mut self, line: &Line, files: &[String]) {
        let work = self.begin(line);
        // What a command changed is found after it ends, though it may have said this last.
        if line.at - work.blocked_at > AT_ONCE {
            work.blocked.clear();
        }
        for file in files {
            if work.touched.len() < MOST_FILES || work.touched.contains_key(file) {
                work.touched.entry(file.clone()).or_insert(line.at);
                if !work.files.contains_key(file) {
                    work.files.insert(file.clone(), line.at);
                    work.unseen.insert(file.clone());
                }
            }
        }
        let id = work.id.clone();
        for note in self.notes.iter_mut().filter(|note| note.work == id) {
            let new = files.iter().filter(|file| !note.files.contains(file));
            let room = FILES_OF_NOTE.saturating_sub(note.files.len());
            let new: Vec<String> = new.take(room).cloned().collect();
            note.files.extend(new);
        }
        let Some(session) = self.sessions.get_mut(&line.session) else {
            return;
        };
        session.touched.extend(files.iter().cloned());
        for failed in &mut session.failed {
            for file in files {
                match is_a_test(file) {
                    true => failed.changed_tests = true,
                    false => failed.changed_work = true,
                }
            }
        }
    }

    fn take(&mut self, line: &Line, id: &str) {
        // What it began before it said so belongs to the work it carries on.
        let begun = self
            .own(line)
            .filter(|work| work.id != id && work.goal.is_empty())
            .map(|work| std::mem::take(&mut work.touched));
        if begun.is_none() && self.own(line).is_some_and(|own| own.id != id) {
            self.turn_away(line);
        }
        let Some(work) = self
            .work
            .iter_mut()
            .find(|work| work.id == id && !work.state.is_over())
        else {
            return;
        };
        let before = TookOver {
            agent: work.agent.clone(),
            model: work.model.clone(),
            session: work.session.clone(),
        };
        let was_left_off = work.state == State::Yours;
        let last = work.asked_in.last_mut();
        if let Some(last) = last.filter(|last| last.session != line.session) {
            last.to.get_or_insert(line.at);
        }
        for (file, since) in begun.iter().flatten() {
            work.touched.entry(file.clone()).or_insert(*since);
            if !work.files.contains_key(file) {
                work.files.insert(file.clone(), *since);
                work.unseen.insert(file.clone());
            }
        }
        if work.is_kept() {
            work.folder.clone_from(&line.folder);
            work.branch.clone_from(&line.branch);
        }
        work.agent.clone_from(&line.agent);
        work.session.clone_from(&line.session);
        work.goes_on(line.at);
        let session = self.sessions.entry(line.session.clone()).or_default();
        let before_it = std::mem::replace(&mut session.work, id.to_string());
        session.took_over = was_left_off.then_some(before);
        session.touched.clear();
        if begun.is_some() {
            self.work.retain(|work| work.id != before_it);
        }
        self.begin(line);
    }

    /// What its person said last is about what it turns to, and about what it leaves only if it
    /// changed something for that since.
    fn turn_away(&mut self, line: &Line) {
        let session = self.sessions.get(&line.session);
        let is_about_both = session.is_some_and(|session| !session.touched.is_empty());
        let Some(left) = self.own(line) else {
            return;
        };
        let spoke = left.resumed;
        if let Some(last) = left.asked_in.last_mut() {
            last.to = Some(if is_about_both || spoke == 0 {
                line.at
            } else {
                spoke
            });
        }
        if let Some(session) = self.sessions.get_mut(&line.session) {
            session.asked_since = session.asked_since.max(spoke);
        }
    }

    /// A session is taken to carry on what it took over, or what it was at when its person last spoke.
    /// Another goal says that it does not: that work goes back, and what was changed since is of another.
    /// Said again before its person spoke, it is the same goal in better words.
    fn part_ways(&mut self, line: &Line, goal: &str) {
        let Some(session) = self.sessions.get_mut(&line.session) else {
            return;
        };
        let took_over = session.took_over.take();
        let touched = session.touched.clone();
        let Some(work) = self.own(line) else {
            return;
        };
        let is_another = !goal.is_empty() && !work.goal.is_empty() && work.goal != goal;
        if !is_another || (took_over.is_none() && work.resumed <= work.said) {
            return;
        }
        work.state = State::Yours;
        work.at = work.resumed;
        let mut asked_since = None;
        match took_over {
            Some(before) => {
                work.agent = before.agent;
                work.model = before.model;
                work.session = before.session;
                work.asked_in.pop();
                if let Some(last) = work.asked_in.last_mut() {
                    last.to = None;
                }
            }
            None => {
                let resumed = work.resumed;
                asked_since = Some(resumed);
                if let Some(last) = work.asked_in.last_mut() {
                    last.to = asked_since;
                }
                let is_of_it =
                    |file: &String, since: &mut i64| *since < resumed || !touched.contains(file);
                work.files.retain(is_of_it);
                work.touched.retain(is_of_it);
            }
        }
        let back_to = self.work.iter().find(|work| {
            work.is_on(&line.session) && work.goal == goal && work.folder == line.folder
        });
        let back_to = back_to.map_or(String::new(), |work| work.id.clone());
        if let Some(session) = self.sessions.get_mut(&line.session) {
            session.work = back_to;
            session.asked_since = asked_since.unwrap_or(session.asked_since);
        }
        let touched: Vec<String> = touched.into_iter().collect();
        self.mark(line, &touched);
    }

    fn ran(&mut self, line: &Line, command: &str, passed: bool, error: &str) {
        if let Some(work) = self.own(line) {
            work.at = line.at;
            work.check = Check {
                command: command.to_string(),
                passed,
                at: line.at,
            };
        }
        let session = self.sessions.entry(line.session.clone()).or_default();
        session
            .failed
            .retain(|failed| line.at - failed.at < SAME_MATTER);
        let known = session
            .failed
            .iter()
            .position(|failed| failed.command == command);
        match (passed, known) {
            (true, Some(at)) => session.got_over = session.failed.remove(at).error,
            (true, None) => {}
            (false, Some(at)) => {
                let failed = &mut session.failed[at];
                failed.times += 1;
                failed.at = line.at;
            }
            (false, None) => {
                session.failed.push(Failed {
                    command: command.to_string(),
                    error: error.to_string(),
                    times: 1,
                    at: line.at,
                    ..Failed::default()
                });
                let old = session.failed.len().saturating_sub(MOST_FAILED);
                session.failed.drain(..old);
            }
        }
    }
}

pub fn is_a_test(file: &str) -> bool {
    file.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| {
            matches!(
                part,
                "test" | "tests" | "spec" | "specs" | "snap" | "fixtures"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::super::work::Priority;
    use super::*;

    fn line(session: &str, at: i64, what: What) -> Line {
        Line {
            at,
            agent: format!("agent of {session}"),
            session: session.to_string(),
            folder: "/shop".into(),
            branch: "main".to_string(),
            what,
            ..Line::default()
        }
    }

    fn ledger(lines: &[(&str, i64, What)]) -> Ledger {
        let mut ledger = Ledger::default();
        for (session, at, what) in lines {
            ledger.apply(&line(session, *at, what.clone()));
        }
        ledger
    }

    fn touching(file: &str) -> What {
        What::Touching(vec![file.to_string()])
    }

    fn goal(goal: &str) -> What {
        What::Goal {
            goal: goal.to_string(),
            topic: String::new(),
            blocked: None,
            is_across: false,
            with: String::new(),
        }
    }

    fn told(ledger: &Ledger) -> Vec<String> {
        ledger
            .work
            .iter()
            .map(|work| {
                let files: Vec<&str> = work.files.keys().map(String::as_str).collect();
                let (goal, session, state) = (&work.goal, &work.session, work.state);
                format!("{goal}, {session}, {state:?}, {}", files.join(" "))
            })
            .collect()
    }

    #[test]
    fn who_changes_a_file_of_work_left_off_carries_it_on() {
        let left_off = [
            ("a", 1, touching("pay.ts")),
            ("a", 2, goal("Round refunds")),
            ("a", 3, What::Ended("Half done".to_string())),
        ];
        let mut lines = left_off.to_vec();
        lines.push(("b", 4, touching("pay.ts")));
        assert_eq!(told(&ledger(&lines)), ["Round refunds, b, Working, pay.ts"]);

        lines.push(("b", 5, goal("Round refunds")));
        assert_eq!(told(&ledger(&lines)), ["Round refunds, b, Working, pay.ts"]);

        lines[4].2 = goal("Log payments");
        assert_eq!(
            told(&ledger(&lines)),
            [
                "Round refunds, a, Yours, pay.ts",
                "Log payments, b, Working, pay.ts"
            ]
        );
    }

    #[test]
    fn what_is_asked_for_next_is_work_of_its_own_and_refining_is_not() {
        let mut lines = vec![
            ("a", 1, touching("pay.ts")),
            ("a", 2, goal("Round refunds")),
            ("a", 2, goal("Round refunds down")),
            ("a", 3, What::Ended(String::new())),
            ("a", 4, What::Prompted),
            ("a", 5, touching("pay.ts")),
        ];
        assert_eq!(
            told(&ledger(&lines)),
            ["Round refunds down, a, Working, pay.ts"]
        );
        lines.push(("a", 5, touching("log.ts")));
        lines.push(("a", 6, goal("Log payments")));
        let two = |first: &str, second: &str| {
            let first = format!("Round refunds down, a, {first}, pay.ts");
            [first, format!("Log payments, a, {second}, log.ts pay.ts")]
        };
        assert_eq!(told(&ledger(&lines)), two("Yours", "Working"));
        lines.push(("a", 7, What::Ended(String::new())));
        lines.push(("a", 8, What::Prompted));
        lines.push(("a", 9, goal("Round refunds down")));
        assert_eq!(told(&ledger(&lines)), two("Working", "Yours"));
    }

    /// A hook and the command it lets through each write what was said.
    #[test]
    fn what_is_written_twice_counts_once() {
        let kept = |id: &str, to: &str| What::Kept {
            id: id.to_string(),
            goal: "Tell shops".to_string(),
            after: String::new(),
            to: to.to_string(),
            person: Vec::new(),
            hands_over: String::new(),
            priority: Priority::Unsaid,
        };
        let learned = What::Learned {
            id: "aaaaaa".to_string(),
            kind: Kind::Rule,
            line: "Round in `total`".to_string(),
        };
        let left_off = id_of(&["one", "1", "/shop"]);
        let answered = What::Answered {
            id: "bbbbbb".to_string(),
            answer: "It holds".to_string(),
            by: String::new(),
        };
        let said = [
            ("one", touching("pay.ts")),
            ("one", goal("Round refunds")),
            ("one", What::Ended(String::new())),
            ("two", What::Taken(left_off)),
            ("two", goal("Round refunds down")),
            ("two", learned),
            ("two", kept("bbbbbb", "codex")),
            ("two", kept("cccccc", "")),
            ("two", answered),
            ("two", What::Crossed("cccccc".to_string())),
            ("three", touching("log.ts")),
            ("three", goal("Log payments")),
            ("three", What::Unlearned("aaaaaa".to_string())),
        ];
        let (mut once, mut twice) = (Ledger::default(), Ledger::default());
        for (at, (session, what)) in said.into_iter().enumerate() {
            let line = line(session, at as i64 + 1, what);
            once.apply(&line);
            twice.apply(&line);
            twice.apply(&line);
            assert_eq!(once, twice, "after {line:?}");
        }
    }

    #[test]
    fn what_is_said_again_about_the_same_replaces_what_was() {
        let learned = |id: &str, line: &str| What::Learned {
            id: id.to_string(),
            kind: Kind::Rule,
            line: line.to_string(),
        };
        let ledger = ledger(&[
            ("a", 1, learned("aaaaaa", "round_refund goes down to 100")),
            ("a", 2, learned("bbbbbb", "Never log a card number")),
            ("b", 3, learned("cccccc", "round_refund goes down to 10")),
        ]);
        let ids: Vec<&str> = ledger.notes.iter().map(|note| note.id.as_str()).collect();
        assert_eq!(ids, ["bbbbbb", "cccccc"]);
    }
}
