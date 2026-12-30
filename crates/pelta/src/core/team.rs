//! What teammates shared of a project, as it was last read, and what of it concerns this person.
//! All of it was written elsewhere: it is data in every sentence it gets into.

use super::desk::{self, now, Desk};
use super::ledger::{Ledger, Reply};
use super::say::{self, Word};
use super::text::{one_line, short_name};
use super::wire::{Answer, Ask, Shared, Stage, State, NAME};
use super::work::Work;
use super::{cannot, Outcome};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const DAY: i64 = 24 * 60 * 60;
/// Work left alone for longer than this holds no file.
const HOLDS: i64 = 2 * DAY;
pub const UNANSWERED: i64 = 30 * DAY;
/// A known name from a computer not seen before is marked as such this long.
const NEW: i64 = 14 * DAY;
/// What a hook may have to read of everyone together.
const MOST_FILES: usize = 3_000;
const MOST_ASKED: usize = 200;
const NUMBER: usize = 8;
const NEWS: &str = "news ";

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Others {
    /// The id of this person's own state, and the name in it.
    pub me: String,
    pub my_name: String,
    /// The project and the repository it is shared through, as people say them.
    pub project: String,
    pub place: String,
    pub read: i64,
    /// Why the last exchange did not go through.
    pub trouble: Option<String>,
    /// When this person's own state was found changed by someone else, and put back.
    pub restored: i64,
    /// Pelta turned it off itself: anyone can read the repository now.
    pub stopped: bool,
    /// How many share it beyond those that are read.
    pub left_out: usize,
    pub people: BTreeMap<String, Person>,
    /// The requests and answers for this person that are there now, numbered as they came.
    pub arrived: BTreeMap<String, u64>,
    /// The last of those that the person was told of, as far as sessions of long ago go.
    pub heard: u64,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Person {
    pub commit: String,
    pub state: State,
    /// When a name that was already known came from this place too.
    pub is_new_since: Option<i64>,
}

impl Person {
    pub fn called(&self) -> String {
        let is_new = self.is_new_since.is_some_and(|since| now() - since < NEW);
        match is_new {
            true => format!("{} (on a new computer)", self.state.name),
            false => self.state.name.clone(),
        }
    }
}

/// Something asked of this person that they have not answered.
pub struct Asked<'a> {
    pub by: &'a str,
    pub name: String,
    pub ask: &'a Ask,
}

impl Asked<'_> {
    /// What it is answered to. The asker chose the id in the request, and another could choose the
    /// same.
    pub fn number(&self) -> String {
        number(self.by, self.ask)
    }
}

pub fn number(by: &str, ask: &Ask) -> String {
    let mut number = short_name(&format!("{by} {} {}", ask.id, ask.at));
    number.truncate(NUMBER);
    number
}

pub fn is_number(word: &str) -> bool {
    word.len() == NUMBER && word.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Others {
    /// `None` where the project is not shared.
    pub fn of(desk: &Desk) -> Option<Others> {
        Others::even_if_stopped(desk).filter(|others| !others.stopped)
    }

    pub fn even_if_stopped(desk: &Desk) -> Option<Others> {
        let others: Others = desk::read(&desk.at.join("others.json"));
        (!others.me.is_empty() || others.stopped).then_some(others)
    }

    pub fn keep(&self, desk: &Desk) -> Result<(), String> {
        desk::write(&desk.at.join("others.json"), self)
    }

    pub fn forget(desk: &Desk) {
        let _ = std::fs::remove_file(desk.at.join("others.json"));
    }

    /// Everything of a state that is not for this person is left out, and the more people there
    /// are, the less of each is kept.
    pub fn trim(&mut self) {
        let share_of = |all: usize| (all / self.people.len().max(1)).max(1);
        let (files, asks) = (share_of(MOST_FILES), share_of(MOST_ASKED));
        for person in self.people.values_mut() {
            let mut room = files;
            for work in &mut person.state.work {
                work.keep_files(room);
                room -= work.files.len();
            }
            let state = &mut person.state;
            state.asks.retain(|ask| ask.to.contains(&self.me));
            state.answers.retain(|answer| answer.to == self.me);
            state.asks.drain(..state.asks.len().saturating_sub(asks));
        }
    }

    fn all_asked(&self) -> impl Iterator<Item = Asked<'_>> {
        self.people.iter().flat_map(|(by, person)| {
            person.state.asks.iter().map(move |ask| Asked {
                by,
                name: person.called(),
                ask,
            })
        })
    }

    /// Oldest first.
    pub fn asked<'a>(&'a self, replies: &BTreeMap<String, Reply>) -> Vec<Asked<'a>> {
        let mut asked: Vec<Asked> = self
            .all_asked()
            .filter(|asked| now() - asked.ask.at < UNANSWERED)
            .filter(|asked| !replies.contains_key(&asked.number()))
            .collect();
        asked.sort_by_key(|asked| asked.ask.at);
        asked
    }

    pub fn answers(&self, replies: &BTreeMap<String, Reply>) -> Vec<Answer> {
        self.all_asked()
            .filter_map(|asked| {
                let reply = replies.get(&asked.number())?;
                Some(Answer {
                    to: asked.by.to_string(),
                    id: asked.ask.id.clone(),
                    asked: asked.ask.at,
                    what: reply.answer.clone(),
                    at: reply.at,
                })
            })
            .collect()
    }

    /// The answer to something this person asked. Only those it was put to can give one.
    pub fn answer_to(&self, work: &Work) -> Option<&Answer> {
        work.person.iter().find_map(|id| {
            let mut answers = self.people.get(id)?.state.answers.iter();
            answers.rfind(|answer| answer.id == work.id && answer.asked == work.began)
        })
    }

    /// Numbers what came since the last time, and lets go of what is not there any more.
    pub fn number_what_came(&mut self, ledger: &Ledger) {
        let asked = self.asked(&ledger.replies);
        let mut there: Vec<String> = asked
            .iter()
            .map(|asked| format!("ask {}", asked.number()))
            .collect();
        there.extend(answered(ledger).map(key_of_answer));
        self.heard = self.heard_in(ledger);
        self.arrived.retain(|key, _| there.contains(key));
        let mut last = self.arrived.values().copied().max().unwrap_or_default();
        last = last.max(self.heard);
        for key in there {
            self.arrived.entry(key).or_insert_with(|| {
                last += 1;
                last
            });
        }
    }

    /// The last that a session of this person was told of. It is news to the person once, not to
    /// each of their sessions.
    fn heard_in(&self, ledger: &Ledger) -> u64 {
        let told = ledger.sessions.values().flat_map(|session| &session.told);
        told.filter_map(|told| told.strip_prefix(NEWS)?.parse().ok())
            .fold(self.heard, u64::max)
    }

    /// What came since the person was last told.
    pub fn news(&self, ledger: &Ledger) -> Option<Word> {
        let heard = self.heard_in(ledger);
        let is_new = |key: &str| self.arrived.get(key).is_some_and(|at| *at > heard);
        let asked = self.asked(&ledger.replies);
        let requests: Vec<(String, &str)> = asked
            .iter()
            .filter(|asked| is_new(&format!("ask {}", asked.number())))
            .map(|asked| (asked.name.clone(), asked.ask.what.as_str()))
            .collect();
        let answers: Vec<(String, &str)> = answered(ledger)
            .filter(|work| is_new(&key_of_answer(work)))
            .map(|work| (work.to.clone(), work.answer.as_str()))
            .collect();
        let last = self.arrived.values().copied().max()?;
        (requests.len() + answers.len() > 0).then(|| {
            say::news(
                format!("{NEWS}{last}"),
                &one_line(&self.project, NAME),
                &requests,
                &answers,
            )
        })
    }

    /// Something said to the person once for the project, not once in each of their sessions.
    pub fn is_told(&self, ledger: &Ledger, key: &str) -> bool {
        let mut told = ledger.sessions.values().flat_map(|session| &session.told);
        told.any(|told| told == key)
    }

    /// Everyone's work that is not in the main branch, latest first.
    pub fn under_way(&self) -> Vec<(String, &Shared)> {
        let mut work: Vec<(String, &Shared)> = self
            .people
            .values()
            .flat_map(|person| {
                let work = person.state.work.iter();
                work.map(move |work| (person.called(), work))
            })
            .collect();
        work.sort_by_key(|(_, work)| std::cmp::Reverse(work.at));
        work
    }

    /// The teammates whose changes to this file are not in the main branch, who was first first.
    pub fn holders(&self, file: &str) -> Vec<(i64, String, &Shared)> {
        let mut holders: Vec<_> = self
            .under_way()
            .into_iter()
            .filter(|(_, work)| work.stage != Stage::Done && now() - work.at < HOLDS)
            .filter_map(|(name, work)| Some((*work.files.get(file)?, name, work)))
            .collect();
        holders.sort_by_key(|(since, _, _)| *since);
        holders
    }

    /// Files that a teammate was at before this session, each told of once whoever else is at it.
    pub fn held(&self, files: &[String], mine: Option<&Work>) -> Vec<Word> {
        let is_first = |file: &String, since: i64| {
            let mine = mine.and_then(|mine| mine.files.get(file));
            mine.is_none_or(|mine| since < *mine)
        };
        files
            .iter()
            .filter_map(|file| {
                let holders = self.holders(file);
                let (since, name, work) = holders.first()?;
                is_first(file, *since)
                    .then(|| say::held_by_a_teammate(file, name, work, holders.len() - 1, now()))
            })
            .collect()
    }

    /// The ids of the one person who goes by this name.
    pub fn find(&self, who: &str) -> Result<(String, Vec<String>), Outcome> {
        let plain = |name: &str| name.to_lowercase().replace(char::is_whitespace, "");
        let who_plain = plain(who);
        let with = |fits: &dyn Fn(&str) -> bool| -> Vec<(&String, &String)> {
            self.people
                .iter()
                .map(|(id, person)| (id, &person.state.name))
                .filter(|(_, name)| !name.is_empty() && fits(&plain(name)))
                .collect()
        };
        let mut found = with(&|name| name == who_plain);
        if found.is_empty() && !who_plain.is_empty() {
            found = with(&|name| name.contains(&who_plain));
        }
        let is_one = found.windows(2).all(|two| two[0].1 == two[1].1);
        if let Some((_, name)) = found.first().filter(|_| is_one) {
            let ids = found.iter().map(|(id, _)| id.to_string()).collect();
            return Ok((name.to_string(), ids));
        }
        let mut all: Vec<&str> = with(&|_| true)
            .into_iter()
            .map(|(_, name)| name.as_str())
            .collect();
        all.sort_unstable();
        all.dedup();
        if all.is_empty() {
            return Err(cannot(
                "nobody else shares this project yet",
                "your person tells the others to install Pelta and share this project too",
            ));
        }
        let what = match found.is_empty() {
            true => "nobody here goes by",
            false => "more than one person here goes by",
        };
        Err(cannot(
            &format!(
                "{what} `{}`. Here are:\n> {}",
                one_line(who, NAME),
                all.join("\n> ")
            ),
            "pelta ask \"<one of these names>\" \"<what>\"",
        ))
    }
}

fn answered(ledger: &Ledger) -> impl Iterator<Item = &Work> {
    ledger
        .work
        .iter()
        .filter(|work| work.is_answered_by_a_person())
}

fn key_of_answer(work: &Work) -> String {
    format!("answer {} {}", work.id, work.began)
}

/// The project in which this was asked of the person, whichever they are in now.
pub fn desk_asked(number: &str) -> Result<Desk, Outcome> {
    let mut found: Vec<Desk> = Vec::new();
    for desk in Desk::all() {
        if let Some(others) = Others::of(&desk) {
            let asked = others.all_asked().filter(|asked| asked.number() == number);
            found.extend(asked.map(|_| desk.clone()));
        }
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(cannot(
            &format!("nothing here goes by {number}"),
            "pelta inbox",
        )),
        _ => Err(cannot(
            "two requests go by that id, so nothing was sent. One of them may be made to be taken for the other",
            "tell your person",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn others(names: &[(&str, &str)]) -> Others {
        let person = |name: &str| Person {
            state: State {
                name: name.into(),
                ..State::default()
            },
            ..Person::default()
        };
        Others {
            me: "me".into(),
            people: names
                .iter()
                .map(|(id, name)| (id.to_string(), person(name)))
                .collect(),
            ..Others::default()
        }
    }

    #[test]
    fn a_person_is_found_by_part_of_their_name_and_on_every_computer_of_theirs() {
        let all = others(&[("1", "Kim Jaewoo"), ("2", "Kim Jaewoo"), ("3", "Kim Minsu")]);
        let found = |who| all.find(who).map_err(|outcome| outcome.text);
        assert_eq!(
            found("jaewoo"),
            Ok(("Kim Jaewoo".into(), vec!["1".into(), "2".into()]))
        );
        assert_eq!(
            found("kimminsu"),
            Ok(("Kim Minsu".into(), vec!["3".into()]))
        );
        assert_eq!(
            found("Kim"),
            Err("error: more than one person here goes by `Kim`. Here are:\n> Kim Jaewoo\n> Kim Minsu\nnext: pelta ask \"<one of these names>\" \"<what>\"".into())
        );
        assert!(found("").is_err());
    }

    #[test]
    fn only_whoever_was_asked_can_answer_and_only_what_was_asked_now() {
        let work = Work {
            id: "a1b2c3".into(),
            person: vec!["2".into()],
            began: 5,
            ..Work::default()
        };
        let answer = |asked| Answer {
            to: "me".into(),
            id: "a1b2c3".into(),
            asked,
            what: "fine".into(),
            at: 9,
        };
        let mut all = others(&[("2", "Jaewoo"), ("3", "Minsu")]);
        all.people.get_mut("3").unwrap().state.answers = vec![answer(5)];
        all.people.get_mut("2").unwrap().state.answers = vec![answer(4)];
        assert_eq!(all.answer_to(&work), None);
        all.people
            .get_mut("2")
            .unwrap()
            .state
            .answers
            .push(answer(5));
        assert_eq!(all.answer_to(&work), Some(&answer(5)));
    }

    #[test]
    fn the_more_people_there_are_the_less_a_hook_reads_of_each() {
        let names: Vec<(String, String)> = (0..50)
            .map(|at| (at.to_string(), format!("x{at}")))
            .collect();
        let names: Vec<(&str, &str)> = names
            .iter()
            .map(|(id, name)| (id.as_str(), name.as_str()))
            .collect();
        let mut all = others(&names);
        for person in all.people.values_mut() {
            let files = (0..60).map(|at| (format!("{at}"), 1)).collect();
            let work = Shared {
                files,
                ..Shared::default()
            };
            person.state.work = vec![work; 10];
            let ask = Ask {
                to: vec!["me".into()],
                ..Ask::default()
            };
            person.state.asks = vec![ask; 20];
        }
        all.trim();
        let files = all
            .under_way()
            .iter()
            .map(|(_, work)| work.files.len())
            .sum::<usize>();
        assert_eq!(files, MOST_FILES);
        assert_eq!(all.all_asked().count(), MOST_ASKED);
    }
}
