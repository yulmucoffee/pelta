//! Sharing one project with whoever works in its repository: turned on and off by its person, and
//! kept up to date beside their agents. No hook an agent waits for comes through here.

use super::agent::{self, Moment};
use super::checkout::Checkout;
use super::courier::{readers, shown, sweep, Courier, Readers};
use super::desk::{self, now, Desk};
use super::journal::{Line, What};
use super::ledger::{Ledger, TURN};
use super::scrub::Secrets;
use super::team::{Others, Person, UNANSWERED};
use super::wire::{Ask, HandedOver, Progress, Shared, Stage, State, MOST_WORK, VERSION};
use super::work::{State as Of, Work};
use super::{cannot, commands, done, git, notes, say, tend, Outcome};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const DAY: i64 = 24 * 60 * 60;
/// How old what is known of the others may be: when a turn begins in the project or an agent comes
/// to another file, when it is asked for or a turn begins elsewhere, and while an agent works.
const SOON: i64 = 5;
const FRESH: i64 = 30;
const EVERY: i64 = 60;
/// A later time alone goes up only this often.
const MINUTES: i64 = 5 * 60;
const COMMITS: usize = 4;
const MOST_PEOPLE: usize = 50;
/// How many states that do not come one exchange waits for.
const MOST_FAILED: usize = 4;
/// Longer than everything one exchange asks of the other side may take together.
const ONE_EXCHANGE: Duration = Duration::from_secs(120);
const PATIENCE: Duration = Duration::from_secs(30);
const FILE: Duration = Duration::from_secs(5);

/// What came of a request nobody said more about.
const MERGED: &str = "it is in the main branch";
const ANYONE: &str = "--even-if-public";
const AGREED: &str = "--agreed";
const WHAT_THEY_SEE: &str = "They see your name, which agent works on which branch, what the change is for, which files are changed and since when, what you ask, answer or hand over to them, and whether you saw what they asked and are at it. They never see what you type, what the agent answers you, or what is in the files.";

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct Sharing {
    id: String,
    address: String,
    /// The checkout it was turned on in.
    folder: PathBuf,
    /// What was said before then was not said to teammates.
    since: i64,
    even_if_public: bool,
    /// When it was last found out who can read the repository.
    looked: i64,
    tried: i64,
    sent: Option<State>,
    /// The commits that may be at this person's ref. The first is the one last seen there.
    commits: Vec<String>,
    /// Off, but what was shared is not taken down yet.
    ending: bool,
}

impl Sharing {
    fn of(desk: &Desk) -> Option<Sharing> {
        let sharing: Sharing = desk::read(&file(desk));
        (!sharing.id.is_empty()).then_some(sharing)
    }

    fn is_on(&self) -> bool {
        !self.ending
    }
}

fn file(desk: &Desk) -> PathBuf {
    desk.at.join("share.json")
}

fn change<T>(desk: &Desk, how: impl FnOnce(&mut Option<Sharing>) -> T) -> Result<T, String> {
    let _alone = desk.alone("share-file", FILE)?;
    let mut sharing = Sharing::of(desk);
    let said = how(&mut sharing);
    match sharing {
        Some(sharing) => desk::write(&file(desk), &sharing)?,
        None => {
            let _ = std::fs::remove_file(file(desk));
        }
    }
    Ok(said)
}

/// A person who turned it off meanwhile keeps the last word.
fn keep(desk: &Desk, how: impl FnOnce(&mut Sharing)) -> Result<(), String> {
    change(desk, |sharing| {
        if let Some(sharing) = sharing.as_mut().filter(|sharing| sharing.is_on()) {
            how(sharing);
        }
    })
}

pub fn command(cwd: &Path, args: &[&str]) -> Outcome {
    let Some(checkout) = Checkout::around(cwd) else {
        return cannot(
            "this folder is not in a git repository, so there is nobody to share it with",
            "cd into the project",
        );
    };
    let Some(desk) = Desk::of(&checkout) else {
        return cannot(
            "this computer names no home folder to keep records in",
            "set PELTA_HOME to a folder that can be written",
        );
    };
    match args {
        [] => now_and_show(cwd, &desk),
        ["on", flags @ ..] if flags.iter().all(|flag| [ANYONE, AGREED].contains(flag)) => {
            turn_on(cwd, &desk, &checkout, flags)
        }
        ["off"] => turn_off(&desk),
        ["notes"] => notes::add(&checkout),
        _ => cannot(
            "share takes `on`, `off` or `notes`",
            "pelta share, to see whether this project is shared",
        ),
    }
}

fn now_and_show(cwd: &Path, desk: &Desk) -> Outcome {
    match Sharing::of(desk) {
        Some(sharing) if sharing.is_on() => {
            let _ = exchange(desk, PATIENCE);
            commands::status(cwd)
        }
        Some(sharing) => still_there(&sharing, ""),
        None => done("this project is not shared\nnext: if your person wants everyone who works in it to see what goes on here: `pelta share on`"),
    }
}

/// For the question a hook has the agent ask its person.
pub fn at_stake(line: &str) -> String {
    let who = match line.contains(ANYONE) {
        true => {
            "anyone at all, if its repository is public, and otherwise everyone who can read it"
        }
        false => "everyone who can read its repository",
    };
    format!("Share what your agents work on in this project with {who}? {WHAT_THEY_SEE} `pelta share off` takes it back.")
}

fn turn_on(cwd: &Path, desk: &Desk, checkout: &Checkout, flags: &[&str]) -> Outcome {
    let is_for_anyone = flags.contains(&ANYONE);
    let flag = if is_for_anyone {
        " --even-if-public"
    } else {
        ""
    };
    let again = format!("pelta share on{flag}");
    let is_an_agent = agent::running_this().next().is_some();
    if is_an_agent && !flags.contains(&AGREED) && !say::was_asked_to_share(&desk.ledger(), now()) {
        return cannot(
            &format!(
                "whether to share is your person's to decide, and they were not asked. {}",
                at_stake(&again)
            ),
            &format!("ask them that, and only if they agree: `{again} {AGREED}`"),
        );
    }
    if let Err(error) = desk::make_folder(&desk.at) {
        return cannot(&error, &again);
    }
    let Some(courier) = Courier::new(checkout, &desk.at) else {
        return cannot(
            "this repository is on this computer only, so there is nobody to share it with",
            "push it to where the others can read it, then `pelta share on`",
        );
    };
    if git::pushes_elsewhere(&checkout.folder, &courier.remote) {
        return cannot(
            "this repository is read from one place and pushed to another, so it is not clear who would see it",
            "tell your person",
        );
    }
    let place = shown(&courier.address);
    let readers = readers(&courier.address, &desk.at);
    let is_public = match readers {
        Readers::Anyone => format!("{place} is public, so anyone could see what your person works on"),
        Readers::Unknown => format!("could not find out whether {place} is public. If it is, anyone could see what your person works on"),
        Readers::Some => String::new(),
    };
    if !is_public.is_empty() && !is_for_anyone {
        let ask =
            format!("tell your person, and only if they want that: `pelta share on {ANYONE}`");
        return cannot(&is_public, &ask);
    }
    let id = match desk::random(8) {
        Ok(id) => id,
        Err(error) => return cannot(&error, &again),
    };
    let kept = change(desk, |sharing| {
        let before = sharing.take().filter(Sharing::is_on);
        *sharing = Some(Sharing {
            since: before.as_ref().map_or(now(), |before| before.since),
            id: before.map_or(id, |before| before.id),
            address: courier.address.clone(),
            folder: checkout.folder.clone(),
            // One that is private now and made public later is a question of its own.
            even_if_public: is_for_anyone && readers != Readers::Some,
            looked: now(),
            ..Sharing::default()
        });
    });
    if let Err(error) = kept {
        return cannot(&error, &again);
    }
    drop(courier);
    if Others::even_if_stopped(desk).is_some_and(|others| others.stopped) {
        Others::forget(desk);
    }
    tend::look(desk);
    if let Err(trouble) = exchange(desk, PATIENCE) {
        return Outcome {
            text: format!("on, but nothing went up to {place} yet: {trouble}\nnext: see that you can push to it, then `pelta share`"),
            code: 1,
        };
    }
    let mut lines = vec![
        format!("on: everyone who can read {place} and turns this on sees what the others are doing here"),
        WHAT_THEY_SEE.to_string(),
        "What a change is for was not sent where it was said before now. The next `pelta goal` is.".to_string(),
        commands::status(cwd).text,
    ];
    if !notes::exist(&checkout.folder) {
        lines.push("next: ask your person whether to add a few lines about this to AGENTS.md and a file for shared notes, PELTA.md. If yes: `pelta share notes`".to_string());
    }
    done(lines.join("\n"))
}

fn turn_off(desk: &Desk) -> Outcome {
    let ending = change(desk, |sharing| {
        let sharing = sharing.as_mut()?;
        sharing.ending = true;
        Some(sharing.clone())
    });
    match ending {
        Err(error) => cannot(&error, "pelta share off"),
        Ok(None) => {
            Others::forget(desk);
            done("this project is not shared")
        }
        Ok(Some(sharing)) => {
            Others::forget(desk);
            let gone = exchange(desk, PATIENCE);
            match Sharing::of(desk) {
                None => done(format!(
                    "off: this project is on this computer only again, and what was shared was taken down from {}. Others may have read it before",
                    shown(&sharing.address)
                )),
                Some(_) => still_there(&sharing, &gone.err().unwrap_or_default()),
            }
        }
    }
}

fn still_there(sharing: &Sharing, why: &str) -> Outcome {
    let why = match why {
        "" => String::new(),
        why => format!(": {why}"),
    };
    Outcome {
        text: format!(
            "off: nothing more is shared, but what was shared is still at {}{why}\nnext: pelta share off",
            shown(&sharing.address)
        ),
        code: 1,
    }
}

/// The checkout it was turned on in.
pub fn folder(desk: &Desk) -> Option<PathBuf> {
    Sharing::of(desk).map(|sharing| sharing.folder)
}

pub fn is_on(desk: &Desk) -> bool {
    Sharing::of(desk).is_some_and(|sharing| sharing.is_on())
}

/// What runs beside an agent. A turn that begins is when its person wants to know what came, in
/// any of their projects.
pub fn beside(moment: &Moment, at_hand: &[Desk]) {
    let here_or = |here: i64, elsewhere: i64| {
        move |desk: &Desk, _: &Sharing| match at_hand.contains(desk) {
            true => here,
            false => elsewhere,
        }
    };
    match moment {
        Moment::Started | Moment::Prompted(_) => {
            exchange_where_due(&Desk::all(), here_or(SOON, FRESH), Duration::ZERO)
        }
        Moment::Ended(_) => exchange_where_due(at_hand, |_, _| 0, Duration::ZERO),
        _ => exchange_where_due(at_hand, while_it_works, Duration::ZERO),
    }
}

/// Two who come to the same file within a minute are to hear of each other before they are done.
fn while_it_works(desk: &Desk, sharing: &Sharing) -> i64 {
    let ledger = desk.ledger();
    let mut files = ledger.work.iter().flat_map(|work| work.files.values());
    match files.any(|since| *since >= sharing.tried) {
        true => SOON,
        false => EVERY,
    }
}

/// For a command that shows what the others do.
pub fn refresh(desks: &[Desk]) {
    exchange_where_due(desks, |_, _| FRESH, PATIENCE);
}

fn exchange_where_due(desks: &[Desk], every: impl Fn(&Desk, &Sharing) -> i64, patience: Duration) {
    let at = now();
    let is_due = |desk: &&Desk| {
        Sharing::of(desk).is_some_and(|sharing| {
            at - sharing.tried >= every(desk, &sharing) || sharing.tried > at
        })
    };
    std::thread::scope(|scope| {
        for desk in desks.iter().filter(is_due) {
            scope.spawn(move || exchange(desk, patience));
        }
    });
}

/// Sends what is new here and reads what is new there. One does and one waits: a third would only
/// repeat what the waiting one will do.
pub fn exchange(desk: &Desk, patience: Duration) -> Result<(), String> {
    if Sharing::of(desk).is_none() {
        return Ok(());
    }
    let Ok(next) = desk.alone("share-next", patience) else {
        return Ok(());
    };
    let _exchanging = desk.alone("sharing", ONE_EXCHANGE)?;
    drop(next);
    sweep(&desk.at);
    let at = now();
    keep(desk, |sharing| sharing.tried = at)?;
    let Some(sharing) = Sharing::of(desk) else {
        return Ok(());
    };
    let mut others = Others::even_if_stopped(desk).unwrap_or_default();
    let went = exchange_now(desk, &sharing, &mut others, at);
    match Sharing::of(desk) {
        Some(sharing) if sharing.is_on() => {
            others.trouble = went.clone().err();
            others.keep(desk)?;
        }
        _ if others.stopped => others.keep(desk)?,
        _ => Others::forget(desk),
    }
    went
}

fn exchange_now(
    desk: &Desk,
    sharing: &Sharing,
    others: &mut Others,
    at: i64,
) -> Result<(), String> {
    let checkout = checkout(desk, sharing).ok_or("the project's folder is gone")?;
    let mut courier = Courier::new(&checkout, &desk.at).ok_or("the repository has no remote")?;
    others.me.clone_from(&sharing.id);
    others.place = shown(&sharing.address);
    let folder = sharing.folder.file_name().unwrap_or_default();
    others.project = folder.to_string_lossy().into_owned();

    if sharing.ending {
        // It is taken down from where it was put, wherever the repository points by now.
        courier.remote.clone_from(&sharing.address);
        return end(desk, &courier, sharing);
    }
    if courier.address != sharing.address {
        return Err(format!(
            "the repository now points at {}. Turn sharing on again to share it there",
            shown(&courier.address)
        ));
    }
    if git::pushes_elsewhere(&checkout.folder, &courier.remote) {
        return Err(
            "the repository is now pushed to another place than it is read from".to_string(),
        );
    }
    if !sharing.even_if_public && at - sharing.looked > DAY {
        match readers(&courier.address, &desk.at) {
            Readers::Anyone => {
                *others = Others {
                    place: std::mem::take(&mut others.place),
                    stopped: true,
                    ..Others::default()
                };
                keep(desk, |sharing| sharing.ending = true)?;
                return end(desk, &courier, sharing);
            }
            Readers::Some => keep(desk, |sharing| sharing.looked = at)?,
            Readers::Unknown => {}
        }
    }

    let there = courier.list()?;
    // First, so that nothing the others put there can keep it from going up.
    let sent = send(
        desk,
        &courier,
        &checkout,
        others,
        there.get(&sharing.id),
        at,
    );
    // Someone who may only read the repository still sees the others.
    let read = read_the_others(&courier, others, there, at);
    take_in(desk, others)?;
    sent.and(read)
}

/// The folder it was turned on in may be a worktree that is gone since.
fn checkout(desk: &Desk, sharing: &Sharing) -> Option<Checkout> {
    let ledger = desk.ledger();
    let folders = ledger.work.iter().rev().map(|work| &work.folder);
    std::iter::once(&sharing.folder)
        .chain(folders)
        .filter(|folder| folder.is_dir())
        .filter_map(|folder| Checkout::around(folder))
        .find(|checkout| Desk::of(checkout).as_ref() == Some(desk))
}

fn end(desk: &Desk, courier: &Courier, sharing: &Sharing) -> Result<(), String> {
    courier.take_down(&sharing.id)?;
    change(desk, |now| {
        // Turned on again meanwhile, it is under another name.
        if now.as_ref().is_some_and(|now| now.id == sharing.id) {
            *now = None;
        }
    })
}

/// Puts this person's state there if it says something new, or if what is there is not theirs.
fn send(
    desk: &Desk,
    courier: &Courier,
    checkout: &Checkout,
    others: &mut Others,
    there: Option<&String>,
    at: i64,
) -> Result<(), String> {
    let Some(sharing) = Sharing::of(desk).filter(Sharing::is_on) else {
        return Ok(());
    };
    let (name, _) = git::signature(&checkout.folder);
    others.my_name.clone_from(&name);
    let state = mine(&desk.ledger(), &sharing, others, name, at).tidy(at);
    let is_in_place = there.is_some() && there == sharing.commits.last();
    let is_known_there = sharing
        .sent
        .as_ref()
        .is_some_and(|sent| !state.says_more_than(sent, MINUTES));
    if is_in_place && is_known_there {
        return Ok(());
    }
    let is_changed_by_another = match there {
        Some(there) => !sharing.commits.is_empty() && !sharing.commits.contains(there),
        None => sharing.sent.is_some(),
    };
    let text = serde_json::to_vec(&state).map_err(|e| e.to_string())?;
    let commit = courier.write(&text)?;
    // Noted before it goes: a push that ran out of time may have arrived all the same.
    keep(desk, |sharing| {
        let last_seen = sharing.commits.iter().position(|one| Some(one) == there);
        if let Some(older) = last_seen {
            sharing.commits.drain(..older);
        }
        sharing.commits.push(commit.clone());
        if sharing.commits.len() > COMMITS {
            sharing.commits.remove(1);
        }
    })?;
    courier.send(&sharing.id, &commit)?;
    if is_changed_by_another {
        others.restored = at;
    }
    keep(desk, |sharing| sharing.sent = Some(state))
}

/// All that leaves this computer is put together here.
fn mine(ledger: &Ledger, sharing: &Sharing, others: &Others, name: String, at: i64) -> State {
    let is_for_them = |work: &&Work| match work.state {
        Of::Working | Of::Yours => !work.files.is_empty() || work.said > sharing.since,
        Of::Done => at - work.ended < DAY && work.to.is_empty() && work.said > sharing.since,
        _ => false,
    };
    let mut work: Vec<&Work> = ledger.work.iter().filter(is_for_them).collect();
    work.sort_by_key(|work| std::cmp::Reverse(work.at));
    let asks = ledger
        .work
        .iter()
        .filter(|work| work.is_put_to_a_person() && work.is_kept() && at - work.began < UNANSWERED);
    let mut answers = others.answers(ledger);
    let here = Secrets::of(&sharing.folder);
    for answer in &mut answers {
        answer.what = here.hide(&answer.what);
    }
    State {
        pelta: VERSION,
        name,
        work: work
            .into_iter()
            .take(MOST_WORK)
            .map(|work| shared(work, sharing.since, at))
            .collect(),
        asks: asks
            .map(|work| Ask {
                id: work.id.clone(),
                to: work.person.clone(),
                what: here.hide(&work.goal),
                at: work.began,
                work: handed_over(ledger, sharing, work),
                priority: work.priority,
                waiting: ledger.waiting_for(&work.id),
                issue: work.issue,
            })
            .collect(),
        answers,
    }
}

fn shared(work: &Work, since: i64, at: i64) -> Shared {
    // The project's `.env` may name a secret now that it did not when this was said.
    let secrets = Secrets::of(&work.folder);
    let said = |words: &str| match work.said > since {
        true => secrets.hide(words),
        false => String::new(),
    };
    Shared {
        agent: work.agent.clone(),
        branch: work.branch.clone(),
        goal: said(&work.goal),
        topic: said(&work.topic),
        blocked: said(&work.blocked),
        stage: match work.state {
            Of::Working if at - work.at < TURN => Stage::Working,
            Of::Done => Stage::Done,
            _ => Stage::Paused,
        },
        began: work.began,
        at: work.at,
        files: work.files.clone(),
        more: 0,
    }
}

/// The facts of the work as they are now. Once it is over here, whoever took it on still finds
/// what they were given.
fn handed_over(ledger: &Ledger, sharing: &Sharing, ask: &Work) -> Option<HandedOver> {
    if ask.hands_over.is_empty() {
        return None;
    }
    let work = ledger.find(&ask.hands_over);
    let Some(work) = work.filter(|work| work.is_under_way()) else {
        let sent = sharing.sent.as_ref()?.asks.iter();
        return sent
            .filter(|sent| sent.id == ask.id)
            .find_map(|sent| sent.work.clone());
    };
    let secrets = Secrets::of(&work.folder);
    Some(HandedOver {
        // Handing it over is saying it to them.
        goal: secrets.hide(&work.goal),
        branch: work.branch.clone(),
        files: work.files.keys().cloned().collect(),
        more: 0,
        uncommitted: work.uncommitted,
        check: secrets.hide(&work.check.command),
        passed: work.check.passed,
    })
}

fn read_the_others(
    courier: &Courier,
    others: &mut Others,
    mut there: BTreeMap<String, String>,
    at: i64,
) -> Result<(), String> {
    there.remove(&others.me);
    others.people.retain(|id, _| there.contains_key(id));
    // Whoever is known stays, however many come after.
    let room = MOST_PEOPLE.saturating_sub(others.people.len());
    let strangers = there.keys().filter(|id| !others.people.contains_key(*id));
    let too_many: Vec<String> = strangers.skip(room).cloned().collect();
    others.left_out = too_many.len();
    for id in too_many {
        there.remove(&id);
    }
    there.retain(|id, commit| {
        let known = others.people.get(id);
        known.is_none_or(|person| person.commit != *commit)
    });

    if !there.is_empty() && courier.fetch(there.keys()).is_err() {
        let mut failed = 0;
        there.retain(|id, _| {
            let is_worth_a_try = failed < MOST_FAILED;
            let is_here = is_worth_a_try && courier.fetch_one(id).is_ok();
            failed += usize::from(is_worth_a_try && !is_here);
            // One that was tried is remembered below as it is, and not tried again until it changes.
            is_worth_a_try
        });
        // Unless it was the way there that failed.
        courier.list()?;
    }
    let is_first_look = others.read == 0;
    for (id, commit) in there {
        let text = courier.open(&commit);
        let state = text
            .and_then(|text| State::read(&text, at))
            .unwrap_or_default();
        let before = others.people.remove(&id);
        let mut known = others.people.values();
        let is_a_known_name =
            !state.name.is_empty() && known.any(|one| one.state.name == state.name);
        let is_new_since = match before {
            Some(before) if before.state.name == state.name => before.is_new_since,
            _ => (is_a_known_name && !is_first_look).then_some(at),
        };
        let person = Person {
            commit,
            state,
            is_new_since,
        };
        others.people.insert(id, person);
    }
    others.trim();
    others.read = at;
    Ok(())
}

/// Ends what was answered, and numbers what is news to the person.
fn take_in(desk: &Desk, others: &mut Others) -> Result<(), String> {
    let ledger = desk.ledger();
    for work in ledger
        .work
        .iter()
        .filter(|work| work.is_open_with_a_person())
    {
        let answer = others.answer_to(work);
        if let Some((who, answer)) = answer.filter(|(_, answer)| answer.stage == Progress::Answered)
        {
            let came_of_it = match answer.what.as_str() {
                "" => MERGED,
                said => said,
            };
            desk.add(&Line {
                at: now(),
                what: What::Answered {
                    id: work.id.clone(),
                    answer: came_of_it.to_string(),
                    by: match work.is_for_anyone() {
                        true => who,
                        false => String::new(),
                    },
                },
                ..Line::default()
            })?;
        }
    }
    // Whoever does what was asked tells GitHub of its issue.
    for asked in others.asked(&ledger.replies) {
        let reply = ledger.replies.get(&asked.number());
        let work = reply.and_then(|reply| ledger.find(&reply.work));
        if let Some(work) = work.filter(|work| work.issue == 0 && asked.ask.issue != 0) {
            desk.add(&Line {
                at: now(),
                what: What::Linked {
                    id: work.id.clone(),
                    issue: asked.ask.issue,
                },
                ..Line::default()
            })?;
        }
    }
    others.number_what_came(&desk.ledger());
    Ok(())
}
