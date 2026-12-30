//! What teammates shared of a project, as it was last read, and what of it concerns this person.
//! All of it was written elsewhere: it is data in every sentence it gets into.

use super::desk::{self, now, Desk};
use super::ledger::{Ledger, Reply};
use super::person::NEW_COMPUTER;
use super::say::{self, Word, NEWS};
use super::text::{one_line, short_name};
use super::wire::{Answer, Ask, Progress, Shared, Stage, State, NAME};
use super::work::{Priority, Work};
use super::{cannot, Outcome};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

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
const SHORTEST_NAME: usize = 2;
/// Who is asked when it does not matter who does it.
pub const TEAM: &str = "team";

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Others {
    /// The id of this person's own state, and the name in it.
    pub me: String,
    pub my_name: String,
    /// Known on this computer alone, so that nobody elsewhere can tell what number a request gets.
    pub mark: String,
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
    fn is_new(&self) -> bool {
        self.is_new_since.is_some_and(|since| now() - since < NEW)
    }

    pub fn called(&self) -> String {
        match self.is_new() {
            true => format!("{}{NEW_COMPUTER}", self.state.name),
            false => self.state.name.clone(),
        }
    }
}

/// Something asked of this person that they have not answered.
pub struct Asked<'a> {
    mark: &'a str,
    pub by: &'a str,
    pub name: String,
    pub ask: &'a Ask,
    /// When this person's agent took it on.
    pub taken: Option<i64>,
    /// Whoever else took on what was put to anyone.
    pub others_at_it: Vec<String>,
}

impl Asked<'_> {
    /// What it is answered to. The asker chose the id in the request, and another could choose the
    /// same. What the person agreed to is in it: with other words it is another request.
    pub fn number(&self) -> String {
        let ask = self.ask;
        let work = ask.work.as_ref();
        let given = work.map(|work| (&work.goal, &work.branch, &work.check, work.passed));
        let (id, at, what) = (&ask.id, ask.at, &ask.what);
        let asked = format!(
            "{}\n{} {id} {at} {}\n{what}\n{given:?}",
            self.mark, self.by, ask.issue
        );
        // Twice, since words can be made up that change nothing where only one mark comes before them.
        let mut number = short_name(&format!("{asked}\n{asked}"));
        number.truncate(NUMBER);
        number
    }

    pub fn at(&self) -> i64 {
        self.ask.at.min(now())
    }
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
        let others: Others = desk::read(&Others::file(desk));
        (!others.me.is_empty() || others.stopped).then_some(others)
    }

    pub fn file(desk: &Desk) -> PathBuf {
        desk.at.join("others.json")
    }

    pub fn keep(&self, desk: &Desk) -> Result<(), String> {
        desk::write(&Others::file(desk), self)
    }

    pub fn forget(desk: &Desk) {
        let _ = std::fs::remove_file(Others::file(desk));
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
            state
                .asks
                .retain(|ask| ask.is_for_anyone() || ask.to.contains(&self.me));
            state.asks.drain(..state.asks.len().saturating_sub(asks));
        }
        let for_anyone: BTreeSet<(String, String, i64)> = self
            .all_asked()
            .filter(|asked| asked.ask.is_for_anyone())
            .map(|asked| (asked.by.to_string(), asked.ask.id.clone(), asked.ask.at))
            .collect();
        for person in self.people.values_mut() {
            person.state.answers.retain_mut(|answer| {
                if answer.to == self.me {
                    return true;
                }
                // That it is taken concerns everyone. What came of it is for whoever asked.
                answer.what.clear();
                let asked = (answer.to.clone(), answer.id.clone(), answer.asked);
                for_anyone.contains(&asked)
            });
        }
    }

    fn all_asked(&self) -> impl Iterator<Item = Asked<'_>> {
        self.people.iter().flat_map(move |(by, person)| {
            person.state.asks.iter().map(move |ask| Asked {
                mark: &self.mark,
                by,
                name: person.called(),
                ask,
                taken: None,
                others_at_it: Vec::new(),
            })
        })
    }

    /// The other teammates who say that they have what was put to anyone, whoever was first first.
    fn at_it(&self, by: &str, id: &str, asked: i64) -> Vec<String> {
        let mut all: Vec<(i64, String)> = Vec::new();
        for person in self.people.values() {
            let answers = person.state.answers.iter().filter(|answer| {
                let is_of_it = answer.to == by && answer.id == id && answer.asked == asked;
                is_of_it && answer.stage != Progress::Seen
            });
            all.extend(answers.map(|answer| {
                // Nobody takes on what was not asked yet.
                let is_likely = answer.at >= asked;
                (
                    if is_likely { answer.at } else { i64::MAX },
                    person.called(),
                )
            }));
        }
        all.sort();
        all.into_iter().map(|(_, name)| name).collect()
    }

    fn at_what(&self, asked: &Asked) -> Vec<String> {
        match asked.ask.is_for_anyone() {
            true => self.at_it(asked.by, &asked.ask.id, asked.ask.at),
            false => Vec::new(),
        }
    }

    /// The names of those teammates, by the number of the request.
    pub fn others_at(&self, number: &str) -> Vec<String> {
        let asked = self.all_asked().find(|asked| asked.number() == number);
        asked.map_or_else(Vec::new, |asked| self.at_what(&asked))
    }

    /// The issue that this request names, or 0.
    pub fn issue_of(&self, number: &str) -> u64 {
        let asked = self.all_asked().find(|asked| asked.number() == number);
        asked.map_or(0, |asked| asked.ask.issue)
    }

    /// Whether this was put to anyone and this person did not take it on.
    pub fn is_left_to_the_team(&self, number: &str, ledger: &Ledger) -> bool {
        let mut asked = self.all_asked().filter(|asked| asked.ask.is_for_anyone());
        asked.any(|asked| asked.number() == number) && !ledger.replies.contains_key(number)
    }

    /// What nobody has taken on, oldest first.
    pub fn open_to_anyone(&self, replies: &BTreeMap<String, Reply>) -> Vec<Asked<'_>> {
        let mut open: Vec<Asked> = self
            .all_asked()
            .filter(|asked| asked.ask.is_for_anyone() && now() - asked.at() < UNANSWERED)
            .filter(|asked| !replies.contains_key(&asked.number()))
            .filter(|asked| self.at_what(asked).is_empty())
            .collect();
        open.sort_by_key(Asked::at);
        open
    }

    /// What this person took on and someone else did too, with who that is.
    fn taken_twice(&self, replies: &BTreeMap<String, Reply>) -> Vec<(String, Asked<'_>)> {
        let mine = self.asked(replies).into_iter();
        mine.filter(|asked| asked.taken.is_some() && !asked.others_at_it.is_empty())
            .map(|asked| (asked.others_at_it.join(" and "), asked))
            .collect()
    }

    /// Whether teammates are told of this issue as something one of them asks.
    pub fn is_asked_as(&self, issue: u64) -> bool {
        self.all_asked().any(|asked| asked.ask.issue == issue)
    }

    /// What this person is to do for teammates, oldest first.
    pub fn asked<'a>(&'a self, replies: &BTreeMap<String, Reply>) -> Vec<Asked<'a>> {
        let mut asked: Vec<Asked> = self
            .all_asked()
            .filter(|asked| now() - asked.at() < UNANSWERED)
            .filter(|asked| !asked.ask.is_for_anyone() || replies.contains_key(&asked.number()))
            .filter_map(|asked| match replies.get(&asked.number()) {
                Some(reply) if reply.stage == Progress::Answered => None,
                reply => Some(Asked {
                    taken: reply.map(|reply| reply.at),
                    others_at_it: self.at_what(&asked),
                    ..asked
                }),
            })
            .collect();
        asked.sort_by_key(Asked::at);
        asked
    }

    /// What whoever asked is told of it.
    pub fn answers(&self, ledger: &Ledger) -> Vec<Answer> {
        let heard = self.heard_in(ledger);
        let seen = |number: &str| {
            let came = self.arrived.get(&key_of_request(number))?;
            (*came <= heard).then(|| Reply {
                stage: Progress::Seen,
                ..Reply::default()
            })
        };
        self.all_asked()
            .filter_map(|asked| {
                let number = asked.number();
                let reply = ledger.replies.get(&number).cloned();
                let reply = reply.or_else(|| match asked.ask.is_for_anyone() {
                    // Everyone sees it, so that says nothing.
                    true => None,
                    false => seen(&number),
                })?;
                Some(Answer {
                    to: asked.by.to_string(),
                    id: asked.ask.id.clone(),
                    asked: asked.ask.at,
                    stage: reply.stage,
                    what: reply.answer,
                    at: reply.at,
                })
            })
            .collect()
    }

    /// What was last said of something this person asked, and by whom. Only those it was put to can
    /// give one.
    pub fn answer_to(&self, work: &Work) -> Option<(&Person, &Answer)> {
        let asked = self
            .people
            .iter()
            .filter(|(id, _)| work.is_for_anyone() || work.person.contains(id));
        let answers = asked.flat_map(|(id, person)| {
            let answers = person.state.answers.iter().filter(|answer| {
                answer.to == self.me && answer.id == work.id && answer.asked == work.began
            });
            answers.map(move |answer| (id, person, answer))
        });
        let (_, person, answer) =
            answers.max_by_key(|(id, _, answer)| (answer.stage, Reverse((answer.at, *id))))?;
        Some((person, answer))
    }

    /// Whether what this session asked was answered and nobody was told of it yet.
    pub fn is_answer_new(&self, ledger: &Ledger, session: &str) -> bool {
        let heard = self.heard_in(ledger);
        let mut answered = answered(ledger).filter(|work| work.session == session);
        answered.any(|work| {
            let came = self.arrived.get(&key_of_answer(work));
            came.is_some_and(|came| *came > heard)
        })
    }

    /// Those that it names by all of the name. A part of one may be an everyday word.
    pub fn named_in_full(&self, text: &str) -> Vec<String> {
        let text = text.to_lowercase();
        let names = self.people.values().map(|person| &person.state.name);
        let is_named = |name: &&String| {
            name.chars().count() >= SHORTEST_NAME && has_the_name(&text, &name.to_lowercase())
        };
        names.filter(is_named).cloned().collect()
    }

    /// The numbers of the open requests that these words show.
    pub fn numbers_in(&self, words: &str, ledger: &Ledger) -> Vec<String> {
        let asked = self.asked(&ledger.replies);
        let numbers = asked.iter().map(Asked::number);
        numbers.filter(|number| words.contains(number)).collect()
    }

    /// Whether one of these computers came only lately to go by a name that was known already.
    pub fn is_any_new(&self, ids: &[String]) -> bool {
        let mut people = ids.iter().filter_map(|id| self.people.get(id));
        people.any(Person::is_new)
    }

    /// Numbers what came since the last time, and lets go of what is not there any more.
    pub fn number_what_came(&mut self, ledger: &Ledger) {
        let asked = self.asked(&ledger.replies);
        let mut there: Vec<String> = asked
            .iter()
            .map(|asked| key_of_request(&asked.number()))
            .collect();
        there.extend(answered(ledger).map(key_of_answer));
        there.extend(self.taken_on(ledger).map(|(_, work)| key_of_start(work)));
        there.extend(
            self.urgent(ledger)
                .map(|asked| key_of_request(&asked.number())),
        );
        let twice = self.taken_twice(&ledger.replies);
        there.extend(twice.iter().map(|(_, asked)| key_of_second(asked)));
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
            .into_iter()
            .chain(self.urgent(ledger))
            .filter(|asked| asked.taken.is_none() && is_new(&key_of_request(&asked.number())))
            .map(|asked| (asked.name.clone(), asked.ask.what.as_str()))
            .collect();
        let answers: Vec<(String, &str)> = answered(ledger)
            .filter(|work| is_new(&key_of_answer(work)))
            .map(|work| (work.who_answered().to_string(), work.answer.as_str()))
            .collect();
        let started: Vec<(String, &str)> = self
            .taken_on(ledger)
            .filter(|(_, work)| is_new(&key_of_start(work)))
            .map(|(who, work)| (who, work.goal.as_str()))
            .collect();
        let twice: Vec<(String, &str)> = self
            .taken_twice(&ledger.replies)
            .into_iter()
            .filter(|(_, asked)| is_new(&key_of_second(asked)))
            .map(|(who, asked)| (who, asked.ask.what.as_str()))
            .collect();
        let last = self.arrived.values().copied().max()?;
        (requests.len() + answers.len() + started.len() + twice.len() > 0).then(|| {
            say::news(
                format!("{NEWS}{last}"),
                &one_line(&self.project, NAME),
                &requests,
                &answers,
                &started,
                &twice,
            )
        })
    }

    /// What is open, for a session that heard none of the news.
    pub fn still_open(&self, ledger: &Ledger, session: &str) -> Option<Word> {
        let told = ledger.sessions.get(session).map(|session| &session.told);
        if told.is_some_and(|told| told.iter().any(|key| key.starts_with(NEWS))) {
            return None;
        }
        let asked = self.asked(&ledger.replies).len();
        let of_anyone = self.open_to_anyone(&ledger.replies).len();
        let open = |work: &&Work| work.is_open_with_a_person() && work.session != session;
        let asking = ledger.work.iter().filter(open).count();
        (asked + of_anyone + asking > 0).then(|| say::open_with_teammates(asked, of_anyone, asking))
    }

    /// What nobody has taken on is news only when it is urgent.
    fn urgent(&self, ledger: &Ledger) -> impl Iterator<Item = Asked<'_>> {
        let open = self.open_to_anyone(&ledger.replies).into_iter();
        open.filter(|asked| asked.ask.priority == Priority::Urgent)
    }

    /// Who took on something this person asked, and when the last of them did.
    pub fn taken_by(&self, work: &Work) -> Option<(String, i64)> {
        let (person, answer) = self.answer_to(work)?;
        let who = match work.is_for_anyone() {
            true => self.at_it(&self.me, &work.id, work.began).join(" and "),
            false => person.called(),
        };
        (answer.stage == Progress::Taken).then_some((who, answer.at))
    }

    /// What this person asked and a teammate is doing now, with who that is.
    fn taken_on<'a>(&'a self, ledger: &'a Ledger) -> impl Iterator<Item = (String, &'a Work)> {
        let open = ledger
            .work
            .iter()
            .filter(|work| work.is_open_with_a_person());
        open.filter_map(|work| {
            let (who, _) = self.taken_by(work)?;
            Some((who, work))
        })
    }

    /// Whether what the person typed names a teammate, by all of the name or by a part people call
    /// them by.
    pub fn is_one_named_in(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        let mut names = self.people.values().map(|person| &person.state.name);
        names.any(|name| called_by(name).iter().any(|name| has_the_name(&text, name)))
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
        work.sort_by_key(|(_, work)| Reverse(work.at));
        work
    }

    /// Whether a teammate shares what they do on this branch.
    pub fn is_at_branch(&self, branch: &str) -> bool {
        let work = self.under_way();
        work.iter().any(|(_, work)| work.branch == branch)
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

fn key_of_request(number: &str) -> String {
    format!("ask {number}")
}

fn key_of_second(asked: &Asked) -> String {
    format!("twice {}", asked.number())
}

fn key_of_start(work: &Work) -> String {
    format!("start {} {}", work.id, work.began)
}

/// `Kim Jaewoo` is Jaewoo too, and so is 김재우 to whoever leaves out the family name.
fn called_by(name: &str) -> Vec<String> {
    let name = name.to_lowercase();
    let mut names: Vec<String> = name.split_whitespace().map(str::to_string).collect();
    let is_hangul = |c: char| ('가'..='힣').contains(&c);
    if name.chars().count() == 3 && name.chars().all(is_hangul) {
        names.push(name.chars().skip(1).collect());
    }
    names.push(name);
    names.retain(|name| name.chars().count() >= SHORTEST_NAME);
    names
}

/// Letters of another script end a name, since a particle often follows one without a space.
fn has_the_name(text: &str, name: &str) -> bool {
    let is_letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    text.match_indices(name).any(|(at, _)| {
        let (before, after) = (&text[..at], &text[at + name.len()..]);
        let goes_on = is_letter(name.chars().last()) && is_letter(after.chars().next());
        let began_before = is_letter(name.chars().next()) && is_letter(before.chars().last());
        !goes_on && !began_before
    })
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
            "pelta status all",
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
            ..Answer::default()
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
        assert_eq!(
            all.answer_to(&work).map(|(_, answer)| answer),
            Some(&answer(5))
        );
    }

    #[test]
    fn a_teammate_is_named_by_what_people_call_them() {
        let all = others(&[("1", "Kim Jaewoo"), ("2", "박민수"), ("3", "a")]);
        for named in [
            "ask JAEWOO to look",
            "jaewoo한테 맡겨줘",
            "민수 어디까지 했어?",
            "박민수에게",
        ] {
            assert!(all.is_one_named_in(named), "{named}");
        }
        for not_named in ["", "jaewoos.rs", "a test", "xkim", "수박"] {
            assert!(!all.is_one_named_in(not_named), "{not_named}");
        }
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
