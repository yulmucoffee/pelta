//! The commands an agent runs. Those that say something each add one line to the journal, and the
//! agent's hook may have added the same line before: every one of them can be said twice.

use super::agent::{self, title};
use super::checkout::Checkout;
use super::desk::{now, Desk};
use super::journal::{Line, What};
use super::ledger::Ledger;
use super::say;
use super::scrub;
use super::share;
use super::team::{self, Others};
use super::tend;
use super::text::{ago, one_line, some_of};
use super::together::{self, Waiting};
use super::wire::NAME;
use super::work::{id_of, is_id, Kind, Note, State, Work};
use super::{cannot, done, git, Outcome};
use std::path::Path;
use std::time::Duration;

const DAY: i64 = 24 * 60 * 60;
const WEEK: i64 = 7 * DAY;
const MOST: usize = 10;
const FILES: usize = 5;
/// It is cut once the secrets are out of it.
const WHOLE: usize = usize::MAX;
const TOPICS: usize = 6;
/// How long a command waits for the exchange that carries what it said.
const UNTIL_SENT: Duration = Duration::from_secs(30);
const NEW_COMPUTER: &str = "\nthat name also came from a new computer lately. Tell your person, in case it is not who they mean";
const ASK: &str = "pelta ask <agent> \"<what, and how it can tell that it is done>\"";

/// What a command says, or how it should have been written. `None` for one that says nothing.
pub fn read(args: &[&str]) -> Option<Result<What, Outcome>> {
    let (command, rest) = args.split_first()?;
    Some(match *command {
        "goal" => goal(rest),
        "learned" => learned(rest),
        "later" => later(rest),
        "ask" => ask(rest),
        "answer" => answer(rest),
        _ => return None,
    })
}

/// The words of a command and the values of these flags. `None` for a flag it does not know.
fn parts<'a, const N: usize>(
    args: &[&'a str],
    flags: [&str; N],
) -> Option<(String, [Option<&'a str>; N])> {
    let mut words = Vec::new();
    let mut values = [None; N];
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match flags.iter().position(|flag| flag == arg) {
            Some(at) => values[at] = Some(*args.next()?),
            None if arg.starts_with("--") => return None,
            None => words.push(*arg),
        }
    }
    Some((words.join(" "), values))
}

fn goal(args: &[&str]) -> Result<What, Outcome> {
    match parts(args, ["--topic", "--blocked"]) {
        Some((goal, [topic, blocked])) if !goal.is_empty() || blocked.is_some() => Ok(What::Goal {
            goal: one_line(&goal, WHOLE),
            topic: one_line(topic.unwrap_or_default(), WHOLE),
            blocked: blocked.map(|why| one_line(why, WHOLE)),
        }),
        _ => Err(cannot(
            "goal takes what the change is for",
            "pelta goal \"<what it is for>\" --topic \"<a word>\"",
        )),
    }
}

fn learned(args: &[&str]) -> Result<What, Outcome> {
    let (kind, words) = match args {
        ["drop", id] if is_id(id) => return Ok(What::Unlearned(id.to_string())),
        ["--rule", words @ ..] => (Kind::Rule, words),
        ["--dead-end", words @ ..] => (Kind::DeadEnd, words),
        words => (Kind::Fix, words),
    };
    let line = one_line(&words.join(" "), WHOLE);
    if line.is_empty() || line.starts_with("--") {
        return Err(cannot(
            "learned takes one line",
            "pelta learned [--rule | --dead-end] \"<what, and why>\"",
        ));
    }
    Ok(What::Learned {
        id: id_of(&["learned", &line]),
        kind,
        line,
    })
}

fn later(args: &[&str]) -> Result<What, Outcome> {
    match args {
        ["start", id] if is_id(id) || team::is_number(id) => {
            return Ok(What::Taken(id.to_string()))
        }
        ["drop", id] if is_id(id) => return Ok(What::Crossed(id.to_string())),
        _ => {}
    }
    match parts(args, ["--after"]) {
        Some((what, [after])) if !what.is_empty() && after.is_none_or(is_id) => {
            let goal = one_line(&what, WHOLE);
            Ok(What::Kept {
                id: id_of(&["later", &goal]),
                goal,
                after: after.unwrap_or_default().to_string(),
                to: String::new(),
                person: Vec::new(),
                hands_over: String::new(),
            })
        }
        _ => Err(cannot(
            "later takes what your person wants kept for later",
            "pelta later \"<what>\" [--after <id>], or `pelta later start <id>`, or `pelta later drop <id>`",
        )),
    }
}

fn ask(args: &[&str]) -> Result<What, Outcome> {
    let wrong = || cannot("ask takes an agent and what you want of it", ASK);
    let [who, words @ ..] = args else {
        return Err(wrong());
    };
    let Some((words, [with])) = parts(words, ["--with"]) else {
        return Err(wrong());
    };
    let goal = one_line(&words, WHOLE);
    if goal.is_empty() || with.is_some_and(|id| !is_id(id)) {
        return Err(wrong());
    }
    let agent = agent::named(&who.to_lowercase()).map(|agent| agent.name());
    if agent.is_some() && with.is_some() {
        return Err(cannot(
            "--with is for a teammate. An agent on this computer is told of the work when it is at its files",
            ASK,
        ));
    }
    // Any other name is a teammate's, or nobody's: `addressed` finds out.
    let to = agent.map_or_else(|| one_line(who, NAME), str::to_string);
    Ok(What::Kept {
        id: id_of(&["ask", &to, &goal]),
        goal,
        after: String::new(),
        to,
        person: Vec::new(),
        hands_over: with.unwrap_or_default().to_string(),
    })
}

fn answer(args: &[&str]) -> Result<What, Outcome> {
    match args {
        [id, words @ ..] if (is_id(id) || team::is_number(id)) && !words.is_empty() => {
            Ok(What::Answered {
                id: id.to_string(),
                answer: one_line(&words.join(" "), WHOLE),
                by: String::new(),
            })
        }
        _ => Err(cannot(
            "answer takes the id of what was asked and what came of it",
            "pelta answer <id> \"<what came of it>\"",
        )),
    }
}

/// The project that something said is about, and what of it is written down: without secrets, and
/// with the teammate behind the name in a request.
pub fn addressed(checkout: &Checkout, said: What) -> Result<(Desk, What), Outcome> {
    let desk = Desk::of(checkout).ok_or_else(|| {
        cannot(
            "this computer names no home folder to keep records in",
            "set PELTA_HOME to a folder that can be written",
        )
    })?;
    let said = scrub::clean(said, &checkout.folder);
    match said {
        What::Kept {
            to,
            goal,
            hands_over,
            after,
            ..
        } if !to.is_empty() && agent::named(&to).is_none() => {
            let others = Others::of(&desk).ok_or_else(|| {
                let names: Vec<&str> = agent::all().iter().map(|agent| agent.name()).collect();
                cannot(
                    &format!("no agent `{to}`. There is: {}", names.join(", ")),
                    ASK,
                )
            })?;
            let (to, person) = others.find(&to)?;
            let ledger = desk.ledger();
            let is_at_hand = |id: &str| ledger.find(id).is_some_and(Work::is_under_way);
            if !hands_over.is_empty() && !is_at_hand(&hands_over) {
                return Err(no_such(&hands_over));
            }
            let said = What::Kept {
                id: id_of(&["ask", &to, &goal]),
                goal,
                after,
                to,
                person,
                hands_over,
            };
            Ok((desk, said))
        }
        What::Answered { ref id, .. } if team::is_number(id) => Ok((team::desk_asked(id)?, said)),
        What::Taken(ref id) if team::is_number(id) => match team::desk_asked(id)? == desk {
            true => Ok((desk, said)),
            false => Err(cannot(
                &format!("{id} was asked in another project"),
                "cd into the project that `pelta inbox` names with it",
            )),
        },
        What::Answered { ref id, .. } => {
            let ledger = desk.ledger();
            let is_theirs = ledger.find(id).is_some_and(Work::is_put_to_a_person);
            match is_theirs {
                true => Err(cannot(
                    &format!("{id} was put to a teammate, and only they can answer it"),
                    &format!("pelta later drop {id}   (takes it back)"),
                )),
                false => Ok((desk, said)),
            }
        }
        said => Ok((desk, said)),
    }
}

/// Adds what was said to the journal of its project.
pub fn note(
    desk: &Desk,
    checkout: &Checkout,
    agent: &str,
    session: &str,
    said: What,
) -> Result<(), String> {
    desk.add(&Line {
        at: now(),
        agent: agent.to_string(),
        session: session.to_string(),
        folder: checkout.folder.clone(),
        branch: checkout.branch(),
        told: Vec::new(),
        what: said,
    })
}

/// Whether this goes to a teammate, and so off this computer.
pub fn is_for_teammates(said: &What, ledger: &Ledger) -> bool {
    match said {
        What::Kept { person, .. } => !person.is_empty(),
        What::Answered { id, .. } | What::Taken(id) if team::is_number(id) => true,
        What::Crossed(id) | What::Taken(id) => {
            ledger.find(id).is_some_and(Work::is_put_to_a_person)
        }
        _ => false,
    }
}

pub fn say(cwd: &Path, args: &[&str]) -> Outcome {
    let said = match read(args) {
        Some(Ok(said)) => said,
        Some(Err(outcome)) => return outcome,
        None => return cannot("nothing was said", "pelta --help"),
    };
    let Some(checkout) = Checkout::around(cwd) else {
        return not_here();
    };
    let (desk, said) = match addressed(&checkout, said) {
        Ok(addressed) => addressed,
        Err(outcome) => return outcome,
    };
    // The hook of whoever runs this has just written, and an agent that waits for another has not.
    let before = desk.ledger();
    let last_seen = |session: &str| before.sessions.get(session).map(|session| session.at);
    let running = agent::running_this().max_by_key(|(_, session)| last_seen(session));
    let (agent, session) = match running {
        Some((agent, session)) => (agent.name(), session),
        // Any program can say what it works on. One without a session is known by its folder.
        None => ("", format!("in {}", checkout.folder.display())),
    };
    let wrote = note(&desk, &checkout, agent, &session, said.clone());
    let mut now_known = desk.ledger();
    if let Err(error) = wrote {
        // An agent's sandbox may keep its commands from writing here. Its hook wrote it already.
        if !is_in(&now_known, &session, &said) {
            return cannot(&error, "run the same command again by itself, and outside the sandbox if that is not enough");
        }
    }
    if !is_for_teammates(&said, &before) {
        return report(&said, &now_known, share::is_on(&desk));
    }
    if matches!(&said, What::Kept { hands_over, .. } if !hands_over.is_empty()) {
        now_known = tend::look(&desk);
    }
    let went = share::exchange(&desk, UNTIL_SENT);
    let mut outcome = report(&said, &now_known, true);
    if let What::Kept { person, .. } = &said {
        if Others::of(&desk).is_some_and(|others| others.is_any_new(person)) {
            outcome.text.push_str(NEW_COMPUTER);
        }
    }
    if let Err(why) = went {
        outcome.text.push_str(&format!(
            "\nit has not gone up yet, and is tried again by itself: {why}"
        ));
    }
    outcome
}

fn is_in(ledger: &Ledger, session: &str, said: &What) -> bool {
    match said {
        What::Goal { .. } => ledger
            .work_of(session)
            .is_some_and(|work| now() - work.at < 60),
        What::Learned { id, .. } => ledger.notes.iter().any(|note| note.id == *id),
        What::Unlearned(id) => ledger.notes.iter().all(|note| note.id != *id),
        What::Kept { id, .. } => ledger.find(id).is_some(),
        What::Taken(id) if team::is_number(id) => ledger.replies.contains_key(id),
        What::Taken(id) => ledger.find(id).is_some_and(|work| work.is_on(session)),
        What::Answered { id, .. } if team::is_number(id) => ledger.replies.contains_key(id),
        What::Answered { id, .. } | What::Crossed(id) => {
            ledger.find(id).is_some_and(|work| work.state.is_over())
        }
        _ => true,
    }
}

fn no_such(id: &str) -> Outcome {
    cannot(&format!("nothing here goes by {id}"), "pelta status")
}

fn report(said: &What, after: &Ledger, is_shared: bool) -> Outcome {
    match said {
        What::Goal {
            goal,
            topic,
            blocked,
        } => {
            let mut words = vec![goal.as_str()];
            words.extend(blocked.as_deref());
            words.retain(|words| !words.is_empty());
            let whom = if is_shared { ", for your teammates too" } else { "" };
            let mut said = format!("noted{whom}: {}", words.join(" / blocked: "));
            let mut others = after.topics();
            others.retain(|other| other != topic);
            // The same part of a project under two names would be two lines on the screen.
            if !others.is_empty() && !goal.is_empty() {
                others.truncate(TOPICS);
                said.push_str(&format!("\nother topics here: {}", others.join(", ")));
            }
            done(said)
        }
        What::Learned { id, .. } => done(format!(
            "kept as {id}. Your person's agents are told when it bears on what they do. `pelta learned drop {id}` takes it out"
        )),
        What::Unlearned(id) => done(format!("{id} is not told to anyone any more")),
        What::Kept { id, to, after, .. } if to.is_empty() => done(match after.as_str() {
            "" => format!("kept for later as {id}"),
            other => format!("kept for later as {id}, after {other}"),
        }),
        What::Kept {
            id,
            goal,
            to,
            person,
            hands_over,
            ..
        } if !person.is_empty() => {
            let mut lines = vec![
                format!("asked, as {id}:"),
                format!("> {to}: {goal}"),
                format!("They hear of it when they next speak to their agent. That they are at it and what came of it reaches your person by itself, so do not wait for it. `pelta later drop {id}` takes it back"),
            ];
            lines.extend(after.find(hands_over).and_then(cannot_be_reached));
            done(lines.join("\n"))
        }
        What::Kept { id, to, .. } => done(format!(
            "asked, as {id}. {} is told when your person next speaks to it, so do not wait for it",
            title(to)
        )),
        What::Answered { id, .. } if team::is_number(id) => done(format!("answered {id}")),
        What::Taken(id) if team::is_number(id) => done(format!(
            "yours now, and whoever asked sees that. Once it is done or turned down: `pelta answer {id} \"<what came of it>\"`"
        )),
        What::Taken(id) | What::Crossed(id) | What::Answered { id, .. } => {
            let Some(work) = after.find(id) else {
                return no_such(id);
            };
            done(match said {
                What::Taken(_) => format!("yours now: {}", work.goal),
                What::Crossed(_) => format!("taken off the list: {}", work.goal),
                _ => format!("answered: {}", work.goal),
            })
        }
        _ => done(""),
    }
}

/// What keeps a teammate from taking on this work, if anything does.
fn cannot_be_reached(work: &Work) -> Option<String> {
    let what = match work.uncommitted {
        0 if git::is_pushed(&work.folder, &work.branch) => return None,
        0 => "its branch is not pushed".to_string(),
        some => format!("{some} of its files are not committed"),
    };
    Some(format!(
        "next: {what}, so they cannot get at the work yet. Ask your person whether to push branch {}",
        work.branch
    ))
}

fn not_here() -> Outcome {
    cannot(
        "this folder is not in a git repository",
        "cd into the project it is about",
    )
}

fn desks() -> Vec<(Desk, Ledger)> {
    let mut all: Vec<(Desk, Ledger)> = std::thread::scope(|scope| {
        let looking: Vec<_> = Desk::all()
            .into_iter()
            .map(|desk| {
                scope.spawn(move || {
                    let ledger = tend::look(&desk);
                    (desk, ledger)
                })
            })
            .collect();
        looking
            .into_iter()
            .filter_map(|one| one.join().ok())
            .collect()
    });
    all.sort_by_key(|(_, ledger)| std::cmp::Reverse(ledger.work.iter().map(|work| work.at).max()));
    all
}

/// The same, with what teammates sent since.
fn desks_with_teammates() -> Vec<(Desk, Ledger)> {
    let mut all = desks();
    let desks: Vec<Desk> = all.iter().map(|(desk, _)| desk.clone()).collect();
    share::refresh(&desks);
    for (desk, ledger) in &mut all {
        if share::is_on(desk) {
            *ledger = desk.ledger();
        }
    }
    all
}

/// The project as its person would call it: by its folder.
fn project(desk: &Desk, ledger: &Ledger) -> String {
    ledger
        .work
        .iter()
        .filter_map(|work| work.folder.file_name())
        .next_back()
        .map(|name| name.to_string_lossy().into_owned())
        .or_else(|| Others::of(desk).map(|others| others.project))
        .unwrap_or_default()
}

pub fn status(cwd: &Path) -> Outcome {
    let Some(desk) = Desk::around(cwd) else {
        return not_here();
    };
    let mut ledger = match desk.at.is_dir() {
        true => tend::look(&desk),
        false => Ledger::default(),
    };
    if share::is_on(&desk) {
        share::refresh(std::slice::from_ref(&desk));
        ledger = desk.ledger();
    }
    let mut lines = under_way(&ledger);
    // An agent without hooks is told of these nowhere else.
    group(&mut lines, "learned here:", learned_here(&ledger));
    let theirs = together::status(&desk, &ledger);
    if lines.is_empty() {
        lines.push("nothing is under way here".to_string());
        if theirs.is_empty() {
            lines.push("next: pelta status all".to_string());
        }
    }
    lines.extend(theirs);
    done(lines.join("\n"))
}

fn learned_here(ledger: &Ledger) -> Vec<String> {
    let at = now();
    let mut notes: Vec<&Note> = ledger.notes.iter().collect();
    notes.sort_by_key(|note| (note.kind != Kind::Rule, std::cmp::Reverse(note.at)));
    notes.into_iter().map(|note| noted(note, at)).collect()
}

fn noted(note: &Note, at: i64) -> String {
    format!("{} {} ({})", note.id, note.line, say::origin(note, at))
}

pub fn status_everywhere() -> Outcome {
    let mut lines = Vec::new();
    for (desk, ledger) in desks_with_teammates() {
        let mut here = under_way(&ledger);
        here.extend(together::status(&desk, &ledger));
        if !here.is_empty() {
            lines.push(format!("{}:", project(&desk, &ledger)));
            lines.extend(here);
        }
    }
    if lines.is_empty() {
        lines.push("nothing is under way in any project".to_string());
    }
    done(lines.join("\n"))
}

fn under_way(ledger: &Ledger) -> Vec<String> {
    let at = now();
    let mut lines = Vec::new();
    let mut work: Vec<&Work> = ledger
        .work
        .iter()
        .filter(|work| work.is_under_way() && !(work.files.is_empty() && work.goal.is_empty()))
        .collect();
    work.sort_by_key(|work| std::cmp::Reverse(work.at));
    for work in work.into_iter().take(MOST) {
        let state = match work.state {
            State::Working => "at work",
            _ => "left off",
        };
        lines.push(format!(
            "{} {} {state} {}, {}",
            work.id,
            title(&work.agent),
            say::place(work),
            ago(at - work.at)
        ));
        lines.extend(say::card_lines(work).iter().map(|line| format!("  {line}")));
    }
    let kept: Vec<String> = ledger.work.iter().rev().filter_map(kept).collect();
    group(&mut lines, "for later:", kept);
    let over: Vec<String> = ledger
        .work
        .iter()
        .rev()
        .filter(|work| work.state.is_over() && at - work.ended < DAY && work.to.is_empty())
        .map(|work| over(work, at))
        .collect();
    group(&mut lines, "ended since yesterday:", over);
    lines
}

/// A heading and the first of a list, with how many more there are.
fn group(lines: &mut Vec<String>, heading: &str, all: Vec<String>) {
    if all.is_empty() {
        return;
    }
    lines.push(heading.to_string());
    let more = all.len().saturating_sub(MOST);
    lines.extend(all.into_iter().take(MOST));
    if more > 0 {
        lines.push(format!("and {more} more"));
    }
}

fn kept(work: &Work) -> Option<String> {
    if work.is_put_to_a_person() {
        return None;
    }
    let waits = match work.state {
        State::Later if work.to.is_empty() => String::new(),
        State::Later => format!(" (put to {}, no answer yet)", title(&work.to)),
        State::Waiting => format!(" (after {} is finished)", work.after),
        _ => return None,
    };
    let ready = work.state == State::Later && !work.after.is_empty();
    let ready = if ready {
        " (ready: what it waited for is over)"
    } else {
        ""
    };
    Some(format!("{} {}{waits}{ready}", work.id, work.goal))
}

fn over(work: &Work, at: i64) -> String {
    let how = match work.state {
        State::Done => "done",
        _ => "dropped",
    };
    format!("{how} {}: {}", ago(at - work.ended), say::named(work))
}

/// What waits for the person, in every project.
pub fn inbox() -> Outcome {
    let at = now();
    let (mut answers, mut blocked, mut yours, mut later) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut theirs = Waiting::default();
    for (desk, ledger) in desks_with_teammates() {
        let place = project(&desk, &ledger);
        theirs.add(&desk, &ledger, &place);
        heard(&desk, &ledger);
        let own = ledger.work.iter().rev();
        for work in own.filter(|work| !work.is_put_to_a_person()) {
            let files: Vec<String> = work.files.keys().cloned().collect();
            let line = format!("{} in {place}: {}", work.id, say::named(work));
            match work.state {
                State::Done if !work.answer.is_empty() && at - work.ended < DAY => answers.push(
                    format!("{line}\n  {} answered: {}", title(&work.to), work.answer),
                ),
                State::Yours | State::Working if !work.blocked.is_empty() => {
                    blocked.push(format!("{line}\n  blocked: {}", work.blocked));
                }
                State::Yours if !files.is_empty() => yours.push(format!(
                    "{line} ({}, {}, {})",
                    title(&work.agent),
                    ago(at - work.at),
                    some_of(&files, FILES, 0)
                )),
                _ => later.extend(kept(work).map(|line| format!("{line}, in {place}"))),
            }
        }
    }
    let mut lines = Vec::new();
    let is_any_asked = !theirs.asked.is_empty();
    let is_any_theirs = is_any_asked || !theirs.answered.is_empty() || !theirs.stuck.is_empty();
    group(&mut lines, "asked of your person:", theirs.asked);
    group(&mut lines, "answers from teammates:", theirs.answered);
    group(
        &mut lines,
        "teammates who say your person holds them up:",
        theirs.stuck,
    );
    if is_any_theirs {
        lines.push(together::RULES.to_string());
    }
    if is_any_asked {
        lines.push(together::HOW_TO_ANSWER.to_string());
    }
    group(&mut lines, "answers:", answers);
    group(&mut lines, "blocked:", blocked);
    group(
        &mut lines,
        "the agent is finished for now, and the change is not in the main branch:",
        yours,
    );
    group(&mut lines, "for later:", later);
    group(
        &mut lines,
        "asked of teammates, no answer yet:",
        theirs.open,
    );
    if lines.is_empty() {
        lines.push("nothing waits for your person".to_string());
    }
    lines.extend(theirs.trouble);
    done(lines.join("\n"))
}

/// The person is shown all of it now, so no session has to tell them.
fn heard(desk: &Desk, ledger: &Ledger) {
    let Some(news) = Others::of(desk).and_then(|others| others.news(ledger)) else {
        return;
    };
    let (agent, session) = agent::running_this()
        .next()
        .map_or(("", "in a terminal".to_string()), |(agent, session)| {
            (agent.name(), session)
        });
    let _ = desk.add(&Line {
        at: now(),
        agent: agent.to_string(),
        session,
        told: vec![news.key],
        ..Line::default()
    });
}

/// What came of the last seven days, on one page.
pub fn week() -> Outcome {
    let at = now();
    let mut lines = Vec::new();
    for (desk, ledger) in desks() {
        let mut work: Vec<Work> = desk.past();
        work.extend(ledger.work.iter().cloned());
        work.retain(|work| work.state.is_over() && at - work.ended < WEEK && work.to.is_empty());
        work.sort_by_key(|work| std::cmp::Reverse(work.ended));
        let of = |state: State| -> Vec<String> {
            let some = work.iter().filter(|work| work.state == state);
            some.map(|work| match work.topic.as_str() {
                "" => format!("  {}", say::named(work)),
                topic => format!("  {topic}: {}", say::named(work)),
            })
            .collect()
        };
        let notes: Vec<String> = ledger
            .notes
            .iter()
            .filter(|note| at - note.at < WEEK)
            .map(|note| format!("  {}", noted(note, at)))
            .collect();
        let (finished, dropped) = (of(State::Done), of(State::Dropped));
        if finished.len() + dropped.len() + notes.len() == 0 {
            continue;
        }
        lines.push(format!("{}:", project(&desk, &ledger)));
        group(&mut lines, &format!("{} done", finished.len()), finished);
        group(&mut lines, &format!("{} dropped", dropped.len()), dropped);
        group(&mut lines, &format!("{} learned", notes.len()), notes);
    }
    if lines.is_empty() {
        lines.push("nothing ended in the last seven days".to_string());
    }
    done(lines.join("\n"))
}
