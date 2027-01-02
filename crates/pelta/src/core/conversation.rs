//! The file in which an agent keeps what it and its person said. Pelta writes down where that is and
//! nothing of what is in it, and reads there, once the work changes hands, what the person asked for.

use super::agent::{self, Heard};
use super::journal::{Line, What};
use super::ledger::{Ledger, TURN};
use super::say;
use super::scrub::{self, Secrets};
use super::text::one_line;
use super::work::{AskedIn, Work};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const END: u64 = 64 * 1024;
const MOST: u64 = 64 << 20;
/// More than is ever told, so that it shows when something was left out.
const LONGEST: usize = 10_000;
/// The agent and its hook may write the same moment down a little apart.
const APART: i64 = 2;

pub fn last<T>(file: &Path, find: impl Fn(&str) -> Option<T>) -> Option<T> {
    end_of(file, END)?.lines().rev().find_map(find)
}

fn end_of(file: &Path, most: u64) -> Option<String> {
    let mut file = File::open(file).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(most)))
        .ok()?;
    let mut end = Vec::new();
    file.take(most).read_to_end(&mut end).ok()?;
    let end = String::from_utf8(end);
    Some(end.unwrap_or_else(|cut| String::from_utf8_lossy(cut.as_bytes()).into_owned()))
}

/// For who carries the work on. A person often says yes to what the agent said, and that is only there.
pub fn told(ledger: &Ledger, work: &Work) -> Vec<String> {
    let (mut told, _) = say::asked(&asked(ledger, work), say::ASKED);
    let sessions = work.asked_in.iter();
    let files = sessions.filter_map(|part| {
        let file = &ledger.sessions.get(&part.session)?.conversation;
        file.is_file().then(|| file.display().to_string())
    });
    told.extend(say::conversations(files.collect()));
    told
}

/// All that its person asked of whoever was at it, each in one line, the first one first.
pub fn asked(ledger: &Ledger, work: &Work) -> Vec<String> {
    let secrets = Secrets::of(&work.folder);
    let nowhere = [AskedIn::default()];
    let parts = match &work.asked_in[..] {
        [] => &nowhere[..],
        parts => parts,
    };
    let asked = parts.iter().flat_map(|part| {
        let words = asked_in(ledger, part).unwrap_or_default();
        if words.is_empty() {
            return vec![say::NOT_KEPT.to_string()];
        }
        let words = words.iter().map(|words| one_line(words, LONGEST));
        words.map(|words| secrets.hide_here(&words)).collect()
    });
    asked.collect()
}

fn asked_in(ledger: &Ledger, part: &AskedIn) -> Option<Vec<String>> {
    let session = ledger.sessions.get(&part.session)?;
    let agent = agent::named(&session.agent)?;
    let text = end_of(&session.conversation, MOST)?;
    let asked = text.lines().filter_map(|line| match agent.heard(line)? {
        (at, Heard::Asked(words)) if !words.trim().is_empty() => Some((at, words)),
        _ => None,
    });
    let mut asked: Vec<(i64, String)> = asked
        .filter(|(at, _)| part.to.is_none_or(|to| at + APART < to))
        .collect();
    // Where nothing was said since, the last words before are what it is about.
    let first = asked.iter().position(|(at, _)| at + APART >= part.from);
    asked.drain(..first.unwrap_or(asked.len().saturating_sub(1)));
    Some(asked.into_iter().map(|(_, words)| words).collect())
}

/// A turn that a limit or its person cut short is over, and no hook is told.
pub fn notice_ends(ledger: &mut Ledger, now: i64) {
    let sessions = ledger.sessions.iter();
    let at_work = sessions.filter(|(_, session)| !session.is_at_rest && now - session.at < TURN);
    let over = at_work.filter_map(|(id, session)| {
        let agent = agent::named(&session.agent)?;
        let (at, heard) = last(&session.conversation, |line| agent.heard(line))?;
        let Heard::Ended(words) = heard else {
            return None;
        };
        let folder = &ledger.work_of(id)?.folder;
        (at + APART >= session.at).then(|| Line {
            at,
            agent: session.agent.clone(),
            session: id.clone(),
            what: scrub::clean(What::Ended(words), folder),
            ..Line::default()
        })
    });
    for line in over.collect::<Vec<_>>() {
        ledger.apply(&line);
    }
}
