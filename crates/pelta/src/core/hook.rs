//! What an agent waits for at its own events. It must be fast and must never fail the agent's turn:
//! on any problem it prints nothing and the agent carries on. It reads the ledger and the end of
//! the journal, adds a line to the journal, and starts no other program.

use super::agent::{self, Agent, Moment, Reply};
use super::check::{check_in, says_it_failed};
use super::checkout::Checkout;
use super::commands;
use super::desk::{now, Desk};
use super::journal::{Line, What};
use super::ledger::{Ledger, TURN};
use super::say::{self, Word};
use super::scrub;
use super::shell;
use super::text::one_line;
use super::work::{code_names, error_in, Kind, Note, State, LAST_WORDS};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Larger than any file an agent writes in one go. More than this is not read.
const INPUT_LIMIT: u64 = 16 << 20;
const MOST_NOTES: usize = 3;
const MOST_NAMED: usize = 20;
const MOST_HELD: usize = 1;
/// Work that was dropped longer ago is not asked about.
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
    let hook = Hook {
        agent,
        session: at.session,
        cwd: Path::new(at.cwd),
    };
    if let Some(said) = hook.answer(at.moment, event) {
        println!("{said}");
    }
}

struct Hook<'a> {
    agent: &'static dyn Agent,
    session: &'a str,
    cwd: &'a Path,
}

impl Hook<'_> {
    fn answer(&self, moment: Moment, event: &str) -> Option<serde_json::Value> {
        let words = match moment {
            Moment::Started | Moment::Stepped => return None,
            Moment::Command(line) => {
                self.command(line)?;
                return self.agent.say(event, Reply::Let);
            }
            Moment::Editing { files, text } => self.editing(&files, text),
            Moment::Reading(file) => self.reading(file).unwrap_or_default(),
            Moment::Ran {
                line,
                failed,
                output,
            } => self.ran(line, failed, &output).unwrap_or_default(),
            Moment::Prompted => self.prompted(),
            Moment::Ended(words) => {
                self.ended(words);
                return None;
            }
        };
        let join = |part: fn(&Word) -> &str| {
            let parts: Vec<&str> = words
                .iter()
                .map(part)
                .filter(|part| !part.is_empty())
                .collect();
            parts.join("\n")
        };
        let (agent, person) = (join(|word| &word.agent), join(|word| &word.person));
        (!agent.is_empty()).then(|| {
            self.agent.say(
                event,
                Reply::Tell {
                    agent: &agent,
                    person: &person,
                },
            )
        })?
    }

    fn line(&self, checkout: Option<&Checkout>, what: What) -> Line {
        Line {
            at: now(),
            agent: self.agent.name().to_string(),
            session: self.session.to_string(),
            folder: checkout.map_or(PathBuf::new(), |checkout| checkout.folder.clone()),
            branch: checkout.map_or(String::new(), Checkout::branch),
            what,
            ..Line::default()
        }
    }

    /// Only what this session was not told yet, each once.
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

    fn editing(&self, files: &[&str], text: &str) -> Vec<Word> {
        let mut all = Vec::new();
        for (checkout, names) in by_checkout(self.cwd, files) {
            let Some(desk) = Desk::of(&checkout) else {
                continue;
            };
            let mut ledger = desk.ledger();
            let mut line = self.line(Some(&checkout), What::Touching(names.clone()));
            let mut words = self.held(&ledger, &checkout, &names);
            if let Some(work) = ledger.left_off(&line, &names) {
                words.push(say::card(work, now()));
            }
            words.extend(self.notes(&ledger, |note| {
                note.files.iter().any(|file| names.contains(file)) || has_a_name_in(note, text)
            }));
            ledger.apply(&line);
            if let Some(work) = ledger
                .work_of(self.session)
                .filter(|work| work.goal.is_empty())
            {
                let left_off = ledger.told_of(self.session, work);
                words.push(say::no_goal(&ledger, work, left_off));
            }
            let words = self.new_to_it(&ledger, words);
            line.told = keys(&words);
            let _ = desk.add(&line);
            all.extend(words);
        }
        all
    }

    /// Files that a session at work was at before this one.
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

    fn notes(&self, ledger: &Ledger, fits: impl Fn(&Note) -> bool) -> Vec<Word> {
        let mine = ledger.work_of(self.session).map(|work| &work.id);
        let told = ledger
            .sessions
            .get(self.session)
            .map(|session| &session.told);
        let mut found: Vec<&Note> = ledger
            .notes
            .iter()
            .filter(|note| Some(&note.work) != mine)
            .filter(|note| !told.is_some_and(|told| told.contains(&format!("note {}", note.id))))
            .filter(|note| fits(note))
            .collect();
        found.sort_by_key(|note| (note.kind != Kind::Rule, std::cmp::Reverse(note.at)));
        found.truncate(MOST_NOTES);
        say::notes(&found, now())
    }

    fn reading(&self, file: &str) -> Option<Vec<Word>> {
        let path = self.cwd.join(file);
        let checkout = Checkout::around(&path)?;
        let desk = Desk::of(&checkout).filter(|desk| desk.at.is_dir())?;
        let files = [checkout.name_of(&path)?];
        let ledger = desk.ledger();
        let mut line = self.line(Some(&checkout), What::Told);
        let words = self.about(&ledger, &line, &files, "");
        let words = self.new_to_it(&ledger, words);
        line.told = keys(&words);
        if !words.is_empty() {
            desk.add(&line).ok()?;
        }
        Some(words)
    }

    /// What is known of files that are only looked at.
    fn about(&self, ledger: &Ledger, line: &Line, files: &[String], text: &str) -> Vec<Word> {
        let left_off = ledger.left_off(line, files);
        let mut words: Vec<Word> = left_off
            .map(|work| say::card(work, now()))
            .into_iter()
            .collect();
        words.extend(self.notes(ledger, |note| {
            note.files.iter().any(|file| files.contains(file)) || has_a_name_in(note, text)
        }));
        words
    }

    fn ran(&self, command: &str, failed: bool, output: &str) -> Option<Vec<Word>> {
        let checkout = Checkout::around(self.cwd)?;
        let desk = Desk::of(&checkout).filter(|desk| desk.at.is_dir())?;
        let ledger = desk.ledger();
        let session = ledger.sessions.get(self.session);
        let mut words = Vec::new();
        // A shell changes files without a word before it does.
        if let Some(work) = ledger.work_of(self.session) {
            let files: Vec<String> = work.files.keys().cloned().collect();
            words.extend(self.held(&ledger, &checkout, &files));
        }
        // Many an agent reads through its shell.
        let files = files_in(command, self.cwd, &checkout);
        let mut line = self.line(Some(&checkout), What::Told);
        words.extend(self.about(&ledger, &line, &files, command));
        line.what = checked(command, failed, output, &checkout.folder);
        if let What::Ran {
            command,
            passed,
            error,
        } = &line.what
        {
            if !error.is_empty() {
                words.extend(self.notes(&ledger, |note| note.error == *error));
            }
            let failed = session.map(|session| session.failed.iter());
            let before = failed
                .into_iter()
                .flatten()
                .find(|before| before.command == *command);
            if let Some(before) = before.filter(|before| *passed && before.is_worth_a_note()) {
                words.push(say::got_over(before));
            }
        }
        let words = self.new_to_it(&ledger, words);
        line.told = keys(&words);
        if line.what != What::Told || !words.is_empty() {
            desk.add(&line).ok()?;
        }
        Some(words)
    }

    fn prompted(&self) -> Vec<Word> {
        let me = self.agent.name();
        let mut all = Vec::new();
        for desk in Desk::at_hand(self.session, self.cwd) {
            let ledger = desk.ledger();
            let is_known = ledger.sessions.contains_key(self.session);
            let words = ledger
                .work
                .iter()
                .filter_map(|work| {
                    let is_put_to_me = work.to == me && work.session != self.session;
                    let is_mine = work.session == self.session;
                    match work.state {
                        State::Later if is_put_to_me => Some(say::put_to_you(work)),
                        State::Done if !work.answer.is_empty() && is_mine => {
                            Some(say::answered(work))
                        }
                        State::Dropped
                            if is_mine && work.to.is_empty() && now() - work.ended < DROPPED =>
                        {
                            Some(say::dropped(work))
                        }
                        _ => None,
                    }
                })
                .collect();
            let words = self.new_to_it(&ledger, words);
            if is_known || !words.is_empty() {
                let mut line = self.line(None, What::Prompted);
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
        let folder = Checkout::around(self.cwd).map(|checkout| checkout.folder);
        let words = What::Ended(one_line(words, LAST_WORDS));
        let words = scrub::clean(words, folder.as_deref().unwrap_or(self.cwd));
        for desk in desks {
            let _ = desk.add(&self.line(None, words.clone()));
        }
    }

    /// A line that runs only commands of Pelta's own runs without a question. What one of them says
    /// is written down here too: the line may be refused for what else is in it, and an agent's
    /// sandbox may not let the command write.
    fn command(&self, line: &str) -> Option<()> {
        if !line.contains("pelta") {
            return None;
        }
        let commands = shell::commands(line)?;
        let ours = commands.iter().filter(|command| self.is_ours(command));
        let is_joined_plainly = !line.contains('|');
        (ours.count() == commands.len() && is_joined_plainly).then_some(())
    }

    fn is_ours(&self, command: &str) -> bool {
        let command = command.trim();
        let command = command.strip_suffix("2>&1").unwrap_or(command);
        let Some(argv) = shell::plain(command).filter(|argv| is_this_program(&argv[0])) else {
            return false;
        };
        let args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
        match commands::read(&args) {
            Some(Ok(said)) => {
                if let Some(checkout) = Checkout::around(self.cwd) {
                    let _ = commands::note(&checkout, self.agent.name(), self.session, said);
                }
                true
            }
            Some(Err(_)) => true,
            None => matches!(
                args[..],
                [] | ["status" | "inbox" | "help" | "--help" | "-h", ..] | ["show"]
            ),
        }
    }
}

/// What a command that ended says about the work, if it was one that checks something.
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

fn keys(words: &[Word]) -> Vec<String> {
    words.iter().map(|word| word.key.clone()).collect()
}

fn has_a_name_in(note: &Note, text: &str) -> bool {
    note.names.iter().any(|name| text.contains(name.as_str()))
        && code_names(text)
            .iter()
            .any(|name| note.names.contains(name))
}

/// The files a shell line names, as far as they are inside the project.
fn files_in(line: &str, cwd: &Path, checkout: &Checkout) -> Vec<String> {
    let mut cwd = cwd.to_path_buf();
    let mut files = Vec::new();
    for command in shell::commands(line).unwrap_or_default() {
        let mut words = command
            .split_whitespace()
            .map(|word| word.trim_matches(['"', '\'']));
        if words.clone().next() == Some("cd") {
            cwd.push(words.nth(1).unwrap_or_default());
            continue;
        }
        let named = words.skip(1).filter(|word| word.contains(['.', '/']));
        files.extend(named.filter_map(|word| checkout.name_of(&cwd.join(word))));
        if files.len() > MOST_NAMED {
            break;
        }
    }
    files
}

/// A file of the project may be called pelta too, and only the installed one is known to be this.
fn is_this_program(word: &str) -> bool {
    word == "pelta" || std::env::current_exe().is_ok_and(|exe| exe.as_os_str() == word)
}

/// The files of one tool, by the checkout each is in.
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
