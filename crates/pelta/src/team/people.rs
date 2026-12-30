//! The four commands a person has for their team, and the lines `pelta status` gives about it.

use super::github::{self, GitHub, Kept, Repository, Trouble};
use super::hub::{Address, Hub};
use super::invite::{self, Invite};
use super::keys::{team_of, unhex, Public};
use super::local::{self, Team};
use super::roster::{self, Last, MEMBERS};
use super::sync;
use super::{asks, inbox};
use crate::core::ask::Outcome;
use crate::core::hook::{Asked, Stake};
use crate::core::run;
use crate::core::store::{self, now};
use crate::core::text::is_a_name;
use rusqlite::Connection;

const DAY: i64 = 24 * 60 * 60;
const INVITE: &str = "pelta invite <name>";
const FIRST_INVITE: &str = "pelta invite <name> --hub <repository address> --me <your name>";
const WITH_GITHUB: &str = "pelta invite <name> --github <their GitHub name>";
const FIRST_WITH_GITHUB: &str = "pelta invite <name> --github <their GitHub name> --me <your name>";
const JOIN: &str = "pelta join <code> --hub <repository address>";
/// Installs Pelta, then runs the command it is given.
const INSTALL: &str = "https://raw.githubusercontent.com/yulmucoffee/pelta/main/install.sh";
const AGAIN: &str = "run the same command again";

fn done(text: String) -> Outcome {
    Outcome { text, code: 0 }
}

fn cannot(what: &str, next: &str) -> Outcome {
    Outcome {
        text: format!("error: {what}\nnext: {next}"),
        code: 2,
    }
}

/// What a yes to an invite or a join does on GitHub, named for the person who is asked.
pub fn stake(db: &Connection, asked: &Asked) -> Option<Stake> {
    let then = "agents can then send yours requests, and each one waits for your yes.";
    let why = match asked.args {
        ["invite", name, "--github", account, ..] | ["invite", name, _, _, "--github", account] => {
            let access = match local::team(db) {
                Some(team) => {
                    let repository = Address::read(&team.hub).as_ref().and_then(Repository::of)?;
                    format!("It lets the GitHub account `{account}` read and write `{repository}`, the private repository that keeps your team's records.")
                }
                None => format!("It first makes a private repository `{}` in your GitHub account for the team's records, unless you have one of that name already, and lets the GitHub account `{account}` read and write it.", github::REPOSITORY),
            };
            format!("This makes a line that lets one person into your team as `{name}`. {access} Their {then}")
        }
        ["join", _, "--hub", hub] => {
            let repository = Address::read(hub).as_ref().and_then(Repository::of)?;
            format!("This asks to join the team that sent you this line. It also accepts GitHub's invitation to that team's repository `{repository}`, if one waits for you: you can then read and write that repository. Its members' {then}")
        }
        _ => return None,
    };
    Some(Stake::Ask {
        why,
        shown: String::new(),
    })
}

/// `pelta invite <name>`: a line for one person to join with. The first one makes the team.
pub fn invite(db: &Connection, args: &[&str]) -> Outcome {
    let (name, hub, account, me) = match args {
        [name] => (*name, None, None, None),
        [name, "--hub", hub, "--me", me] | [name, "--me", me, "--hub", hub] => {
            (*name, Some(*hub), None, Some(*me))
        }
        [name, "--github", account] => (*name, None, Some(*account), None),
        [name, "--github", account, "--me", me] | [name, "--me", me, "--github", account] => {
            (*name, None, Some(*account), Some(*me))
        }
        _ => return cannot("an invite is for one name", INVITE),
    };
    let team = local::team(db);
    if team.as_ref().is_some_and(|team| !team.mine) {
        return cannot(
            "only the team's owner invites",
            "ask them to run `pelta invite <name>`",
        );
    }
    let github = match account.map(on_github) {
        Some(Err(outcome)) => return outcome,
        Some(Ok(github)) => Some(github),
        None => None,
    };
    let mut was_there = String::new();
    let team = match team {
        Some(team) => team,
        None => {
            let (me, shape) = match (&github, hub, me) {
                (Some(on), _, me) => (
                    me.map_or_else(|| on.me.to_ascii_lowercase(), str::to_string),
                    FIRST_WITH_GITHUB,
                ),
                (None, Some(_), Some(me)) => (me.to_string(), FIRST_INVITE),
                (None, ..) => {
                    return cannot(
                        "the first invite makes the team: it needs a private repository for the team's records",
                        &format!("{WITH_GITHUB}, or with a private repository you made: {FIRST_INVITE}"),
                    )
                }
            };
            let both = [me.as_str(), name].map(|name| free_name(db, None, name));
            if let [Err(taken), _] | [_, Err(taken)] = both {
                return cannot(&taken, shape);
            }
            if me == name {
                return cannot("you and the one you invite need two names", shape);
            }
            let hub = match github.as_ref().map(a_repository_of_mine) {
                Some(Ok((repository, kept))) => {
                    if kept == Kept::WasThere {
                        was_there = format!("\n{repository} was yours already and is used as it is: whoever could read or write it before still can.");
                    }
                    repository.address()
                }
                Some(Err(outcome)) => return outcome,
                None => hub.unwrap_or_default().to_string(),
            };
            match found(db, &hub, &me) {
                Ok(team) => team,
                Err(outcome) => return outcome,
            }
        }
    };
    if let Err(taken) = free_name(db, Some(&team), name) {
        return cannot(&taken, INVITE);
    }
    let Some((roster, _, _)) = team.roster(db) else {
        return cannot(
            "this computer holds no member list for its team",
            "pelta status",
        );
    };
    if roster.members().count() + team.invited(db).len() >= MEMBERS {
        return cannot(
            &format!("a team holds {MEMBERS} people, and that many are in or invited"),
            "pelta status",
        );
    }
    let Some(address) = Address::read(&team.hub) else {
        return cannot(
            "the team's repository address cannot be read",
            "pelta status",
        );
    };
    let access = match github.map(|on| share(&on.github, &address, on.account)) {
        Some(Err(outcome)) => return outcome,
        Some(Ok(shared)) => format!("\n{shared}{was_there}"),
        None => format!(" They need to read and write {address} too."),
    };
    let invite = match team.invite(db, name, address.mark(), roster.version, DAY) {
        Ok(invite) => invite,
        Err(error) => return cannot(&error, AGAIN),
    };
    sync::changed_here(db);
    if let Err(error) = sync::once(db) {
        return cannot(
            &format!(
                "the invite is made, but the team's repository does not show the team yet: {error}"
            ),
            "check that you may write to that repository, then run the same command again",
        );
    }
    done(format!(
        "{name} is invited.{access}\n\
         Whoever can read that repository sees how many are in the team and when they are active, never names or words.\n\
         next: send {name} this whole line in a private message. They paste it into a terminal, and it installs Pelta and joins. It lets one person in, once, within 24 hours:\n\n\
         curl -fsSL {INSTALL} | sh -s -- join {} --hub {address}",
        invite.code()
    ))
}

/// GitHub as this person's `gh` reaches it, and the account they want to let in.
struct OnGitHub<'a> {
    github: GitHub,
    me: String,
    account: &'a str,
}

fn on_github(account: &str) -> Result<OnGitHub<'_>, Outcome> {
    if !github::is_an_account(account) {
        return Err(cannot(
            &format!("`{account}` cannot be a name on GitHub"),
            WITH_GITHUB,
        ));
    }
    let github = GitHub::here().ok_or_else(|| {
        cannot(
            "`--github` works through `gh`, GitHub's own program, and it is not installed here",
            &format!("install it and run `gh auth login`; or make a private repository yourself, then: {FIRST_INVITE}"),
        )
    })?;
    let me = github
        .me()
        .map_err(|trouble| no_word_from_github(&trouble))?;
    if me.eq_ignore_ascii_case(account) {
        return Err(cannot(
            &format!("`{account}` is the account `gh` is signed in to here: your own"),
            WITH_GITHUB,
        ));
    }
    match github.knows(account) {
        Ok(true) => Ok(OnGitHub {
            github,
            me,
            account,
        }),
        Ok(false) => Err(cannot(
            &format!("GitHub has no person called `{account}`"),
            "check their GitHub name, then run the same command again",
        )),
        Err(trouble) => Err(no_word_from_github(&trouble)),
    }
}

fn no_word_from_github(trouble: &Trouble) -> Outcome {
    match trouble {
        Trouble::NotSignedIn => cannot(
            "`gh` is not signed in to GitHub on this computer",
            "run `gh auth login` in a terminal, then run the same command again",
        ),
        Trouble::Refused => cannot(
            "GitHub said no to this account",
            "run `gh auth status` in a terminal to see which account `gh` uses, then run the same command again",
        ),
        Trouble::NoAnswer => cannot("GitHub gave no answer", AGAIN),
    }
}

/// The private repository a first invite keeps the team in, and whether it had to be made.
fn a_repository_of_mine(on: &OnGitHub) -> Result<(Repository, Kept), Outcome> {
    let repository = Repository {
        owner: on.me.clone(),
        name: github::REPOSITORY.to_string(),
    };
    match on.github.keeps(&repository) {
        Ok(kept @ (Kept::Made | Kept::WasThere)) => Ok((repository, kept)),
        Ok(Kept::ForAnyoneToRead) => Err(cannot(
            &format!("anyone can read your repository {repository}, and a team's repository shows who is in it and when they are active"),
            "make it private on GitHub, then run the same command again",
        )),
        Ok(Kept::GivenAway) => Err(cannot(
            &format!("{repository} is a repository you gave to another account, and GitHub still answers for it under your name"),
            &format!("make an empty private repository yourself, then: {FIRST_INVITE}"),
        )),
        Err(Trouble::Refused) => Err(cannot(
            &format!("GitHub did not let `gh` make the private repository {repository}"),
            &format!("make an empty private repository yourself, then: {FIRST_INVITE}"),
        )),
        Err(trouble) => Err(no_word_from_github(&trouble)),
    }
}

/// Lets the account into the team's repository. Returns what the owner is told about it.
fn share(github: &GitHub, address: &Address, account: &str) -> Result<String, Outcome> {
    let Some(repository) = Repository::of(address) else {
        return Err(cannot(
            "this team's repository is not on GitHub",
            &format!("let them read and write {address} yourself, then: {INVITE}"),
        ));
    };
    match github.shares(&repository, account) {
        Ok(true) => Ok(format!(
            "GitHub has asked {account} into {repository}, the private repository that keeps this team's records. GitHub's mail about it needs no answer: the line below says yes when they have `gh`, and without it tells them where to."
        )),
        Ok(false) => Ok(format!(
            "{account} can already read and write {repository}, the private repository that keeps this team's records."
        )),
        Err(Trouble::Refused) => Err(cannot(
            &format!("GitHub did not let {account} into {repository}"),
            &format!("let them into that repository yourself, as its owner or an admin, then: {INVITE}"),
        )),
        Err(trouble) => Err(no_word_from_github(&trouble)),
    }
}

/// A name nothing else here goes by: no agent, no teammate, and written as names are.
fn free_name(db: &Connection, team: Option<&Team>, name: &str) -> Result<(), String> {
    if !is_a_name(name) {
        return Err(format!(
            "`{name}` cannot be a name: use lowercase letters, digits, `-` and `_`, starting with a letter"
        ));
    }
    if run::argv(db, name).is_some() {
        return Err(format!("`{name}` is the name of an agent on this computer"));
    }
    if !local::can_be_a_teammate(db, name) {
        return Err(format!("`{name}` is a word Pelta keeps for itself"));
    }
    let is_taken = team.is_some_and(|team| {
        team.members(db)
            .iter()
            .any(|member| member.name.as_deref() == Some(name))
    });
    if is_taken {
        return Err(format!("`{name}` is already in the team"));
    }
    Ok(())
}

fn found(db: &Connection, hub: &str, me: &str) -> Result<Team, Outcome> {
    let again = "run the same command again";
    let context = store::random(16)
        .ok()
        .and_then(|context| unhex(&context))
        .ok_or_else(|| cannot("the operating system gave no random numbers", again))?;
    let keys = local::keys(&context).map_err(|error| cannot(&error, again))?;
    let mine = keys.public();
    let id = team_of(&mine.sign);
    let (_, hub) = either_way(&id, hub, &|| {
        "check the address, and that git on this computer is signed in to it".to_string()
    })?;
    let team =
        local::start(db, &context, &id, &hub, None).map_err(|error| cannot(&error, again))?;
    let made = team
        .key_of(db, &keys, 1)
        .ok_or_else(|| "the team's key could not be made".to_string())
        .and_then(|key| roster::write(&keys, 1, 1, &key, &[mine]))
        .and_then(|record| {
            let (roster, _) = roster::read(&id, Last::AtLeast(1), &record)
                .map_err(|_| "the member list does not read back".to_string())?;
            team.keep_roster(db, &roster, &record);
            team.add(db, &mine.sign, Some(me), 1);
            Ok(())
        });
    match made {
        Ok(()) => Ok(team),
        Err(error) => {
            team.forget(db);
            Err(cannot(&error, again))
        }
    }
}

/// The same, trying the repository's other address when the one given does not answer: people
/// sign git in to a host by https or by ssh, and a line they were sent names only one.
fn either_way(
    id: &[u8; 16],
    hub: &str,
    to_reach_it: &dyn Fn() -> String,
) -> Result<(Hub, String), Outcome> {
    let refused = match reachable_and_private(id, hub, to_reach_it) {
        Ok(place) => return Ok((place, hub.to_string())),
        Err(refused) => refused,
    };
    let other = Address::read(hub)
        .and_then(|address| address.the_other_way())
        .map(|other| other.to_string());
    match other.map(|other| (reachable_and_private(id, &other, to_reach_it), other)) {
        Some((Ok(place), other)) => Ok((place, other)),
        _ => Err(refused),
    }
}

/// The repository's git folder here, once the repository is known to answer this person and
/// nobody else.
fn reachable_and_private(
    id: &[u8; 16],
    hub: &str,
    to_reach_it: &dyn Fn() -> String,
) -> Result<Hub, Outcome> {
    let address = Address::read(hub).ok_or_else(|| {
        cannot(
            &format!("`{hub}` is not a repository address Pelta can use"),
            "give its https address, like https://github.com/<you>/<repository>",
        )
    })?;
    let home = store::home().ok_or_else(|| {
        cannot(
            "this computer names no home folder to keep Pelta's file in",
            "set PELTA_HOME to a folder that can be written",
        )
    })?;
    let place = Hub::open(&home, id, address.clone())
        .map_err(|error| cannot(&error, "run the same command again"))?;
    let refused = match place.can_anyone_read_it() {
        Some(true) => Some(cannot(
            &format!("anyone can read {address}, and a team's repository shows who is in it and when they are active"),
            "make that repository private, or use a private one, then run the same command again",
        )),
        None => Some(cannot(
            &format!("Pelta cannot tell whether {address} is private"),
            "give the repository's https address",
        )),
        Some(false) => place.places(&[]).err().map(|error| {
            cannot(
                &error,
                &format!("{}, then run the same command again (what git itself says is for a person to read, in a terminal: git ls-remote {address})", to_reach_it()),
            )
        }),
    };
    match refused {
        Some(outcome) => {
            place.forget();
            Err(outcome)
        }
        None => Ok(place),
    }
}

/// `pelta join <code> --hub <address>`: asks the owner's Pelta to let this computer in.
pub fn join(db: &Connection, args: &[&str]) -> Outcome {
    let [code, "--hub", hub] = args else {
        return cannot("join takes the whole line you were sent", JOIN);
    };
    if let Some(team) = local::team(db) {
        if !team.mine && Invite::read(code).is_some_and(|invite| invite.team == team.id) {
            return done(
                "this computer has used that line already\nnext: pelta status".to_string(),
            );
        }
        return cannot(
            "this computer is already in a team",
            "pelta leave, then run the same command again",
        );
    }
    let whole_line = "paste the whole line you were sent";
    let Some(invite) = Invite::read(code) else {
        return cannot("that is not an invite", whole_line);
    };
    if Address::read(hub).is_some_and(|address| address.mark() != invite.hub) {
        return cannot(
            &format!("this invite is for another repository than {hub}"),
            whole_line,
        );
    }
    if i64::from(invite.until) < now() {
        return cannot("this invite has ended", "ask for a new one");
    }
    let accepted = Address::read(hub)
        .as_ref()
        .and_then(Repository::of)
        .filter(|repository| GitHub::here().is_some_and(|github| github.accepts(repository)));
    let outcome = join_with(db, code, &invite, hub);
    match accepted {
        Some(repository) => saying_what_was_accepted(outcome, &repository),
        None => outcome,
    }
}

/// A yes to GitHub's invitation stands whether or not the team then lets this computer in, so
/// its person is told either way, and told how to take it back.
fn saying_what_was_accepted(outcome: Outcome, repository: &Repository) -> Outcome {
    let (said, next) = outcome
        .text
        .rsplit_once("\nnext: ")
        .unwrap_or((&outcome.text, "pelta status"));
    let text = if outcome.code == 0 {
        format!("{said}\nGitHub's invitation to {repository} is accepted for you.\nnext: {next}")
    } else {
        format!("{said}\nGitHub's invitation to {repository} is accepted for you all the same: you can read and write that repository now.\nnext: {next}; and if {repository} is not a repository you know, leave it at https://github.com/settings/repositories")
    };
    Outcome { text, ..outcome }
}

/// The one thing that most likely keeps an invited person out of the team's repository.
fn to_be_let_in(hub: &str) -> String {
    let Some(repository) = Address::read(hub).as_ref().and_then(Repository::of) else {
        return "accept the invitation to that repository".to_string();
    };
    let Some(github) = GitHub::here() else {
        return format!("accept the invitation at https://github.com/{repository}/invitations, signed in there as the account that was invited (if you have, install `gh` from https://cli.github.com and run `gh auth login`)");
    };
    match github.me() {
        Err(_) => "run `gh auth login`".to_string(),
        Ok(_) if github.shows(&repository) => "run `gh auth setup-git`".to_string(),
        Ok(me) => format!("`gh` is signed in to GitHub as {me}, which is not in {repository}: run `gh auth login` with the account that was invited"),
    }
}

fn join_with(db: &Connection, code: &str, invite: &Invite, hub: &str) -> Outcome {
    let (place, reached) = match either_way(&invite.team, hub, &|| to_be_let_in(hub)) {
        Ok(reached) => reached,
        Err(outcome) => return outcome,
    };
    let hub = reached.as_str();
    let found = place.places(&[]).and_then(|places| {
        place.fetch(&places)?;
        Ok(places.iter().find_map(|its| {
            let (_, record) = place
                .read(its)
                .into_iter()
                .find(|(kind, _)| *kind == "roster")?;
            let last = Last::AtLeast(u64::from(invite.version));
            let (roster, _) = roster::read(&invite.team, last, &record).ok()?;
            (roster.owner == its.member).then_some((roster, record))
        }))
    });
    let (roster, roster_record) = match found {
        Ok(Some(found)) => found,
        Ok(None) => {
            place.forget();
            return cannot(
                &format!("no team at {hub} answers this invite"),
                "ask for a new invite line",
            );
        }
        Err(error) => {
            place.forget();
            return cannot(&error, "run the same command again");
        }
    };
    let again = "run the same command again";
    let Some(context) = store::random(16).ok().and_then(|context| unhex(&context)) else {
        return cannot("the operating system gave no random numbers", again);
    };
    let asked = local::keys(&context).and_then(|keys| {
        let record = invite::join(&keys, invite)?;
        let team = local::start(db, &context, &invite.team, hub, Some(code))?;
        team.keep_roster(db, &roster, &roster_record);
        team.ask(db, &record);
        Ok(keys.public())
    });
    let mine = match asked {
        Ok(mine) => mine,
        Err(error) => return cannot(&error, again),
    };
    let word = invite::check_word(&roster.owner, &mine);
    if let Err(error) = sync::once(db) {
        return cannot(
            &error,
            "check that you may write to that repository; Pelta tries again on its own",
        );
    }
    done(format!(
        "asked to join. Check word: {word}\n\
         The team's owner is shown the same word when their Pelta lets you in. That happens on its own, while they work.\n\
         next: pelta status"
    ))
}

/// `pelta remove <name>`: takes a teammate off the team and gives the team a new key.
pub fn remove(db: &Connection, args: &[&str]) -> Outcome {
    let [name] = args else {
        return cannot("remove takes one teammate's name", "pelta remove <name>");
    };
    let Some(team) = local::team(db).filter(|team| team.mine) else {
        return cannot("only a team's owner removes a member", "pelta status");
    };
    let again = "run the same command again";
    let keys = match team.keys() {
        Ok(keys) => keys,
        Err(error) => return cannot(&error, again),
    };
    let me = keys.public().sign;
    let members = team.members(db);
    let Some(gone) = members
        .iter()
        .find(|member| member.name.as_deref() == Some(name) && member.sign != me)
    else {
        return if team.forget_invites(db, name) {
            done(format!(
                "the invite for {name} is withdrawn\nnext: pelta status"
            ))
        } else {
            cannot(&format!("no teammate named `{name}`"), "pelta status")
        };
    };
    let Some((roster, _, _)) = team.roster(db) else {
        return cannot(
            "this computer holds no member list for its team",
            "pelta status",
        );
    };
    let staying: Vec<Public> = roster
        .members()
        .filter(|member| member.sign != gone.sign)
        .copied()
        .collect();
    if let Err(error) = sync::next_roster(db, &team, &keys, &roster, &staying, true) {
        return cannot(&error, again);
    }
    team.drop_member(db, &gone.sign);
    team.forget_invites(db, name);
    if let Ok(hub) = sync::hub_of(&team) {
        let _ = hub.clear(&gone.sign);
    }
    sync::changed_here(db);
    let hub = &team.hub;
    match sync::once(db) {
        Ok(()) => done(format!(
            "removed {name}. What the team says from now on is closed to them.\n\
             If they can still write to {hub}, take them out of that repository now: until then they can show a teammate the old member list.\n\
             next: pelta status"
        )),
        Err(error) => cannot(
            &format!("{name} is removed here, but the team has not been told: {error}"),
            "pelta sync, when the repository can be reached",
        ),
    }
}

/// `pelta leave`: takes this computer out of its team.
pub fn leave(db: &Connection, args: &[&str]) -> Outcome {
    if !args.is_empty() {
        return cannot("leave takes nothing after it", "pelta leave");
    }
    let Some(team) = local::team(db) else {
        return cannot("this computer is in no team", "pelta status");
    };
    let keys = team.keys().ok();
    let me = keys.as_ref().map(|keys| keys.public().sign);
    let members = team.members(db);
    if team.mine && members.iter().any(|member| Some(member.sign) != me) {
        return cannot(
            "you own this team and others are in it",
            "pelta remove <name> for each of them, then pelta leave",
        );
    }
    let is_a_member =
        !team.mine && team.code.is_none() && team.trouble.as_deref() != Some(sync::REMOVED);
    let hub = sync::hub_of(&team);
    let told = match (&hub, &keys, team.roster(db)) {
        (Ok(hub), Some(keys), Some((roster, _, _))) if is_a_member => {
            let record = invite::leave(keys, &team.id, roster.version);
            hub.object_for(&[("leave", &record)])
                .and_then(|at| hub.put(&keys.public().sign, &at))
        }
        (Ok(hub), Some(keys), _) => hub.clear(&keys.public().sign),
        _ => Err("this computer's keys for it are gone".to_string()),
    };
    let name = members
        .iter()
        .find(|member| Some(member.sign) == me)
        .and_then(|member| member.name.clone())
        .unwrap_or_else(|| "<your name>".to_string());
    if let Ok(hub) = hub {
        hub.forget();
    }
    asks::give_up(db, None);
    team.forget(db);
    // Leaving never waits on the repository: whoever lost their way into it could not leave at all.
    let untold = match told {
        Ok(()) => String::new(),
        Err(error) if is_a_member => format!(
            "The team could not be told ({error}). It counts you in until its owner runs `pelta remove {name}`.\n"
        ),
        Err(error) => {
            format!("What this computer left there could not be taken away ({error}).\n")
        }
    };
    done(format!(
        "this computer has left the team\n{untold}next: pelta status"
    ))
}

/// What `pelta status` says about the team. Nothing on a computer that is in none.
fn status(db: &Connection) -> Vec<String> {
    let Some(team) = local::team(db) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    let me = team.keys().ok().map(|keys| keys.public());
    let roster = team.roster(db).map(|(roster, _, _)| roster);
    let members = team.members(db);
    if let Some(trouble) = &team.trouble {
        lines.push(format!("team: {trouble}"));
    } else if team
        .code
        .as_deref()
        .and_then(Invite::read)
        .is_some_and(|invite| i64::from(invite.until) < now())
    {
        lines.push(
            "team: its owner's Pelta did not let this computer in before the invite ended (then: pelta leave, and ask for a new invite)"
                .to_string(),
        );
    } else if let (Some(code), Some(roster), Some(me)) = (&team.code, &roster, &me) {
        let word = invite::check_word(&roster.owner, me);
        let changed_without_me =
            Invite::read(code).is_some_and(|invite| roster.version > u64::from(invite.version));
        lines.push(if changed_without_me {
            format!("team: asked to join (check word {word}). The member list has changed since, without this computer: if its owner sees you as joined, another computer used your line, so tell them")
        } else {
            format!("team: asked to join, waiting for its owner's Pelta (check word {word})")
        });
    } else {
        let names: Vec<String> = members
            .iter()
            .map(|member| {
                let name = member.name.as_deref().unwrap_or("(not named yet)");
                if me.is_some_and(|me| me.sign == member.sign) {
                    format!("{name} (you)")
                } else {
                    name.to_string()
                }
            })
            .collect();
        lines.push(format!("team: {}", names.join(", ")));
    }
    if let (true, Some(roster)) = (team.mine, &roster) {
        for name in team.used_twice(db) {
            lines.push(format!(
                "team: the line for {name} was used from two computers and only one was let in. Compare check words with {name}; if theirs differs: pelta remove {name}, then invite again"
            ));
        }
        for member in members.iter().filter(|member| now() - member.since < DAY) {
            let keys = roster.members().find(|keys| keys.sign == member.sign);
            if let (Some(name), Some(keys)) = (&member.name, keys) {
                if me.is_some_and(|me| me.sign != member.sign) {
                    lines.push(format!(
                        "joined today: {name} (check word {}; if theirs differs: pelta remove {name})",
                        invite::check_word(&roster.owner, keys)
                    ));
                }
            }
        }
        for (name, until) in team.invited(db) {
            let hours = (until - now() + 3599) / 3600;
            lines.push(format!("invited: {name} ({hours} h left)"));
        }
    }
    lines.extend(inbox::status(db, &team));
    if let Some((ago, said)) = sync::out_of_reach(db).filter(|(ago, _)| *ago > 5 * 60) {
        lines.push(format!(
            "team: its repository was last reached {} min ago ({said})",
            ago / 60
        ));
    }
    lines
}

/// With the team's lines after whatever else `pelta status` says.
pub fn with_status(db: &Connection, mut outcome: Outcome) -> Outcome {
    for line in status(db) {
        if !outcome.text.is_empty() {
            outcome.text.push('\n');
        }
        outcome.text.push_str(&line);
    }
    outcome
}

/// True for a name a teammate goes by, which no agent here may take.
pub fn is_a_teammate(db: &Connection, name: &str) -> bool {
    local::team(db).is_some_and(|team| {
        team.members(db)
            .iter()
            .any(|member| member.name.as_deref() == Some(name))
            || team.invited(db).iter().any(|(invited, _)| invited == name)
    })
}
