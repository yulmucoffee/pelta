//! Sharing one project: turned on and off by its person, and kept up to date in the background.

use super::agent;
use super::checkout::Checkout;
use super::courier::{readers, shown, sweep, Courier, Readers};
use super::mine::{self, Reader};
use super::records::{self, now, Others, Person, Project, Records, Session, Sharing};
use super::secrets::Secrets;
use super::state::{State, VERSION};
use super::text::one_line;
use super::{cannot, done, git, inbox, notes, status, Outcome};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Hooks start no more than one sync in this time while an agent works.
pub const EVERY: i64 = 60;
const LOOK_AGAIN: i64 = 24 * 60 * 60;
/// A later time alone goes up only this often.
const MINUTES: i64 = 5;
const GOAL: usize = 300;
const COMMITS: usize = 4;
const MOST_PEOPLE: usize = 50;
/// How many states that do not come one sync waits for.
const MOST_FAILED: usize = 4;
/// Longer than every exchange of one sync may take together.
const ONE_SYNC: Duration = Duration::from_secs(120);

pub const WHAT_THEY_SEE: &str = "They see your name, which agent works, on which branch, what the change is for, which files are changed and when, and what you ask of each other. They never see what you type, what the agent answers, or what is in the files.";
pub const ANYONE: &str = "--even-if-public";

pub fn command(cwd: &Path, args: &[&str]) -> Outcome {
    let Some(checkout) = Checkout::around(cwd) else {
        return cannot(
            "this folder is not in a git repository, so there is nobody to share it with",
            "cd into your project",
        );
    };
    let Some(records) = Records::of(&checkout) else {
        return cannot(
            "this computer names no home folder to keep Pelta's records in",
            "set PELTA_HOME to a folder that can be written",
        );
    };
    match args {
        [] => now_and_show(&records, &checkout),
        ["on"] => turn_on(&records, &checkout, false),
        ["on", flag] if *flag == ANYONE => turn_on(&records, &checkout, true),
        ["off"] => turn_off(&records, &checkout),
        ["notes"] => notes::add(&checkout),
        words => match Said::read(words) {
            Some(said) => say(&records, &checkout, &said),
            None => cannot(
                &format!("sync does not take `{}`", words.join(" ")),
                "pelta sync \"<what the change is for>\"",
            ),
        },
    }
}

/// What the agent says of its own work.
#[derive(Debug, PartialEq)]
pub struct Said {
    goal: String,
    blocked: Option<String>,
}

impl Said {
    /// `None` for arguments that say nothing of the work.
    pub fn read(args: &[&str]) -> Option<Said> {
        let at = args
            .iter()
            .position(|arg| *arg == "--blocked")
            .unwrap_or(args.len());
        let (goal, blocked) = args.split_at(at);
        let is_a_setting = matches!(goal, ["on" | "off" | "notes", ..]);
        let has_a_flag = goal
            .iter()
            .chain(blocked.iter().skip(1))
            .any(|word| word.starts_with("--"));
        if args.is_empty() || is_a_setting || has_a_flag || blocked.len() == 1 {
            return None;
        }
        Some(Said {
            goal: one_line(&goal.join(" "), GOAL),
            blocked: blocked.get(1..).map(|why| one_line(&why.join(" "), GOAL)),
        })
    }

    pub fn write(&self, session: &mut Session) {
        if !self.goal.is_empty() {
            session.goal = self.goal.clone();
            session.blocked.clear();
        }
        if let Some(why) = &self.blocked {
            session.blocked = why.clone();
        }
        session.at = now();
    }
}

/// The record of a session, begun now if this is the first that is heard of it here.
pub fn session<'a>(
    project: &'a mut Project,
    id: &str,
    agent: &str,
    checkout: &Checkout,
) -> &'a mut Session {
    project.is_at(&checkout.folder);
    let session = project
        .sessions
        .entry(id.to_string())
        .or_insert_with(|| Session {
            agent: agent.to_string(),
            began: now(),
            ..Session::default()
        });
    session.folder.clone_from(&checkout.folder);
    session.branch = checkout.branch();
    session
}

fn say(records: &Records, checkout: &Checkout, said: &Said) -> Outcome {
    let (agent, id) = match agent::running_this() {
        Some((agent, id)) => (agent.name(), id),
        // Any program can say what it works on. One without a session is known by its folder.
        None => ("", format!("in {}", checkout.folder.display())),
    };
    let wrote = records.change(|project| {
        said.write(session(project, &id, agent, checkout));
        project.is_shared()
    });
    let is_shared = match wrote {
        Ok(is_shared) => is_shared,
        // An agent's sandbox may keep its commands from writing here. Its hook wrote it already.
        Err(error) => {
            let project = records.project();
            let is_written = project
                .sessions
                .get(&id)
                .is_some_and(|session| said.goal.is_empty() || session.goal == said.goal);
            if !is_written {
                return cannot(&error, "run the same command outside the sandbox");
            }
            project.is_shared()
        }
    };
    if !is_shared {
        return done("noted on this computer. This project is not shared");
    }
    start(records);
    let secrets = Secrets::of(&checkout.folder);
    let words = [Some(&said.goal), said.blocked.as_ref()];
    let words: Vec<String> = words
        .into_iter()
        .flatten()
        .filter(|words| !words.is_empty())
        .map(|words| secrets.hide(words))
        .collect();
    done(format!("shared: {}", words.join(" / blocked: ")))
}

fn turn_on(records: &Records, checkout: &Checkout, even_if_public: bool) -> Outcome {
    let again = format!(
        "pelta sync on{}",
        if even_if_public {
            " --even-if-public"
        } else {
            ""
        }
    );
    if let Err(error) = records::make_folder(&records.at) {
        return cannot(&error, &again);
    }
    let Some(courier) = Courier::new(checkout, &records.at) else {
        return cannot(
            "this repository is on this computer only, so there is nobody to share it with",
            "push it to where the others can read it, then `pelta sync on`",
        );
    };
    if git::pushes_elsewhere(&checkout.folder, &courier.remote) {
        return cannot(
            "this repository is read from one place and pushed to another, so it is not clear who would see it",
            "tell your person",
        );
    }
    let place = shown(&courier.address);
    let readers = readers(&courier.address, &records.at);
    let ask = format!("tell your person, and only if they want that: `pelta sync on {ANYONE}`");
    match readers {
        Readers::Anyone if !even_if_public => {
            return cannot(
                &format!("{place} is public, so anyone could see what your person works on"),
                &ask,
            )
        }
        Readers::Unknown if !even_if_public => {
            return cannot(
                &format!("could not find out whether {place} is public. If it is, anyone could see what your person works on"),
                &ask,
            )
        }
        _ => {}
    }
    let id = match records::random(8) {
        Ok(id) => id,
        Err(error) => return cannot(&error, &again),
    };
    let kept = records.change(|project| {
        project.is_at(&checkout.folder);
        // What was noted while nobody else could see it was not written for them.
        for session in project.sessions.values_mut() {
            session.goal.clear();
            session.blocked.clear();
            session.reminded = false;
        }
        let before = project.sharing.take();
        project.sharing = Some(Sharing {
            id: before.map_or(id, |before| before.id),
            address: courier.address.clone(),
            // One that is private now and made public later is a question of its own.
            even_if_public: even_if_public && readers != Readers::Some,
            looked: now(),
            ..Sharing::default()
        });
    });
    if let Err(error) = kept {
        return cannot(&error, &again);
    }
    drop(courier);
    run(records);
    if let Some(trouble) = records.others().trouble {
        return Outcome {
            text: format!("on, but nothing went up to {place} yet: {trouble}\nnext: see that you can push to it, then `pelta sync`"),
            code: 1,
        };
    }
    let mut lines = vec![
        format!("on: everyone who can read {place} and turns this on sees what the others are doing here"),
        WHAT_THEY_SEE.to_string(),
        status::of_project(records, false),
    ];
    if !notes::exist(&checkout.folder) {
        lines.push("next: ask your person whether to add three lines about this to AGENTS.md and a file for shared notes, PELTA.md. If yes: `pelta sync notes`".to_string());
    }
    done(lines.join("\n"))
}

fn turn_off(records: &Records, checkout: &Checkout) -> Outcome {
    let ending = records.change(|project| {
        let sharing = project.sharing.as_mut()?;
        sharing.ending = true;
        Some(shown(&sharing.address))
    });
    match ending {
        Err(error) => cannot(&error, "pelta sync off"),
        Ok(None) => done(format!("{} is not shared", checkout.folder.display())),
        Ok(Some(place)) => {
            run(records);
            match records.project().sharing {
                None => done(format!(
                    "off: this project is on this computer only again, and what was shared was taken down from {place}. Others may have read it before"
                )),
                Some(_) => Outcome {
                    text: format!(
                        "off: nothing more is shared, but what was shared is still at {place}: {}\nnext: pelta sync off",
                        records.others().trouble.unwrap_or_default()
                    ),
                    code: 1,
                },
            }
        }
    }
}

fn now_and_show(records: &Records, checkout: &Checkout) -> Outcome {
    if !records.project().is_shared() {
        return done(format!(
            "{} is not shared\nnext: if your person wants everyone who works in it to see it: `pelta sync on`",
            checkout.folder.display()
        ));
    }
    run(records);
    done(status::of_project(records, false))
}

/// Starts a sync that this process does not wait for.
pub fn start(records: &Records) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut command = Command::new(exe);
    command
        .args(["background", &records.name()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    super::apart::on_its_own(&mut command);
    let _ = command.spawn();
}

/// Sends what is new here and reads what is new there. What went wrong is kept with the others' states.
pub fn run(records: &Records) {
    one_after_another(records, ONE_SYNC);
}

/// For a process nobody waits for. One runs and one waits: a third would only repeat what the
/// waiting one will do.
pub fn run_unless_one_waits(records: &Records) {
    one_after_another(records, Duration::ZERO);
}

fn one_after_another(records: &Records, patience: Duration) {
    let Ok(next) = records.alone("next", patience) else {
        return;
    };
    let Ok(_running) = records.alone("running", ONE_SYNC) else {
        return;
    };
    drop(next);
    sweep(&records.at);
    let at = now();
    let _ = records.change(|project| project.synced = at);
    let mut others = records.others();
    match exchange(records, &mut others, at) {
        Ok(()) => others.trouble = None,
        Err(trouble) => others.trouble = Some(trouble),
    }
    let _ = records.keep_others(&others);
}

fn exchange(records: &Records, others: &mut Others, at: i64) -> Result<(), String> {
    let project = records.project();
    let Some(sharing) = &project.sharing else {
        return Ok(());
    };
    let checkout = Checkout::around(&project.folder)
        .filter(|checkout| Records::of(checkout).is_some_and(|of| of.at == records.at))
        .ok_or("the project's folder is gone")?;
    let courier = Courier::new(&checkout, &records.at).ok_or("the repository has no remote")?;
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
    if sharing.ending {
        return end(records, &courier, &sharing.id, others);
    }
    if !sharing.even_if_public && at - sharing.looked > LOOK_AGAIN {
        let readers = readers(&courier.address, &records.at);
        if readers == Readers::Anyone {
            records.change(|project| {
                if let Some(sharing) = &mut project.sharing {
                    sharing.ending = true;
                }
            })?;
            return end(records, &courier, &sharing.id, others);
        }
        if readers == Readers::Some {
            keep(records, |sharing| sharing.looked = at)?;
        }
    }

    let there = courier.list()?;
    let sent = send(records, &courier, &checkout, there.get(&sharing.id), at);
    // Someone who may only read the repository still sees the others.
    read_the_others(&courier, &sharing.id, others, there, at)?;
    sent?;
    let is_over = records.change(|project| {
        let before = (project.asks.len(), project.answers.len());
        inbox::forget_old(project, others, at);
        before != (project.asks.len(), project.answers.len())
    })?;
    if is_over {
        let last = records
            .project()
            .sharing
            .and_then(|sharing| sharing.commits.last().cloned());
        send(records, &courier, &checkout, last.as_ref(), at)?;
    }
    Ok(())
}

/// Puts this person's state there if it says something new, or if what is there is not theirs.
fn send(
    records: &Records,
    courier: &Courier,
    checkout: &Checkout,
    there: Option<&String>,
    at: i64,
) -> Result<(), String> {
    let project = records.project();
    let Some(sharing) = project.sharing.as_ref().filter(|sharing| !sharing.ending) else {
        return Ok(());
    };
    let work = mine::work(&project, Reader::Others, at);
    let (name, _) = git::signature(&checkout.folder);
    let state = State {
        pelta: VERSION,
        name,
        work: work.into_iter().map(|(_, work)| work).collect(),
        asks: project.asks.clone(),
        answers: project.answers.clone(),
    }
    .tidy(at);
    let is_in_place = there.is_some() && there == sharing.commits.last();
    let says_nothing_new = sharing
        .sent
        .as_ref()
        .is_some_and(|sent| !state.says_more_than(sent, MINUTES));
    if is_in_place && says_nothing_new {
        return Ok(());
    }
    let is_changed_by_another = match there {
        Some(there) => !sharing.commits.is_empty() && !sharing.commits.contains(there),
        None => sharing.sent.is_some(),
    };
    let text = serde_json::to_vec_pretty(&state).map_err(|e| e.to_string())?;
    let commit = courier.write(&text)?;
    // Noted before it goes: a push that ran out of time may have arrived all the same.
    keep(records, |sharing| {
        let known = |one: &String| Some(one) == there;
        if let Some(older) = sharing.commits.iter().position(known) {
            sharing.commits.drain(..older);
        }
        sharing.commits.push(commit.clone());
        if sharing.commits.len() > COMMITS {
            // The first is the one last seen there, and it stays there while no push arrives.
            sharing.commits.remove(1);
        }
    })?;
    courier.send(&sharing.id, &commit)?;
    keep(records, |sharing| {
        sharing.sent = Some(state);
        if is_changed_by_another {
            sharing.restored = at;
        }
    })
}

fn keep(records: &Records, change: impl FnOnce(&mut Sharing)) -> Result<(), String> {
    records.change(|project| {
        if let Some(sharing) = project.sharing.as_mut().filter(|sharing| !sharing.ending) {
            change(sharing);
        }
    })
}

fn end(records: &Records, courier: &Courier, id: &str, others: &mut Others) -> Result<(), String> {
    *others = Others::default();
    courier.take_down(id)?;
    records.change(|project| project.sharing = None)
}

fn read_the_others(
    courier: &Courier,
    me: &str,
    others: &mut Others,
    mut there: BTreeMap<String, String>,
    at: i64,
) -> Result<(), String> {
    there.remove(me);
    others.people.retain(|id, _| there.contains_key(id));
    // Whoever is known stays, however many come after.
    let room = MOST_PEOPLE.saturating_sub(others.people.len());
    let new: Vec<String> = there
        .keys()
        .filter(|id| !others.people.contains_key(*id))
        .skip(room)
        .cloned()
        .collect();
    others.left_out = new.len();
    for id in new {
        there.remove(&id);
    }
    there.retain(|id, commit| {
        others
            .people
            .get(id)
            .is_none_or(|person| person.commit != *commit)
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
        let state = courier
            .open(&commit)
            .and_then(|text| State::read(&text, at))
            .unwrap_or_default();
        let before = others.people.remove(&id);
        let is_a_known_name = !state.name.is_empty()
            && others
                .people
                .values()
                .any(|one| one.state.name == state.name);
        let another_of_theirs = match before {
            Some(before) if before.state.name == state.name => before.another_of_theirs,
            _ => (is_a_known_name && !is_first_look).then_some(at),
        };
        let person = Person {
            commit,
            state,
            another_of_theirs,
        };
        others.people.insert(id, person);
    }
    others.read = at;
    Ok(())
}

/// For the question a person is asked before sharing is turned on.
pub fn at_stake(cwd: &Path, even_if_public: bool) -> String {
    let place = Checkout::around(cwd).and_then(|checkout| {
        let remote = git::remote(&checkout.folder)?;
        git::address(&checkout.folder, &remote)
    });
    let place = place.map_or("this repository".to_string(), |address| shown(&address));
    let who = match even_if_public {
        true => {
            format!("anyone at all, if {place} is public, and otherwise everyone who can read it")
        }
        false => format!("everyone who can read {place}"),
    };
    format!("Share what you are working on in this project with {who}? {WHAT_THEY_SEE} `pelta sync off` takes it back.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_agent_says_is_told_from_what_a_person_sets() {
        let said = |goal: &str, blocked: Option<&str>| {
            Some(Said {
                goal: goal.into(),
                blocked: blocked.map(str::to_string),
            })
        };
        assert_eq!(Said::read(&["Fix the login"]), said("Fix the login", None));
        assert_eq!(Said::read(&["Fix", "it"]), said("Fix it", None));
        assert_eq!(
            Said::read(&["Fix it", "--blocked", "no key"]),
            said("Fix it", Some("no key"))
        );
        assert_eq!(Said::read(&["--blocked", ""]), said("", Some("")));
        for other in [
            &[][..],
            &["on"],
            &["on", ANYONE],
            &["off"],
            &["notes"],
            &["--help"],
            &["Fix it", "--force"],
            &["Fix it", "--blocked"],
        ] {
            assert_eq!(Said::read(other), None, "{other:?}");
        }
    }
}
