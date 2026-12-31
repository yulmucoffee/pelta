//! All of this was written elsewhere: it is data in every sentence it gets into.

use super::desk::{self, now, Desk};
use super::ledger::{Ledger, Reply};
use super::person::{Did, NEW_COMPUTER};
use super::say::{self, Word, NEWS};
use super::text::{one_line, short_name};
use super::wire::{known_as, Answer, Ask, Progress, Shared, Stage, State, NAME};
use super::work::{Priority, Work, ID};
use super::{cannot, Outcome};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const DAY: i64 = 24 * 60 * 60;
const HOLDS_FILES_FOR: i64 = 2 * DAY;
const IS_OPEN_FOR: i64 = 7 * DAY;
pub const UNANSWERED: i64 = 30 * DAY;
const MARKED_NEW_FOR: i64 = 14 * DAY;
const MOST_FILES: usize = 3_000;
const MOST_ASKED: usize = 200;
const NUMBER: usize = 8;
const SHORTEST_NAME: usize = 2;
pub const TEAM: &str = "team";

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Others {
    pub me: String,
    pub my_name: String,
    /// Known on this computer alone, so that nobody elsewhere can tell what number a request gets.
    pub mark: String,
    pub project: String,
    pub place: String,
    pub read: i64,
    pub trouble: Option<String>,
    pub restored: i64,
    /// Pelta turned it off itself: anyone can read the repository now.
    pub stopped: bool,
    pub left_out: usize,
    pub people: BTreeMap<String, Person>,
    pub arrived: BTreeMap<String, u64>,
    pub heard: u64,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Person {
    pub commit: String,
    pub state: State,
    pub is_new_since: Option<i64>,
}

impl Person {
    fn is_new(&self) -> bool {
        self.is_new_since
            .is_some_and(|since| now() - since < MARKED_NEW_FOR)
    }

    pub fn called(&self) -> String {
        match self.is_new() {
            true => format!("{}{NEW_COMPUTER}", self.state.name),
            false => self.state.name.clone(),
        }
    }
}

pub struct Asked<'a> {
    mark: &'a str,
    pub by: &'a str,
    pub name: String,
    pub ask: &'a Ask,
    pub taken: Option<i64>,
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
        let mut number = marked(&asked);
        number.truncate(NUMBER);
        number
    }

    pub fn at(&self) -> i64 {
        self.ask.at.min(now())
    }
}

/// Twice, since words can be made up that change nothing where only one mark comes before them.
fn marked(words: &str) -> String {
    short_name(&format!("{words}\n{words}"))
}

pub struct Held<'a> {
    key: String,
    pub name: String,
    pub work: &'a Shared,
}

/// What a teammate has under way, or has just done.
pub struct Theirs<'a> {
    mark: &'a str,
    pub person: &'a str,
    pub name: String,
    pub work: &'a Shared,
}

impl Theirs<'_> {
    pub fn known_as(&self) -> String {
        self.work.known_as(self.person)
    }

    /// What goes by it here. Whoever wrote the work chose what it is known as, and could choose that
    /// of another.
    pub fn id(&self) -> String {
        let mut id = marked(&format!("{}\n{}", self.mark, self.known_as()));
        id.truncate(ID);
        id
    }
}

pub fn is_number(word: &str) -> bool {
    word.len() == NUMBER && word.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Others {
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

    pub fn others_at(&self, number: &str) -> Vec<String> {
        let asked = self.all_asked().find(|asked| asked.number() == number);
        asked.map_or_else(Vec::new, |asked| self.at_what(&asked))
    }

    pub fn issue_of(&self, number: &str) -> u64 {
        let asked = self.all_asked().find(|asked| asked.number() == number);
        asked.map_or(0, |asked| asked.ask.issue)
    }

    pub fn is_left_to_the_team(&self, number: &str, ledger: &Ledger) -> bool {
        let mut asked = self.all_asked().filter(|asked| asked.ask.is_for_anyone());
        asked.any(|asked| asked.number() == number) && !ledger.replies.contains_key(number)
    }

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

    fn taken_twice(&self, replies: &BTreeMap<String, Reply>) -> Vec<(String, Asked<'_>)> {
        let mine = self.asked(replies).into_iter();
        mine.filter(|asked| asked.taken.is_some() && !asked.others_at_it.is_empty())
            .map(|asked| (asked.others_at_it.join(" and "), asked))
            .collect()
    }

    pub fn is_asked_as(&self, issue: u64) -> bool {
        self.all_asked().any(|asked| asked.ask.issue == issue)
    }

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

    /// Everyone who shares the project calls an issue or a request the same here.
    pub fn is_for(&self, ledger: &Ledger, work: &Work) -> String {
        // Someone from where this was shared before is nobody here.
        let is_here = |(person, _): &(&str, &str)| self.people.contains_key(*person);
        if work.with.split_once(' ').filter(is_here).is_some() {
            return work.with.clone();
        }
        if work.issue != 0 && work.issue_in.eq_ignore_ascii_case(&self.place) {
            return format!("#{}", work.issue);
        }
        let is_it = |asked: &Asked| {
            let reply = ledger.replies.get(&asked.number());
            reply.is_some_and(|reply| reply.work == work.id)
        };
        let asked = self.all_asked().find(is_it);
        asked.map_or_else(String::new, |asked| {
            format!("{} {}", asked.ask.id, asked.ask.at)
        })
    }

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

    pub fn is_answer_new(&self, ledger: &Ledger, session: &str) -> bool {
        let heard = self.heard_in(ledger);
        let mut answered = answered(ledger).filter(|work| work.session == session);
        answered.any(|work| {
            let came = self.arrived.get(&key_of_answer(work));
            came.is_some_and(|came| *came > heard)
        })
    }

    /// A part of a name may be an everyday word.
    pub fn named_in_full(&self, text: &str) -> Vec<String> {
        let text = text.to_lowercase();
        let names = self.people.values().map(|person| &person.state.name);
        let is_named = |name: &&String| {
            name.chars().count() >= SHORTEST_NAME && has_the_name(&text, &name.to_lowercase())
        };
        names.filter(is_named).cloned().collect()
    }

    pub fn numbers_in(&self, words: &str, ledger: &Ledger) -> Vec<String> {
        let asked = self.asked(&ledger.replies);
        let numbers = asked.iter().map(Asked::number);
        numbers.filter(|number| words.contains(number)).collect()
    }

    pub fn is_any_new(&self, ids: &[String]) -> bool {
        let mut people = ids.iter().filter_map(|id| self.people.get(id));
        people.any(Person::is_new)
    }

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
        there.extend(self.held_up_by_me().into_iter().map(|held| held.key));
        // Once for a request, though it may move and fall quiet again.
        let taken_on = self.taken_on(ledger);
        there.extend(taken_on.filter_map(|(_, work)| {
            let key = key_of_quiet(work);
            (self.arrived.contains_key(&key) || self.is_quiet(work)).then_some(key)
        }));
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

    /// It is news to the person once, not to each of their sessions.
    fn heard_in(&self, ledger: &Ledger) -> u64 {
        let told = ledger.sessions.values().flat_map(|session| &session.told);
        told.filter_map(|told| told.strip_prefix(NEWS)?.parse().ok())
            .fold(self.heard, u64::max)
    }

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
        let held_up: Vec<(String, &str)> = self
            .held_up_by_me()
            .into_iter()
            .filter(|held| is_new(&held.key))
            .map(|held| (held.name, held.work.blocked.as_str()))
            .collect();
        let quiet: Vec<(String, &str)> = self
            .taken_on(ledger)
            .filter(|(_, work)| is_new(&key_of_quiet(work)) && self.is_quiet(work))
            .map(|(who, work)| (who, work.goal.as_str()))
            .collect();
        let last = self.arrived.values().copied().max()?;
        let of_each = [
            (Did::Ask, requests),
            (Did::WaitForYou, held_up),
            (Did::Answer, answers),
            (Did::Begin, started),
            (Did::BeginToo, twice),
            (Did::FallQuiet, quiet),
        ];
        of_each.iter().any(|(_, all)| !all.is_empty()).then(|| {
            let project = one_line(&self.project, NAME);
            say::news(format!("{NEWS}{last}"), &project, &of_each)
        })
    }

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

    fn urgent(&self, ledger: &Ledger) -> impl Iterator<Item = Asked<'_>> {
        let open = self.open_to_anyone(&ledger.replies).into_iter();
        open.filter(|asked| asked.ask.priority == Priority::Urgent)
    }

    pub fn taken_by(&self, work: &Work) -> Option<(String, i64)> {
        let (person, answer) = self.answer_to(work)?;
        let who = match work.is_for_anyone() {
            true => self.at_it(&self.me, &work.id, work.began).join(" and "),
            false => person.called(),
        };
        (answer.stage == Progress::Taken).then_some((who, answer.at))
    }

    fn is_quiet(&self, work: &Work) -> bool {
        self.answer_to(work).is_some_and(|(person, answer)| {
            let moved = person.state.work.iter().map(|work| work.at);
            now() - moved.fold(answer.at, i64::max) > DAY
        })
    }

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

    pub fn is_one_named_in(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        let mut names = self.people.values().map(|person| &person.state.name);
        names.any(|name| called_by(name).iter().any(|name| has_the_name(&text, name)))
    }

    pub fn held_up_by_me(&self) -> Vec<Held<'_>> {
        let mut my_names = called_by(&self.my_name);
        // A family name that a teammate has too says nothing of whom it means.
        let theirs = self.people.values();
        let theirs: Vec<String> = theirs
            .flat_map(|person| called_by(&person.state.name))
            .collect();
        my_names.retain(|name| *name == self.my_name.to_lowercase() || !theirs.contains(name));
        let names_me = |work: &&Shared| {
            let blocked = work.blocked.to_lowercase();
            work.stage != Stage::Done && my_names.iter().any(|name| has_the_name(&blocked, name))
        };
        let people = self.people.iter().flat_map(|(id, person)| {
            let held = person.state.work.iter().filter(names_me);
            held.map(move |work| Held {
                key: format!("held up {id} {}", work.began),
                name: person.called(),
                work,
            })
        });
        let mut held: Vec<Held> = people.collect();
        held.sort_by_key(|held| Reverse(held.work.at));
        held
    }

    pub fn is_told(&self, ledger: &Ledger, key: &str) -> bool {
        let mut told = ledger.sessions.values().flat_map(|session| &session.told);
        told.any(|told| told == key)
    }

    pub fn under_way(&self) -> Vec<Theirs<'_>> {
        let all = self.people.iter().flat_map(|(id, person)| {
            let work = person.state.work.iter();
            work.map(move |work| Theirs {
                mark: &self.mark,
                person: id,
                name: person.called(),
                work,
            })
        });
        let mut all: Vec<Theirs> = all.collect();
        all.sort_by_key(|theirs| Reverse(theirs.work.at));
        all
    }

    pub fn goes_by(&self, id: &str) -> Option<Theirs<'_>> {
        self.under_way()
            .into_iter()
            .find(|theirs| theirs.id() == id)
    }

    /// What someone could begin a second time without knowing. What is one task with work here
    /// already is none of it, nor is what this person does on another computer.
    pub fn could_be_begun_twice(&self, ledger: &Ledger) -> Vec<Theirs<'_>> {
        let mine = ledger.work.iter().filter(|work| work.is_under_way());
        let mine: Vec<String> = mine
            .flat_map(|work| [known_as(&self.me, &work.id), self.is_for(ledger, work)])
            .filter(|name| !name.is_empty())
            .collect();
        let mut all = self.under_way();
        all.retain(|theirs| {
            let work = theirs.work;
            let is_open = work.stage != Stage::Done && now() - work.at < IS_OPEN_FOR;
            let is_one = mine.contains(&theirs.known_as()) || mine.contains(&work.is_for);
            is_open && !is_one && !work.goal.is_empty() && theirs.name != self.my_name
        });
        all
    }

    pub fn is_at_branch(&self, branch: &str) -> bool {
        let work = self.under_way();
        work.iter().any(|theirs| theirs.work.branch == branch)
    }

    pub fn holders(&self, file: &str) -> Vec<(i64, String, &Shared)> {
        let mut holders: Vec<_> = self
            .under_way()
            .into_iter()
            .map(|theirs| (theirs.name, theirs.work))
            .filter(|(_, work)| work.stage != Stage::Done && now() - work.at < HOLDS_FILES_FOR)
            .filter_map(|(name, work)| Some((*work.files.get(file)?, name, work)))
            .collect();
        holders.sort_by_key(|(since, _, _)| *since);
        holders
    }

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

fn key_of_quiet(work: &Work) -> String {
    format!("quiet {} {}", work.id, work.began)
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
            .map(|theirs| theirs.work.files.len())
            .sum::<usize>();
        assert_eq!(files, MOST_FILES);
        assert_eq!(all.all_asked().count(), MOST_ASKED);
    }
}
