//! What an agent waits for at its own events. It must be fast and must never fail the agent's turn:
//! on any problem it prints nothing and the agent carries on. It reads the ledger and the end of
//! the journal, adds a line to the journal, and starts no other program.

use super::agent::{self, Agent, Event, Moment, Reply};
use super::altered;
use super::check::{check_in, says_it_failed};
use super::checkout::Checkout;
use super::commands;
use super::conversation;
use super::desk::{self, now, Desk};
use super::issues::Issues;
use super::joined;
use super::journal::{Line, What};
use super::ledger::{Ledger, TURN};
use super::open;
use super::person::Tongue;
use super::say::{self, Word};
use super::scrub;
use super::share;
use super::shell;
use super::team::{is_number, Others};
use super::text::one_line;
use super::wire::ANYONE;
use super::work::{self, code_names, error_in, Kind, Note, State, Work, LAST_WORDS};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

const INPUT_LIMIT: u64 = 16 << 20;
const MOST_NOTES: usize = 3;
/// How many characters of notes an agent reads in passing. Past that it is told where they are.
const SHORT: usize = 1500;
const MOST_FROM_BESIDE: usize = 6;
const MOST_NAMED: usize = 400;
const UNTIL_TOLD: Duration = Duration::from_millis(500);
const MOST_HELD: usize = 1;
const MOST_ALTERED: usize = 2;
const MOST_BEGUN: usize = 10;
/// What a person asks about where things stand is short in any language. A task takes more words.
const A_QUESTION: usize = 40;
const DROPPED: i64 = 24 * 60 * 60;

pub fn input() -> Option<serde_json::Value> {
    let mut input = String::new();
    std::io::stdin()
        .take(INPUT_LIMIT)
        .read_to_string(&mut input)
        .ok()?;
    serde_json::from_str(&input).ok()
}

pub fn hook(id: &str, event: &str) {
    let (Some(agent), Some(input)) = (agent::hooked(id), input()) else {
        return;
    };
    let Some(at) = agent.read(event, &input) else {
        return;
    };
    let hook = Hook::of(agent, &at);
    if let Some(said) = hook.answer(at.moment, event) {
        println!("{said}");
    }
}

pub struct Hook<'a> {
    pub agent: &'static dyn Agent,
    pub session: &'a str,
    pub cwd: &'a Path,
    model: Option<String>,
    conversation: &'a Path,
}

impl<'a> Hook<'a> {
    pub fn of(agent: &'static dyn Agent, at: &Event<'a>) -> Hook<'a> {
        let model = at.model.as_deref().map(work::name_of_model);
        Hook {
            agent,
            session: at.session,
            cwd: Path::new(at.cwd),
            conversation: Path::new(at.conversation),
            model: model.map(|model| match agent.comes_with(&model) {
                true => String::new(),
                false => model,
            }),
        }
    }

    fn answer(&self, moment: Moment, event: &str) -> Option<serde_json::Value> {
        if let Some(refused) = desk::forget_question(self.session) {
            share::note_refusal(&refused);
        }
        let is_at_work = !matches!(moment, Moment::Prompted(_));
        let words = match moment {
            Moment::Started | Moment::Compacted | Moment::Stepped => return None,
            Moment::Command { line, can_ask } => match self.command(line, can_ask, event) {
                Some(said) => return Some(said),
                None => Vec::new(),
            },
            Moment::Editing { files, text } => self.editing(&files, text, now()),
            Moment::Reading(file) => self.reading(file).unwrap_or_default(),
            Moment::Ran {
                line,
                failed,
                output,
                took,
            } => {
                let mut words = self.wrote(line, took);
                words.extend(self.ran(line, failed, &output, took).unwrap_or_default());
                words
            }
            Moment::Prompted(words) => {
                Tongue::hear(words);
                self.news(Some(words))
            }
            Moment::Ended(words) => {
                self.ended(words);
                return None;
            }
        };
        let words = match is_at_work && !self.agent.hears_at_a_prompt() {
            true => [self.news(None), words].concat(),
            false => words,
        };
        let agent = words.iter().map(|word| word.agent.as_str());
        let agent: Vec<&str> = agent.filter(|words| !words.is_empty()).collect();
        let agent = agent.join("\n");
        let lines = words.iter().flat_map(|word| &word.person);
        let tongue = Tongue::of_the_person();
        let person: Vec<String> = lines.map(|line| line.said_in(tongue)).collect();
        let person = person.join("\n");
        (!agent.is_empty() || !person.is_empty()).then(|| {
            self.agent.say(
                event,
                Reply::Tell {
                    agent: &agent,
                    person: &person,
                },
            )
        })?
    }

    pub fn line(&self, checkout: Option<&Checkout>, what: What) -> Line {
        Line {
            at: now(),
            agent: self.agent.name().to_string(),
            session: self.session.to_string(),
            model: self.model.clone(),
            folder: checkout.map_or(PathBuf::new(), |checkout| checkout.folder.clone()),
            branch: checkout.map_or(String::new(), Checkout::branch),
            what,
            ..Line::default()
        }
    }

    pub fn at_files(&self, ledger: &Ledger, checkout: &Checkout, what: What) -> Line {
        let session = ledger.sessions.get(self.session);
        let mut line = self.line(Some(checkout), what);
        if session.is_none_or(|session| session.conversation != self.conversation) {
            line.conversation = self.conversation.to_path_buf();
        }
        line
    }

    fn left_off(&self, ledger: &Ledger, line: &Line, files: &[String]) -> Option<Word> {
        let work = ledger.left_off(line, files)?;
        // To look up what was asked takes a while longer than the rest.
        if self.is_told(ledger, &say::key_of_card(work)) {
            return None;
        }
        let asked = conversation::told(ledger, work);
        Some(say::card(work, asked, self.agent.name(), now()))
    }

    fn new_to_it(&self, ledger: &Ledger, mut words: Vec<Word>) -> Vec<Word> {
        let mut seen = Vec::new();
        words.retain(|word| {
            let is_new = !seen.contains(&word.key);
            seen.push(word.key.clone());
            is_new
        });
        let told = ledger
            .sessions
            .get(self.session)
            .map(|session| &session.told);
        words
            .into_iter()
            .filter(|word| !told.is_some_and(|told| told.contains(&word.key)))
            .collect()
    }

    fn is_told(&self, ledger: &Ledger, key: &str) -> bool {
        let session = ledger.sessions.get(self.session);
        session.is_some_and(|session| session.told.iter().any(|told| told == key))
    }

    fn editing(&self, files: &[&str], text: &str, at: i64) -> Vec<Word> {
        let mut all = Vec::new();
        for (checkout, names) in by_checkout(self.cwd, files) {
            let Some(desk) = Desk::of(&checkout) else {
                continue;
            };
            let mut ledger = desk.ledger();
            let mut line = self.at_files(&ledger, &checkout, What::Touching(names.clone()));
            line.at = at;
            let mut words = self.begun_by_teammates(&desk, &ledger);
            words.extend(self.held(&ledger, &checkout, &names));
            words.extend(self.held_by_teammates(&desk, &ledger, &names));
            words.extend(self.in_a_pull(&desk, &ledger, &checkout, &names));
            words.extend(self.altered(&desk, &ledger, &checkout, text));
            words.extend(from_teammates(&desk, &ledger, false));
            words.extend(self.left_off(&ledger, &line, &names));
            words.extend(self.notes(&desk, &ledger, |note| {
                note.files.iter().any(|file| names.contains(file)) || has_a_name_in(note, text)
            }));
            words.extend(self.rules_beside(&ledger, text));
            ledger.apply(&line);
            words.extend(nobody_is_at(&desk, &ledger, self.session));
            words.extend(self.ask_for_a_goal(&ledger));
            let words = self.new_to_it(&ledger, words);
            line.told = keys(&words);
            let _ = desk.add(&line);
            all.extend(words);
        }
        all
    }

    fn ask_for_a_goal(&self, ledger: &Ledger) -> Option<Word> {
        let work = ledger
            .work_of(self.session)
            .filter(|work| work.goal.is_empty() && !self.agent.is_on_a_passing_computer())?;
        let left_off = ledger.told_of(self.session, work);
        Some(say::no_goal(ledger, work, left_off))
    }

    fn held(&self, ledger: &Ledger, checkout: &Checkout, files: &[String]) -> Vec<Word> {
        let mine = ledger.work_of(self.session);
        let at = now();
        let mut held: Vec<_> = ledger
            .work
            .iter()
            .filter(|work| work.state == State::Working && at - work.at < TURN)
            .filter(|work| work.session != self.session)
            .flat_map(|work| {
                files.iter().filter_map(move |file| {
                    let since = *work.files.get(file)?;
                    let mine = mine.and_then(|mine| mine.files.get(file));
                    let was_first = mine.is_none_or(|mine| since < *mine);
                    was_first.then_some((since, work, file))
                })
            })
            .collect();
        held.sort_by_key(|(since, _, _)| *since);
        let words = held
            .into_iter()
            .map(|(_, work, file)| {
                let is_same_folder = work.folder == checkout.folder;
                say::held(work, file, self.agent.name(), is_same_folder, at)
            })
            .collect();
        let mut words = self.new_to_it(ledger, words);
        words.truncate(MOST_HELD);
        words
    }

    fn held_by_teammates(&self, desk: &Desk, ledger: &Ledger, files: &[String]) -> Vec<Word> {
        let Some(others) = Others::of(desk) else {
            return Vec::new();
        };
        let mut words = self.new_to_it(ledger, others.held(files, ledger.work_of(self.session)));
        words.truncate(MOST_HELD);
        words
    }

    /// Told at the first look rather than at the prompt: by then what teammates do was read anew, and
    /// a session that only talks hears nothing.
    fn begun_by_teammates(&self, desk: &Desk, ledger: &Ledger) -> Vec<Word> {
        let is_in_the_middle = |work: &Work| !work.is_committed || work.uncommitted > 0;
        if ledger.work_of(self.session).is_some_and(is_in_the_middle) {
            return Vec::new();
        }
        let Some(others) = Others::of(desk) else {
            return Vec::new();
        };
        let session = ledger.sessions.get(self.session);
        let told = session.iter().flat_map(|session| &session.told);
        let told = told.filter(|told| told.starts_with(say::BEGUN)).count();
        let mut all = others.could_be_begun_twice(ledger);
        all.retain(|theirs| !self.is_told(ledger, &say::key_of_begun(theirs)));
        let found = all.len();
        all.truncate(MOST_BEGUN.saturating_sub(told));
        let mut words = say::begun_by_teammates(&all, now());
        if !all.is_empty() && all.len() < found {
            words.push(say::more_begun(found - all.len()));
        }
        words
    }

    fn in_a_pull(
        &self,
        desk: &Desk,
        ledger: &Ledger,
        checkout: &Checkout,
        files: &[String],
    ) -> Vec<Word> {
        let words = open::words(desk, ledger, checkout, files);
        let mut words = self.new_to_it(ledger, words);
        words.truncate(MOST_HELD);
        words
    }

    fn altered(&self, desk: &Desk, ledger: &Ledger, checkout: &Checkout, text: &str) -> Vec<Word> {
        let words = altered::words(desk, ledger, checkout, self.session, text, now());
        let mut words = self.new_to_it(ledger, words);
        words.truncate(MOST_ALTERED);
        words
    }

    /// An agent settles how to do its task before it opens the files, and judges better than any match of
    /// words what bears on it. So at its first look it gets all that is kept here, if that is short.
    fn notes(&self, desk: &Desk, ledger: &Ledger, fits: impl Fn(&Note) -> bool) -> Vec<Word> {
        let theirs = Others::of(desk).map_or(Vec::new(), |others| others.learned(ledger));
        let mine = ledger.work_of(self.session).map(|work| &work.id);
        let told = ledger
            .sessions
            .get(self.session)
            .map_or(&[][..], |session| &session.told);
        let is_first_look = !told.iter().any(|told| told.starts_with(say::NOTE));
        let mut found: Vec<&Note> = ledger
            .notes
            .iter()
            .chain(&theirs)
            .filter(|note| !note.by.is_empty() || Some(&note.work) != mine)
            .filter(|note| !told.contains(&say::key_of(note)))
            .collect();
        let all = found.len();
        let size: usize = found.iter().map(|note| note.line.chars().count()).sum();
        let is_all_told = is_first_look && size <= SHORT;
        if !is_all_told {
            found.retain(|note| fits(note));
        }
        found.sort_by_key(|note| (note.kind != Kind::Rule, std::cmp::Reverse(note.at)));
        if !is_all_told {
            found.truncate(MOST_NOTES);
        }
        let mut words = say::notes(&found, now());
        // Its person hears only of what is about the same thing.
        for (word, note) in words.iter_mut().zip(&found) {
            if !fits(note) {
                word.person.clear();
            }
        }
        if is_first_look && found.len() < all {
            words.push(say::more_notes(all - found.len()));
        }
        words
    }

    fn rules_beside(&self, ledger: &Ledger, text: &str) -> Vec<Word> {
        let beside = ledger.joined();
        let mut known = 0;
        let mut found = Vec::new();
        for (one, there) in joined::ledgers(&beside) {
            let mine = there.work_of(self.session).map(|work| &work.id);
            for note in there.notes.iter().filter(|note| note.kind == Kind::Rule) {
                let key = say::key_of(note);
                let is_here = ledger.notes.iter().any(|here| here.id == note.id);
                if self.is_told(ledger, &key) {
                    known += 1;
                } else if !is_here && Some(&note.work) != mine && !self.is_told(&there, &key) {
                    found.push((one, note.clone()));
                }
            }
        }
        found.sort_by_key(|(_, note)| (!has_a_name_in(note, text), std::cmp::Reverse(note.at)));
        found.truncate(MOST_NOTES.min(MOST_FROM_BESIDE.saturating_sub(known)));
        found
            .iter()
            .map(|(one, note)| say::rule_from(&one.name, note, now()))
            .collect()
    }

    fn reading(&self, file: &str) -> Option<Vec<Word>> {
        let path = self.cwd.join(file);
        let checkout = Checkout::around(&path)?;
        let desk = Desk::of(&checkout).filter(|desk| desk.at.is_dir())?;
        let files = [checkout.name_of(&path)?];
        let ledger = desk.ledger();
        let mut line = self.line(Some(&checkout), What::Told);
        let mut words = self.begun_by_teammates(&desk, &ledger);
        words.extend(self.about(&desk, &ledger, &line, &files, ""));
        let words = self.new_to_it(&ledger, words);
        line.told = keys(&words);
        if !words.is_empty() {
            desk.add(&line).ok()?;
        }
        Some(words)
    }

    fn about(
        &self,
        desk: &Desk,
        ledger: &Ledger,
        line: &Line,
        files: &[String],
        text: &str,
    ) -> Vec<Word> {
        let mut words = Vec::from_iter(self.left_off(ledger, line, files));
        words.extend(self.notes(desk, ledger, |note| {
            note.files.iter().any(|file| files.contains(file)) || has_a_name_in(note, text)
        }));
        for word in &mut words {
            word.person.clear();
        }
        words
    }

    fn wrote(&self, command: &str, took: Duration) -> Vec<Word> {
        let Some(checkout) = checkout_of(command, self.cwd) else {
            return Vec::new();
        };
        let (_, mut changed) = named_in(command, took, self.cwd, &checkout);
        if let Some(desk) = Desk::of(&checkout).filter(|_| !changed.is_empty()) {
            let ledger = desk.ledger();
            changed.retain(|file| !ledger.may_be_of_another(self.session, file, now(), took));
        }
        if changed.is_empty() {
            return Vec::new();
        }
        let paths: Vec<PathBuf> = changed
            .iter()
            .map(|name| checkout.folder.join(name))
            .collect();
        let paths: Vec<&str> = paths.iter().filter_map(|path| path.to_str()).collect();
        // The same command may have committed it.
        let began = now() - took.as_millis().div_ceil(1000) as i64;
        self.editing(&paths, command, began)
    }

    fn ran(&self, command: &str, failed: bool, output: &str, took: Duration) -> Option<Vec<Word>> {
        let checkout = checkout_of(command, self.cwd)?;
        let desk = Desk::of(&checkout).filter(|desk| desk.at.is_dir())?;
        let ledger = desk.ledger();
        let session = ledger.sessions.get(self.session);
        // It may have come while the agent worked.
        let mut words = from_teammates(&desk, &ledger, false);
        words.extend(self.begun_by_teammates(&desk, &ledger));
        // A shell changes files without a word before it does.
        if let Some(work) = ledger.work_of(self.session) {
            let files: Vec<String> = work.files.keys().cloned().collect();
            words.extend(self.held(&ledger, &checkout, &files));
            words.extend(self.held_by_teammates(&desk, &ledger, &files));
            words.extend(self.in_a_pull(&desk, &ledger, &checkout, &files));
            words.extend(self.altered(&desk, &ledger, &checkout, ""));
            // Changes that no command named are found beside the agent, after the one that made them.
            words.extend(nobody_is_at(&desk, &ledger, self.session));
            words.extend(self.ask_for_a_goal(&ledger));
        }
        let (files, _) = named_in(command, took, self.cwd, &checkout);
        let mut line = self.line(Some(&checkout), What::Told);
        words.extend(self.about(&desk, &ledger, &line, &files, command));
        line.what = checked(command, failed, output, &checkout.folder);
        if let What::Ran {
            command,
            passed,
            error,
        } = &line.what
        {
            if !error.is_empty() {
                let is_of_it = |note: &Note| note.error == *error;
                let known = ledger
                    .notes
                    .iter()
                    .filter(|note| is_of_it(note) && self.is_told(&ledger, &say::key_of(note)));
                words.extend(known.map(say::came_back));
                words.extend(self.notes(&desk, &ledger, is_of_it));
            }
            let failed = session.map(|session| session.failed.iter());
            let before = failed
                .into_iter()
                .flatten()
                .find(|before| before.command == *command);
            if let Some(before) = before.filter(|before| {
                *passed && before.is_worth_a_note() && !self.agent.is_on_a_passing_computer()
            }) {
                words.push(say::got_over(before));
            }
        }
        let words = self.new_to_it(&ledger, words);
        line.told = keys(&words);
        if command.contains("pelta") {
            let numbers = Others::of(&desk).map(|others| others.numbers_in(output, &ledger));
            line.told
                .extend(numbers.into_iter().flatten().map(say::saw));
        }
        if line.what != What::Told || !line.told.is_empty() {
            desk.add(&line).ok()?;
        }
        Some(words)
    }

    fn news(&self, prompt: Option<&str>) -> Vec<Word> {
        let is_prompted = prompt.is_some();
        let can_hear = !is_prompted || self.agent.hears_at_a_prompt();
        let me = self.agent.name();
        let mut all = Vec::new();
        let at_hand = Desk::at_hand(self.session, self.cwd);
        let here = Desk::around(self.cwd);
        for desk in &at_hand {
            let ledger = desk.ledger();
            let is_known = ledger.sessions.contains_key(self.session);
            let words = ledger
                .work
                .iter()
                .filter(|_| can_hear)
                .filter_map(|work| {
                    let is_put_to_me =
                        work.to == me && work.session != self.session && !work.is_put_to_a_person();
                    let is_mine = work.session == self.session;
                    match work.state {
                        State::Later if is_put_to_me => Some(say::put_to_you(work)),
                        State::Later if is_mine && !work.after.is_empty() => {
                            Some(say::can_begin(work, ledger.is_done_before(work)))
                        }
                        State::Done
                            if is_mine && !work.answer.is_empty() && !work.is_put_to_a_person() =>
                        {
                            Some(say::answered(work))
                        }
                        State::Dropped
                            if is_mine
                                && work.to.is_empty()
                                && now() - work.ended < DROPPED
                                && !self.agent.is_on_a_passing_computer() =>
                        {
                            Some(say::dropped(work))
                        }
                        _ => None,
                    }
                })
                .collect();
            let mut words = self.new_to_it(&ledger, words);
            if can_hear {
                words.extend(closed(desk, &ledger));
            }
            let is_here = here.as_ref() == Some(desk);
            let others = is_here.then(|| Others::of(desk)).flatten();
            let named = match (&others, prompt) {
                (Some(others), Some(prompt)) => others.named_in_full(prompt),
                _ => Vec::new(),
            };
            if let Some(prompt) = prompt.filter(|_| can_hear && is_here) {
                let named = Issues::of(desk).named_in(prompt, &ledger, others.as_ref());
                let named = named
                    .iter()
                    .map(|(id, number, what)| say::an_issue_is_named(id, *number, what));
                words.extend(self.new_to_it(&ledger, named.collect()));
            }
            if can_hear {
                words.extend(from_teammates(desk, &ledger, is_here));
                if let Some(work) = ledger.work_of(self.session) {
                    let files: Vec<String> = work.files.keys().cloned().collect();
                    words.extend(self.held_by_teammates(desk, &ledger, &files));
                }
                if let (Some(others), Some(prompt)) = (others, prompt) {
                    let is_told_now = words.iter().any(Word::is_news);
                    let open = others.still_open(&ledger, self.session);
                    let mut about = Vec::from_iter(open.filter(|_| !is_told_now));
                    if others.is_one_named_in(prompt) {
                        about.push(say::a_teammate_is_named());
                    }
                    words.extend(self.new_to_it(&ledger, about));
                }
            }
            let is_short = prompt.is_some_and(|prompt| prompt.chars().count() <= A_QUESTION);
            if can_hear && is_here && is_short && words.is_empty() {
                words = self.new_to_it(&ledger, vec![say::where_to_look()]);
            }
            let named = named.into_iter().map(say::named_by_the_person);
            let named = named.filter(|key| !self.is_told(&ledger, key));
            let mut told = keys(&words);
            told.extend(named);
            if (is_known && is_prompted) || !told.is_empty() {
                let what = match is_prompted {
                    true => What::Prompted,
                    false => What::Told,
                };
                let mut line = self.line(None, what);
                line.told = told;
                let _ = desk.add(&line);
            }
            all.extend(words);
        }
        // What waits for the person waits for them wherever they are.
        let elsewhere = Desk::all()
            .into_iter()
            .filter(|desk| can_hear && !at_hand.contains(desk));
        for desk in elsewhere.filter(|desk| Others::of(desk).is_some()) {
            let words = from_teammates(&desk, &desk.ledger(), false);
            if !words.is_empty() {
                let mut line = self.line(None, What::Told);
                line.told = keys(&words);
                let _ = desk.add(&line);
            }
            all.extend(words);
        }
        all
    }

    fn ended(&self, words: &str) {
        let desks = Desk::of_session(self.session);
        if desks.is_empty() {
            return;
        }
        joined::changed_together(self.session);
        let folder = Checkout::around(self.cwd).map(|checkout| checkout.folder);
        let words = What::Ended(one_line(words, 4 * LAST_WORDS));
        let words = scrub::clean(words, folder.as_deref().unwrap_or(self.cwd));
        for desk in desks {
            let _ = desk.add(&self.line(None, words.clone()));
        }
    }

    fn command(&self, line: &str, can_ask: bool, event: &str) -> Option<serde_json::Value> {
        if !line.contains("pelta") {
            return None;
        }
        if self.is_only_ours(line) {
            return self.agent.say(event, Reply::Let);
        }
        if !turns_sharing_on(line) || self.agent.is_on_a_passing_computer() {
            return None;
        }
        let Some(projects) = self.to_be_shared(line) else {
            desk::note_question(self.session, &[]);
            return None;
        };
        let question = share::question(line, &projects, self.cwd);
        let asked = self.agent.say(event, Reply::Ask(&question))?;
        // Where the person is not asked, the command itself says that they have to be.
        if can_ask {
            let desks: Vec<Desk> = projects.iter().filter_map(Desk::of).collect();
            desk::note_question(self.session, &desks);
        }
        Some(asked)
    }

    /// `None` where that could be others by the time it does: where only a shell could tell, or
    /// where something else in the line may change them.
    fn to_be_shared(&self, line: &str) -> Option<Vec<Checkout>> {
        let mut folder = self.cwd.to_path_buf();
        let mut projects = None;
        for command in shell::commands(line)? {
            if beside_ours(command).is_some() {
                continue;
            }
            let words = words_of(command)?;
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            match &words[..] {
                [first, "share", "on", rest @ ..] if is_this_program(first) => {
                    let named = share::named(&folder, rest).ok()?;
                    if projects.replace(named).is_some() {
                        return None;
                    }
                }
                ["cd", _] => folder = folder_after(command, folder)?,
                [first, ..] if is_this_program(first) || ["head", "tail"].contains(first) => {}
                _ => return None,
            }
        }
        projects
    }

    /// What one of them says is written down here too: the line may be refused for what else is in
    /// it, and an agent's sandbox may not let the command write.
    fn is_only_ours(&self, line: &str) -> bool {
        let Some(commands) = shell::commands(line) else {
            return false;
        };
        let mut is_all_ours = true;
        let mut is_any_ours = false;
        let mut folder = Some(self.cwd.to_path_buf());
        let mut all_said = Vec::new();
        for command in commands {
            match beside_ours(command) {
                Some(Beside::Output) => continue,
                Some(Beside::LookUp) => {
                    is_any_ours = true;
                    continue;
                }
                None => {}
            }
            let Some(said) = said_in(command) else {
                is_all_ours = false;
                folder = folder.and_then(|folder| folder_after(command, folder));
                continue;
            };
            is_any_ours = true;
            let Some(said) = said else {
                continue;
            };
            let addressed = folder.as_deref().and_then(|folder| {
                let sessions = [self.session.to_string()];
                let (checkout, said) = joined::placed(folder, &sessions, said).ok()?;
                let (desk, said) = commands::addressed(&checkout, said).ok()?;
                Some((checkout, desk, said))
            });
            // What goes nowhere yet may go to someone once the commands before it ran.
            is_all_ours &= addressed.is_some();
            all_said.extend(addressed);
        }
        let is_let = is_all_ours
            && is_any_ours
            && all_said
                .iter()
                .all(|(_, desk, said)| self.needs_no_question(desk, said));
        for (checkout, desk, said) in all_said {
            // Only the command can find out whether there is such an issue, and links it.
            if commands::begins_an_issue(&said, &desk) {
                continue;
            }
            // What a teammate would get is not taken back by refusing the line afterwards.
            let can_wait = self.leaves(&desk, &said) || matches!(said, What::Joined(_));
            if !can_wait || (is_let && self.agent.shuts_its_commands_in()) {
                let me = self.agent.name();
                let _ = joined::note(&desk, &checkout, me, self.session, said);
            }
        }
        is_let
    }

    /// Words to a teammate go without a question only where the person spoke of that teammate, or
    /// where this session was shown what it answers.
    fn needs_no_question(&self, desk: &Desk, said: &What) -> bool {
        let is_told = |key: String| self.is_told(&desk.ledger(), &key);
        match said {
            // Nobody in the team can be meant by name.
            What::Kept { person, .. } if person[..] == [ANYONE] => false,
            What::Kept { to, person, .. } if !person.is_empty() => {
                is_told(say::named_by_the_person(to.clone()))
            }
            What::Answered { id, .. } if is_number(id) => {
                Desk::around(self.cwd).as_ref() == Some(desk) && is_told(say::saw(id.clone()))
            }
            // Its rules would be told in the others as the person's own.
            What::Joined(_) => false,
            // GitHub is told in the person's name.
            said if commands::begins_an_issue(said, desk) => Issues::of(desk).wanted == Some(true),
            _ => true,
        }
    }

    fn leaves(&self, desk: &Desk, said: &What) -> bool {
        let is_a_goal = matches!(said, What::Goal { .. } | What::Brought { .. });
        let is_shared = || {
            let others = Desk::of_session(self.session);
            share::is_on(desk) || others.iter().any(share::is_on)
        };
        commands::is_for_teammates(said, &desk.ledger()) || (is_a_goal && is_shared())
    }
}

fn folder_after(command: &str, folder: PathBuf) -> Option<PathBuf> {
    let words = shell::plain(command).unwrap_or_default();
    if let [cd, to] = &words[..] {
        if cd == "cd" && !to.starts_with('-') {
            return Some(folder.join(to)).filter(|folder| folder.is_dir());
        }
    }
    let mut words = command.split(|c: char| !(c.is_alphanumeric() || c == '.'));
    let may_move = words.any(|word| ["cd", "pushd", "popd", "eval", "source", "."].contains(&word));
    (!may_move).then_some(folder)
}

fn words_of(command: &str) -> Option<Vec<String>> {
    let command = command.trim();
    let command = command.strip_suffix("2>&1").unwrap_or(command).trim_end();
    let command = ["</dev/null", "< /dev/null"]
        .iter()
        .find_map(|nothing| command.strip_suffix(nothing))
        .unwrap_or(command);
    // Where the installer puts it, for an agent whose commands do not find it by name.
    let command = match command.strip_prefix("~/.local/bin/pelta") {
        Some(rest) if rest.is_empty() || rest.starts_with(' ') => format!("pelta{rest}"),
        _ => command.to_string(),
    };
    shell::plain(&command)
}

enum Beside {
    Output,
    LookUp,
}

fn beside_ours(command: &str) -> Option<Beside> {
    let words = shell::plain(&command.replace("$?", "0"))?;
    let words: Vec<_> = words.iter().map(|word| word.as_ref()).collect();
    let is_a_count = |word: &str| word.bytes().all(|b| b.is_ascii_digit());
    match words.as_slice() {
        ["echo", ..] | ["head" | "tail"] => Some(Beside::Output),
        ["head" | "tail", "-n", lines] if is_a_count(lines) => Some(Beside::Output),
        ["head" | "tail", lines] if lines.strip_prefix('-').is_some_and(is_a_count) => {
            Some(Beside::Output)
        }
        ["command", "-v", "pelta"] | ["which", "pelta"] => Some(Beside::LookUp),
        _ => None,
    }
}

fn said_in(command: &str) -> Option<Option<What>> {
    let argv = words_of(command)?;
    if !is_this_program(&argv[0]) {
        return None;
    }
    let args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
    if commands::wants_an_issue(&args) {
        return None;
    }
    match commands::read(&args) {
        Some(said) => Some(said.ok()),
        None => matches!(
            args[..],
            [] | ["status" | "inbox" | "help" | "--help" | "-h", ..]
                | ["show" | "share" | "doctor"]
        )
        .then_some(None),
    }
}

fn from_teammates(desk: &Desk, ledger: &Ledger, with_notice: bool) -> Vec<Word> {
    let Some(others) = Others::even_if_stopped(desk) else {
        return Vec::new();
    };
    let sharing = with_notice
        .then(|| say::sharing(&others))
        .filter(|word| !others.is_told(ledger, &word.key));
    let news = others.news(ledger);
    sharing.into_iter().chain(news).collect()
}

fn turns_sharing_on(line: &str) -> bool {
    let line = line.replace(['"', '\'', '\\'], "");
    let words: Vec<&str> = line
        .split(|c: char| !(c.is_alphanumeric() || "-_".contains(c)))
        .filter(|word| !word.is_empty())
        .collect();
    let first = words.iter().position(|word| *word == "pelta");
    first.is_some_and(|first| {
        let rest = &words[first..];
        rest.contains(&share::AGREED) || rest.windows(2).any(|two| two == ["share", "on"])
    })
}

fn checked(command: &str, failed: bool, output: &str, folder: &Path) -> What {
    let Some(command) = check_in(command) else {
        return What::Told;
    };
    let passed = !failed && !says_it_failed(output);
    let error = match passed {
        true => String::new(),
        false => error_in(output),
    };
    let ran = What::Ran {
        command,
        passed,
        error,
    };
    scrub::clean(ran, folder)
}

/// An agent that begins with something from a list is to say so, and may not know of the list.
fn nobody_is_at(desk: &Desk, ledger: &Ledger, session: &str) -> Option<Word> {
    let others = Others::of(desk);
    let of_teammates = others.as_ref().map_or(0, |others| {
        let asked = others.asked(&ledger.replies).into_iter();
        let put_to_them = asked.filter(|asked| asked.taken.is_none()).count();
        put_to_them + others.open_to_anyone(&ledger.replies).len()
    });
    let issues = Issues::of(desk);
    let issues = Issues::not_linked(&issues.mine, ledger, others.as_ref()).len();
    let work = ledger.work_of(session)?;
    let is_known = work.issue != 0 || ledger.replies.values().any(|reply| reply.work == work.id);
    let all = of_teammates + issues;
    (all > 0 && !is_known).then(|| say::nobody_is_at(all))
}

fn closed(desk: &Desk, ledger: &Ledger) -> Vec<Word> {
    let has_an_issue = |work: &&Work| work.issue != 0 && work.state == State::Done;
    let done: Vec<&Work> = ledger.work.iter().filter(has_an_issue).collect();
    if done.is_empty() {
        return Vec::new();
    }
    let issues = Issues::of(desk);
    let told = ledger.sessions.values().map(|session| &session.told);
    let is_told = |word: &Word| told.clone().any(|told| told.contains(&word.key));
    done.into_iter()
        .filter(|work| issues.is_closed(work))
        .map(say::issue_closed)
        .filter(|word| !is_told(word))
        .collect()
}

fn keys(words: &[Word]) -> Vec<String> {
    words.iter().map(|word| word.key.clone()).collect()
}

fn has_a_name_in(note: &Note, text: &str) -> bool {
    note.names.iter().any(|name| text.contains(name.as_str()))
        && code_names(text)
            .iter()
            .any(|name| note.names.contains(name))
}

fn begins_in(line: &str, cwd: &Path) -> Option<PathBuf> {
    let folder = line.trim_start().strip_prefix("cd ")?;
    let folder = folder.split(['&', ';', '\n']).next()?;
    Some(cwd.join(folder.trim().trim_matches(['"', '\''])))
}

/// An agent may stand above the projects it works in, and enter one in each command.
pub fn checkout_of(line: &str, cwd: &Path) -> Option<Checkout> {
    Checkout::around(cwd).or_else(|| Checkout::around(&begins_in(line, cwd)?))
}

/// Many an agent reads and writes through its shell alone.
fn named_in(
    line: &str,
    took: Duration,
    cwd: &Path,
    checkout: &Checkout,
) -> (Vec<String>, Vec<String>) {
    let is_part = |c: char| c.is_alphanumeric() || "-_./@+".contains(c);
    let mut folders = vec![cwd.to_path_buf()];
    folders.extend(begins_in(line, cwd));
    let words: BTreeSet<&str> = line
        .split(|c| !is_part(c))
        .filter(|word| word.trim_matches('.').contains('.'))
        .take(MOST_NAMED)
        .collect();
    let (mut named, mut changed) = (Vec::new(), Vec::new());
    for path in words
        .iter()
        .flat_map(|word| folders.iter().map(move |folder| folder.join(word)))
    {
        let is_file = std::fs::metadata(&path).is_ok_and(|meta| meta.is_file());
        let Some(name) = is_file.then(|| checkout.name_of(&path)).flatten() else {
            continue;
        };
        if changed_within(&path, took) {
            changed.push(name.clone());
        }
        named.push(name);
    }
    (named, changed)
}

pub fn changed_within(file: &Path, took: Duration) -> bool {
    std::fs::metadata(file)
        .and_then(|meta| meta.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|ago| ago <= took + UNTIL_TOLD))
}

/// A file of the project may be called pelta too, and only the installed one is known to be this.
fn is_this_program(word: &str) -> bool {
    word == "pelta" || std::env::current_exe().is_ok_and(|exe| exe.as_os_str() == word)
}

fn by_checkout(cwd: &Path, files: &[&str]) -> Vec<(Checkout, Vec<String>)> {
    let mut found: Vec<(Checkout, Vec<String>)> = Vec::new();
    for file in files {
        let path = cwd.join(file);
        let Some(checkout) = Checkout::around(&path) else {
            continue;
        };
        let Some(name) = checkout.name_of(&path) else {
            continue;
        };
        match found
            .iter_mut()
            .find(|(other, _)| other.folder == checkout.folder)
        {
            Some((_, names)) => names.push(name),
            None => found.push((checkout, vec![name])),
        }
    }
    found
}
