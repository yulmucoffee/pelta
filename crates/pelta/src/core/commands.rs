//! The commands an agent runs. Those that say something each add one line to the journal, and the
//! agent's hook may have added the same line before: every one of them can be said twice.

use super::agent::{self, title};
use super::checkout::Checkout;
use super::desk::{now, Desk};
use super::issues::{self, Found, Issues};
use super::joined::{self, Beside};
use super::journal::{Line, What};
use super::ledger::Ledger;
use super::open::{self, Open};
use super::say;
use super::scrub;
use super::share;
use super::team::{self, Others};
use super::tend;
use super::text::{ago, one_line, some_of};
use super::together::{self, Waiting};
use super::wire::{ANYONE, NAME};
use super::work::{id_of, is_id, turn, Kind, Note, Priority, State, Work, GOAL};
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
const ISSUE: &str = "--issue";
const NEW: &str = "new";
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
            is_across: false,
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
        ["--together", names @ ..] => return named(names).map(What::Joined),
        ["--apart", names @ ..] => return named(names).map(What::Parted),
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

fn named(names: &[&str]) -> Result<Vec<Beside>, Outcome> {
    if names.is_empty() || names.iter().any(|name| name.starts_with("--")) {
        return Err(cannot(
            "that takes the folders of repositories",
            "pelta learned --together <folder>..., or --apart for one that is a project of its own",
        ));
    }
    let one = |name: &&str| Beside {
        name: name.to_string(),
        ..Beside::default()
    };
    Ok(names.iter().map(one).collect())
}

/// Which issue the person wants for a task.
#[derive(Clone, Copy)]
enum Wanted {
    New,
    Number(u64),
}

fn wanted(issue: &str) -> Option<Wanted> {
    if issue == NEW {
        return Some(Wanted::New);
    }
    let number = issue.parse().ok().filter(|number| *number > 0)?;
    Some(Wanted::Number(number))
}

fn wanted_in(args: &[&str]) -> Option<Wanted> {
    let mut pairs = args.windows(2).filter(|two| two[0] == ISSUE);
    pairs.next_back().and_then(|two| wanted(two[1]))
}

/// Whether this links a task to an issue, of which GitHub is then told in the person's name.
pub fn wants_an_issue(args: &[&str]) -> bool {
    matches!(args, ["later" | "ask", ..]) && args.contains(&ISSUE)
}

/// How soon the person wants a task. `None` where that or the issue is not one there can be.
fn priority_of(priority: Option<&str>, issue: Option<&str>) -> Option<Priority> {
    if let Some(issue) = issue {
        wanted(issue)?;
    }
    match priority {
        Some(word) => Priority::named(word),
        None => Some(Priority::Unsaid),
    }
}

fn later(args: &[&str]) -> Result<What, Outcome> {
    match args {
        ["start", name] if issues::number(name).is_some() => {
            let issue = issues::number(name).unwrap_or_default();
            return Ok(What::Picked {
                id: issues::id_of_work(issue),
                issue,
            });
        }
        ["start", id] if is_id(id) || team::is_number(id) => {
            return Ok(What::Taken(id.to_string()))
        }
        ["drop", id] if is_id(id) => return Ok(What::Crossed(id.to_string())),
        // Kept as something to do, it would look as if it had been done.
        ["start" | "drop", id] if !id.contains(char::is_whitespace) => {
            return Err(no_such(&one_line(id, NAME)))
        }
        _ => {}
    }
    let wrong = || {
        cannot(
            "later takes what your person wants kept for later",
            "pelta later \"<what>\" [--after <id>] [--priority urgent|low] [--issue new|<number>], or `pelta later start <id>`, or `pelta later drop <id>`",
        )
    };
    match parts(args, ["--after", "--priority", ISSUE]) {
        Some((what, [after, priority, issue])) if !what.is_empty() && after.is_none_or(is_id) => {
            let priority = priority_of(priority, issue).ok_or_else(wrong)?;
            let goal = one_line(&what, WHOLE);
            Ok(What::Kept {
                id: id_of(&["later", &goal]),
                goal,
                after: after.unwrap_or_default().to_string(),
                to: String::new(),
                person: Vec::new(),
                hands_over: String::new(),
                priority,
            })
        }
        _ => Err(wrong()),
    }
}

fn ask(args: &[&str]) -> Result<What, Outcome> {
    let wrong = || cannot("ask takes an agent and what you want of it", ASK);
    let [who, words @ ..] = args else {
        return Err(wrong());
    };
    let Some((words, [with, priority, issue])) = parts(words, ["--with", "--priority", ISSUE])
    else {
        return Err(wrong());
    };
    let priority = priority_of(priority, issue).ok_or_else(wrong)?;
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
        priority,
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
    let desk = Desk::of(checkout).ok_or_else(no_home)?;
    let said = scrub::clean(said, &checkout.folder);
    match said {
        What::Kept {
            to,
            goal,
            hands_over,
            after,
            priority,
            ..
        } if !to.is_empty() && agent::named(&to).is_none() => {
            let is_for_anyone = to.to_lowercase() == team::TEAM;
            let others = Others::of(&desk).ok_or_else(|| {
                if is_for_anyone {
                    return cannot(
                        "this project is not shared, so it has no team",
                        "pelta later \"<what>\"   (keeps it for your person)",
                    );
                }
                let names: Vec<&str> = agent::all().iter().map(|agent| agent.name()).collect();
                cannot(
                    &format!("no agent `{to}`. There is: {}", names.join(", ")),
                    ASK,
                )
            })?;
            let (to, person) = match is_for_anyone {
                true => (team::TEAM.to_string(), vec![ANYONE.to_string()]),
                false => others.find(&to)?,
            };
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
                priority,
            };
            Ok((desk, said))
        }
        What::Picked { id, issue } => {
            let ledger = desk.ledger();
            let of_it = |work: &&Work| work.issue == issue && !work.state.is_over();
            let said = match ledger.work.iter().find(of_it) {
                Some(work) => What::Taken(work.id.clone()),
                None => What::Picked { id, issue },
            };
            Ok((desk, said))
        }
        What::Answered { ref id, .. } if team::is_number(id) => {
            let desk = team::desk_asked(id)?;
            let ledger = desk.ledger();
            match Others::of(&desk).is_some_and(|others| others.is_left_to_the_team(id, &ledger)) {
                true => Err(cannot(
                    &format!("{id} is for anyone in the team, and an answer from someone who has not taken it on would end it for all"),
                    &format!("pelta later start {id}   (once your person wants to do it. To turn it down, leave it)"),
                )),
                false => Ok((desk, said)),
            }
        }
        What::Taken(ref id) if team::is_number(id) => match team::desk_asked(id)? == desk {
            true => {
                let is_mine = desk.ledger().replies.contains_key(id);
                match others_at(&desk, id).filter(|_| !is_mine) {
                    Some(who) => Err(cannot(
                        &format!("someone already took that on:\n> {who}"),
                        "tell your person, and leave it to them",
                    )),
                    None => Ok((desk, said)),
                }
            }
            false => Err(cannot(
                &format!("{id} was asked in another project"),
                "cd into the project that `pelta inbox` names with it",
            )),
        },
        What::Taken(ref id) if desk.ledger().find(id).is_none() => match joined::brought(id) {
            Some(brought) => Ok((desk, brought?)),
            None => Ok((desk, said)),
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

/// Who else is at what was put to anyone.
fn others_at(desk: &Desk, number: &str) -> Option<String> {
    let who = Others::of(desk)?.others_at(number);
    (!who.is_empty()).then(|| who.join("\n> "))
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

/// Whether this begins something that has an issue, or that a teammate says has one.
pub fn begins_an_issue(said: &What, desk: &Desk) -> bool {
    match said {
        What::Picked { .. } => true,
        What::Taken(id) if team::is_number(id) => {
            Others::of(desk).is_some_and(|others| others.issue_of(id) != 0)
        }
        What::Taken(id) => desk.ledger().find(id).is_some_and(|work| work.issue != 0),
        _ => false,
    }
}

pub fn say(cwd: &Path, args: &[&str]) -> Outcome {
    let said = match read(args) {
        Some(Ok(said)) => said,
        Some(Err(outcome)) => return outcome,
        None => return cannot("nothing was said", "pelta --help"),
    };
    let sessions: Vec<String> = agent::running_this().map(|(_, session)| session).collect();
    let placed = joined::placed(cwd, &sessions, said).and_then(|(checkout, said)| {
        let (desk, said) = addressed(&checkout, said)?;
        Ok((checkout, desk, said))
    });
    let (checkout, desk, said) = match placed {
        Ok(placed) => placed,
        Err(outcome) => return outcome,
    };
    let to_find = match (&said, wanted_in(args)) {
        (What::Picked { issue, .. }, _) => Some(*issue),
        (_, Some(Wanted::Number(issue))) => Some(issue),
        _ => None,
    };
    // Looked up before anything is written down. The number may be a pull request's, or nobody's.
    let found = match to_find.map(|number| open_issue(&desk, number)).transpose() {
        Ok(found) => found,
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
    let wrote = joined::note(&desk, &checkout, agent, &session, said.clone());
    let mut now_known = desk.ledger();
    if let Err(error) = wrote {
        // An agent's sandbox may keep its commands from writing here. Its hook wrote it already.
        if !is_in(&now_known, &session, &said) {
            return cannot(&error, "run the same command again by itself, and outside the sandbox if that is not enough");
        }
    }
    let note = |said| note(&desk, &checkout, agent, &session, said);
    let mut more = match (&said, wanted_in(args), found) {
        (What::Kept { id, .. }, Some(Wanted::New), _) => match make_an_issue(&desk, id, note) {
            Ok(issue) => format!("\nput on GitHub as {}", issues::name(issue)),
            Err(why) => format!("\nit is not on GitHub: {why}\nnext: tell your person. The same command tries it again"),
        },
        (What::Kept { id, .. } | What::Picked { id, .. }, _, Some(found)) => link(id, &found, note),
        (What::Taken(number), ..) if team::is_number(number) => {
            link_as_asked(&desk, number, &now_known, note)
        }
        _ => String::new(),
    };
    if !more.is_empty() {
        now_known = desk.ledger();
    }
    if !is_for_teammates(&said, &before) {
        let work = now_known.work_of(&session).filter(|_| share::is_on(&desk));
        let mut outcome = report(&said, &now_known, whom(&now_known, work));
        outcome.text.push_str(&more);
        return outcome;
    }
    if matches!(&said, What::Kept { hands_over, .. } if !hands_over.is_empty()) {
        now_known = tend::look(&desk);
    }
    let went = share::exchange(&desk, UNTIL_SENT);
    if let What::Taken(id) = &said {
        if let Some(who) = others_at(&desk, id) {
            more.push_str(&format!(
                "\nsomeone else took it on too. Tell your person, so that only one of you does it:\n> {who}"
            ));
        }
    }
    let mut outcome = report(&said, &now_known, "");
    outcome.text.push_str(&more);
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

/// Said again of a task that has its issue, it makes no other.
fn make_an_issue(
    desk: &Desk,
    id: &str,
    note: impl FnOnce(What) -> Result<(), String>,
) -> Result<u64, String> {
    let ledger = desk.ledger();
    let work = ledger.find(id).ok_or("the task was not kept")?;
    if work.issue != 0 {
        return Ok(work.issue);
    }
    let made = issues::make(desk, &work.goal, work.priority)?;
    note(linked(id, &made))?;
    Ok(made.number)
}

fn open_issue(desk: &Desk, number: u64) -> Result<Found, Outcome> {
    let name = issues::name(number);
    match issues::look(desk, number) {
        Ok(Some(found)) => Ok(found),
        Ok(None) => Err(cannot(
            &format!("no open issue here goes by {name}"),
            "pelta status",
        )),
        Err(why) => Err(cannot(
            &format!("{name} cannot be looked up: {why}"),
            "see that `gh auth status` says your person is signed in, then run the same command",
        )),
    }
}

fn linked(id: &str, found: &Found) -> What {
    What::Linked {
        id: id.to_string(),
        issue: found.number,
        place: found.place.clone(),
    }
}

fn link(id: &str, found: &Found, note: impl FnOnce(What) -> Result<(), String>) -> String {
    let name = issues::name(found.number);
    match note(linked(id, found)) {
        Ok(()) => format!(
            "\nlinked to this issue on GitHub:\n> {name}: {}",
            found.title
        ),
        Err(why) => format!("\nit is not linked to {name}: {why}"),
    }
}

/// Only what the request names now, as the person sees it. Naming another issue later makes it
/// another request.
fn link_as_asked(
    desk: &Desk,
    number: &str,
    ledger: &Ledger,
    note: impl FnOnce(What) -> Result<(), String>,
) -> String {
    let issue = Others::of(desk).map_or(0, |others| others.issue_of(number));
    let work = ledger.replies.get(number);
    let work = work.and_then(|reply| ledger.find(&reply.work));
    let Some(work) = work.filter(|work| issue != 0 && work.issue == 0) else {
        return String::new();
    };
    let name = issues::name(issue);
    match issues::look(desk, issue) {
        Ok(Some(found)) => link(&work.id, &found, note),
        Ok(None) => format!("\nit is not linked to {name}, which is no open issue here"),
        Err(why) => format!("\nit is not linked to {name}: {why}"),
    }
}

/// Whether the issues of this project are read, which is the person's to say.
pub fn issues(cwd: &Path, is_on: bool) -> Outcome {
    let Some(checkout) = Checkout::around(cwd) else {
        return not_here();
    };
    let Some(desk) = Desk::of(&checkout) else {
        return no_home();
    };
    match (issues::turn(&desk, is_on), is_on) {
        (Err(why), _) => cannot(
            &format!("the issues cannot be read: {why}"),
            "see that `gh auth status` says your person is signed in, then `pelta issues on`",
        ),
        (Ok(_), false) => done("off: issues and pull requests on GitHub are not read from here, and no issue is changed, also those that work is linked to"),
        (Ok(issues), true) => {
            let mut lines = vec!["on: `pelta status` and `pelta inbox` show the issues your person has, and those nobody has. From now on, taking one on assigns it to your person without a question, and it is closed once that work is in the main branch. Tell them so. `pelta issues off` ends both".to_string()];
            lines.extend(together::issues(&desk, &issues, &desk.ledger()));
            done(lines.join("\n"))
        }
    }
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
        What::Joined(all) => all.iter().skip(1).all(|other| ledger.is_one_with(other)),
        What::Parted(named) => !named.iter().any(|other| ledger.is_one_with(other)),
        What::Taken(id) | What::Picked { id, .. } | What::Brought { id, .. } => {
            ledger.find(id).is_some_and(|work| work.is_on(session))
        }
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

/// How much of a goal teammates see. No work is given where they see nothing.
fn whom(ledger: &Ledger, work: Option<&Work>) -> &'static str {
    match work.map(|work| share::keeps_the_goal_back(ledger, work)) {
        None => "",
        Some(false) => ", for your teammates too",
        Some(true) => ", and your teammates see its topic and files alone",
    }
}

fn report(said: &What, after: &Ledger, whom: &str) -> Outcome {
    match said {
        What::Goal {
            goal,
            topic,
            blocked,
            ..
        } => {
            let mut words = vec![goal.as_str()];
            words.extend(blocked.as_deref());
            words.retain(|words| !words.is_empty());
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
        What::Joined(all) => done(format!(
            "one project now: {}. A rule for one of them is told in the others too. It stays on this computer",
            names_of(all)
        )),
        What::Parted(named) => done(format!(
            "on its own from now on: {}",
            names_of(named)
        )),
        What::Unlearned(id) => match joined::still_told(after, id) {
            Some(place) => cannot(
                &format!("{id} was given in {place}, and is still told there"),
                &format!("cd into {place}, then the same command"),
            ),
            None => done(format!("{id} is not told to anyone any more")),
        },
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
            let whom = match person[..] == [ANYONE] {
                true => "Everyone who shares this project sees it until someone takes it on. Who that is",
                false => "They hear of it when they next speak to their agent. That they are at it",
            };
            let mut lines = vec![
                format!("asked, as {id}:"),
                format!("> {to}: {goal}"),
                format!("{whom} and what came of it reaches your person by itself, so do not wait for it. `pelta later drop {id}` takes it back"),
            ];
            lines.extend(after.find(hands_over).and_then(cannot_be_reached));
            done(lines.join("\n"))
        }
        What::Kept { id, to, .. } => done(format!(
            "asked, as {id}. {} is told when your person next speaks to it, so do not wait for it",
            title(to)
        )),
        What::Answered { id, .. } if team::is_number(id) => done(format!("answered {id}")),
        What::Picked { issue, .. } => done(format!(
            "yours now: {}. Say in your own words what you do for it: `pelta goal \"<one line>\"`",
            issues::name(*issue)
        )),
        What::Taken(id) if team::is_number(id) => done(format!(
            "yours now, and whoever asked sees that. Once it is done or turned down: `pelta answer {id} \"<what came of it>\"`"
        )),
        What::Brought { goal, .. } => done(format!("yours now: {goal}")),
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

pub fn names_of(some: &[Beside]) -> String {
    let names: Vec<&str> = some.iter().map(|one| one.name.as_str()).collect();
    names.join(", ")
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

pub fn no_home() -> Outcome {
    cannot(
        "this computer names no home folder to keep records in",
        "set PELTA_HOME to a folder that can be written",
    )
}

pub fn not_here() -> Outcome {
    cannot(
        "this folder is not in a git repository",
        "cd into the project it is about",
    )
}

fn desks() -> Vec<(Desk, Ledger)> {
    let mut known = Desk::all();
    // The first question may come before the first piece of work.
    known.extend(here_on_github().filter(|desk| !known.contains(desk)));
    let mut all: Vec<(Desk, Ledger)> = std::thread::scope(|scope| {
        let looking: Vec<_> = known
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

fn here_on_github() -> Option<Desk> {
    let checkout = Checkout::around(&std::env::current_dir().ok()?)?;
    git::place_on_github(&checkout.folder)?;
    Desk::of(&checkout)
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
    issues::refresh(&desks);
    open::refresh(&desks);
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
        .or_else(|| {
            let folder = issues::checkout_of(desk)?.folder;
            Some(folder.file_name()?.to_string_lossy().into_owned())
        })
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
    let beside = ledger.joined();
    let mut learned = learned_here(&ledger);
    for (one, there) in joined::ledgers(&beside) {
        let rules = there.notes.iter().filter(|note| note.kind == Kind::Rule);
        let new = rules.filter(|note| ledger.notes.iter().all(|here| here.id != note.id));
        learned.extend(new.map(|note| format!("{}, for {}", noted(note, now()), one.name)));
    }
    group(&mut lines, "learned here:", learned);
    if desk.at.is_dir() || here_on_github().is_some() {
        issues::refresh(std::slice::from_ref(&desk));
        open::refresh(std::slice::from_ref(&desk));
    }
    let mut theirs = together::status(&desk, &ledger);
    theirs.extend(together::pulls(&desk, &Open::of(&desk), &ledger));
    theirs.extend(together::issues(&desk, &Issues::of(&desk), &ledger));
    if lines.is_empty() {
        lines.push("nothing is under way here".to_string());
        if theirs.is_empty() {
            lines.push("next: pelta status all".to_string());
        }
    }
    if !beside.is_empty() {
        lines.push(format!("one project with: {}", names_of(&beside)));
    }
    lines.extend(theirs);
    done(lines.join("\n"))
}

/// Who else changes a file, and how, for an agent that is about to.
pub fn status_of(cwd: &Path, file: &str) -> Outcome {
    let Some(checkout) = Checkout::around(cwd) else {
        return not_here();
    };
    let found = Desk::of(&checkout).zip(checkout.name_of(&cwd.join(file)));
    let Some((desk, file)) = found.filter(|(_, file)| is_a_file(&checkout, file)) else {
        return cannot(
            &format!("there is no file {} here", one_line(file, NAME)),
            "pelta status [all | week | <file>]",
        );
    };
    let at = now();
    let ledger = desk.ledger();
    let work = ledger.work.iter().rev();
    let mut lines: Vec<String> = work
        .filter(|work| work.is_under_way() && work.files.contains_key(&file))
        .filter(|work| !agent::running_this().any(|(_, session)| work.is_on(&session)))
        .map(|work| {
            let (who, when) = (title(&work.agent), ago(at - work.at));
            let what = say::named(work);
            format!("{} {who} {}, {when}: {what}", work.id, say::place(work))
        })
        .collect();
    lines.extend(together::at_file(&desk, &file, &checkout.branch()));
    if lines.is_empty() {
        lines.push(format!("nobody else is at {file}"));
    }
    done(lines.join("\n"))
}

/// One that is gone here may still be changed elsewhere.
fn is_a_file(checkout: &Checkout, name: &str) -> bool {
    checkout.folder.join(name).is_file() || git::is_tracked(&checkout.folder, name)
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
        here.extend(together::pulls(&desk, &Open::of(&desk), &ledger));
        here.extend(together::issues(&desk, &Issues::of(&desk), &ledger));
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
    group(&mut lines, "for later:", in_turn(kept(ledger).collect()));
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

fn in_turn(mut all: Vec<(u8, String)>) -> Vec<String> {
    all.sort_by_key(|(turn, _)| *turn);
    all.into_iter().map(|(_, line)| line).collect()
}

/// The latest first, each with its turn.
fn kept(ledger: &Ledger) -> impl Iterator<Item = (u8, String)> + '_ {
    ledger.work.iter().rev().filter_map(|work| {
        let (turn, why) = turn(work.priority, ledger.waiting_for(&work.id));
        Some((turn, format!("{}{why}", kept_as(work)?)))
    })
}

fn kept_as(work: &Work) -> Option<String> {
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
    let issue = match work.issue {
        0 => String::new(),
        number => format!(", {}", issues::name(number)),
    };
    Some(format!("{} {}{issue}{waits}{ready}", work.id, work.goal))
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
        theirs.add_issues(&desk, &Issues::of(&desk), &ledger, &place);
        let open = Open::of(&desk);
        theirs.add_pulls(&open, &place);
        heard(&desk, &ledger);
        later.extend(kept(&ledger).map(|(turn, line)| (turn, format!("{line}, in {place}"))));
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
                // Its pull request says the same, and how it stands.
                State::Yours if open.has_mine_from(&work.branch) => {}
                State::Yours if !files.is_empty() => yours.push(format!(
                    "{line} ({}, {}, {})",
                    title(&work.agent),
                    ago(at - work.at),
                    some_of(&files, FILES, 0)
                )),
                _ => {}
            }
        }
    }
    let mut lines = Vec::new();
    let is_any_asked = !theirs.asked.is_empty();
    let is_any_to_take = !theirs.issues.is_empty() || !theirs.free.is_empty();
    let is_any_theirs = is_any_asked
        || !theirs.to_review.is_empty()
        || !theirs.pulls.is_empty()
        || !theirs.answered.is_empty()
        || !theirs.stuck.is_empty();
    group(&mut lines, "asked of your person:", in_turn(theirs.asked));
    group(
        &mut lines,
        "pull requests that wait for your person's review:",
        theirs.to_review,
    );
    group(&mut lines, "your person's own pull requests:", theirs.pulls);
    group(&mut lines, "answers from teammates:", theirs.answered);
    group(
        &mut lines,
        "teammates who say your person holds them up:",
        theirs.stuck,
    );
    group(
        &mut lines,
        "your person's issues on GitHub:",
        in_turn(theirs.issues),
    );
    group(&mut lines, together::FREE, in_turn(theirs.free));
    if is_any_theirs {
        lines.push(together::RULES.to_string());
    }
    if is_any_asked {
        lines.push(together::HOW_TO_ANSWER.to_string());
    }
    if is_any_to_take {
        lines.push(together::HOW_TO_TAKE.to_string());
    }
    group(&mut lines, "answers:", answers);
    group(&mut lines, "blocked:", blocked);
    group(
        &mut lines,
        "the agent is finished for now, and the change is not in the main branch:",
        yours,
    );
    group(&mut lines, "for later:", in_turn(later));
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
            some.map(in_its_topic).collect()
        };
        let notes: Vec<String> = ledger
            .notes
            .iter()
            .filter(|note| at - note.at < WEEK)
            .map(|note| format!("  {}", noted(note, at)))
            .collect();
        let (mut finished, dropped) = (of(State::Done), of(State::Dropped));
        finished.extend(before_pelta(&desk, &ledger, &work, at - WEEK));
        let mut open: Vec<&Work> = ledger.work.iter().collect();
        open.retain(|work| work.is_under_way() && at - work.at < WEEK);
        open.sort_by_key(|work| std::cmp::Reverse(work.at));
        let open: Vec<String> = open.into_iter().map(in_its_topic).collect();
        if finished.len() + open.len() + dropped.len() + notes.len() == 0 {
            continue;
        }
        lines.push(format!("{}:", project(&desk, &ledger)));
        group(&mut lines, &format!("{} done", finished.len()), finished);
        let not_there = format!("{} not in the main branch yet", open.len());
        group(&mut lines, &not_there, open);
        group(&mut lines, &format!("{} dropped", dropped.len()), dropped);
        group(&mut lines, &format!("{} learned", notes.len()), notes);
    }
    if lines.is_empty() {
        lines.push("nothing was done in the last seven days".to_string());
    }
    done(lines.join("\n"))
}

/// What the person brought to the main branch before anything here was on record.
fn before_pelta(desk: &Desk, ledger: &Ledger, over: &[Work], since: i64) -> Vec<String> {
    let of_work = ledger.work.iter().chain(over).map(|work| work.began);
    let first = of_work.min().unwrap_or(i64::MAX);
    let Some(checkout) = issues::checkout_of(desk).filter(|_| first > since) else {
        return Vec::new();
    };
    let open = Open::of(desk);
    let (_, email) = git::signature(&checkout.folder);
    let landed = git::landed_since(&checkout.folder, since).into_iter();
    let mine = landed.filter(|one| {
        let is_mine = one.email.eq_ignore_ascii_case(&email);
        one.at < first && (is_mine || open.is_me(&one.email))
    });
    mine.map(|one| format!("  {}", one_line(&one.subject, GOAL)))
        .collect()
}

fn in_its_topic(work: &Work) -> String {
    match work.topic.as_str() {
        "" => format!("  {}", say::named(work)),
        topic => format!("  {topic}: {}", say::named(work)),
    }
}
