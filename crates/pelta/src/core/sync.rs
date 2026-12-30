//! Sharing one project: turned on and off by its person, and kept up to date in the background.

use super::agent;
use super::checkout::Checkout;
use super::courier::{readers, shown, Courier, Readers};
use super::mine::{self, Reader};
use super::records::{self, now, Others, Person, Project, Records, Session, Sharing};
use super::state::{State, VERSION};
use super::text::{one_line, without_secrets};
use super::{cannot, done, git, inbox, notes, status, Outcome};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Hooks start no more than one sync in this time while an agent works.
pub const EVERY: i64 = 60;
const LOOK_AGAIN: i64 = 24 * 60 * 60;
/// A later time alone goes up only this often.
const MINUTES: i64 = 5;
const GOAL: usize = 300;
/// Longer than every exchange of one sync may take together.
const ONE_SYNC: Duration = Duration::from_secs(120);

pub const WHAT_THEY_SEE: &str = "They see your name, which agent works, on which branch, what the change is for, which files are changed and when, and what you ask of each other. They never see what you type, what the agent answers, or what is in the files.";
const ANYONE: &str = "--even-if-public";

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
    let words = [Some(&said.goal), said.blocked.as_ref()];
    let words: Vec<String> = words
        .into_iter()
        .flatten()
        .filter(|words| !words.is_empty())
        .map(|words| without_secrets(words))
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
    let place = shown(&courier.address);
    if !even_if_public {
        let ask = format!("tell your person, and only if they want that: `pelta sync on {ANYONE}`");
        match readers(&courier.address, &records.at) {
            Readers::Some => {}
            Readers::Anyone => {
                return cannot(
                    &format!("{place} is public, so anyone could see what your person works on"),
                    &ask,
                )
            }
            Readers::Unknown => {
                return cannot(
                    &format!("could not find out whether {place} is public. If it is, anyone could see what your person works on"),
                    &ask,
                )
            }
        }
    }
    let id = match records::random(8) {
        Ok(id) => id,
        Err(error) => return cannot(&error, &again),
    };
    let kept = records.change(|project| {
        project.is_at(&checkout.folder);
        let before = project.sharing.take();
        project.sharing = Some(Sharing {
            id: before.map_or(id, |before| before.id),
            address: courier.address.clone(),
            even_if_public,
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
                    "off: this project is on this computer only again, and what was shared is gone from {place}. Others may have read it before"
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

    // Read first: someone who may only read the repository still sees the others.
    read_the_others(&courier, &sharing.id, others, at)?;
    let project = records.change(|project| {
        inbox::forget_old(project, others, at);
        project.clone()
    })?;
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
    let is_new = sharing
        .sent
        .as_ref()
        .is_none_or(|sent| state.says_more_than(sent, MINUTES));
    if is_new {
        let text = serde_json::to_vec_pretty(&state).map_err(|e| e.to_string())?;
        courier.send(&sharing.id, &text)?;
        keep(records, |sharing| sharing.sent = Some(state))?;
    }
    Ok(())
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
    at: i64,
) -> Result<(), String> {
    let mut there = courier.list()?;
    there.remove(me);
    others.people.retain(|id, _| there.contains_key(id));
    there.retain(|id, commit| {
        others
            .people
            .get(id)
            .is_none_or(|person| person.commit != *commit)
    });
    if there.is_empty() {
        others.read = at;
        return Ok(());
    }
    courier.fetch(there.keys())?;
    for (id, commit) in there {
        // One that cannot be read is remembered as empty, so that it is not fetched each time.
        let state = courier
            .open(&commit)
            .and_then(|text| State::read(&text, at))
            .unwrap_or_default();
        others.people.insert(id, Person { commit, state });
    }
    others.read = at;
    Ok(())
}

/// For the question a person is asked before sharing is turned on.
pub fn at_stake(cwd: &Path) -> String {
    let place = Checkout::around(cwd).and_then(|checkout| {
        let remote = git::remote(&checkout.folder)?;
        git::address(&checkout.folder, &remote)
    });
    let place = place.map_or("this repository".to_string(), |address| shown(&address));
    format!("Share what you are working on in this project with everyone who can read {place}? {WHAT_THEY_SEE} `pelta sync off` takes it back.")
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
