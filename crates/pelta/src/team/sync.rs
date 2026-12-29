//! Bringing this computer and the team's repository into step. One pass reads what the others
//! published, takes up what holds, and publishes this computer's own records if the repository
//! does not show them. Nothing is trusted for having been there, and nothing read there is acted
//! on beyond what its signature and its numbers allow.

use super::hub::{Address, Hub, Place};
use super::invite;
use super::keys::{hex, Key, Keys, Public};
use super::local::{self, Said, Team};
use super::record;
use super::roster::{self, Last, Roster, Seen, Standing, MEMBERS};
use super::state::{self, Id, Item, State, ITEMS};
use super::{asks, inbox};
use crate::core::run::on_its_own;
use crate::core::store::{self, now};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::process::{Command, Stdio};
use std::time::Duration;

const DAY: i64 = 24 * 60 * 60;
/// How long the loop rests between passes, and how long after the last session it goes on.
const REST: u64 = 30;
const IDLE: i64 = 10 * 60;
/// A session that began a turn and never said it ended is taken to have ended by then.
const LONGEST_TURN: i64 = 2 * 60 * 60;
/// A loop or a pass that has not been heard from for this long is taken to be gone.
const GONE: i64 = 150;
/// How much of what teammates are told fits in one state, in sealed bytes. The newest goes first.
const SEALED: usize = 96 * 1024;

pub const OPEN_TO_ANYONE: &str =
    "its repository can now be read by anyone, so nothing is sent or taken (make it private, then: pelta sync)";
pub const REMOVED: &str = "you are no longer in it (then: pelta leave)";
const SPLIT: &str =
    "two different member lists carry one version, so nothing is taken from it (its owner removes whoever did it and invites again)";

/// One pass, if this computer is in a team.
pub fn once(db: &Connection) -> Result<(), String> {
    let Some(team) = local::team(db) else {
        return Ok(());
    };
    if !claim(db, "busy", 10) {
        return Ok(());
    }
    let passed = pass(db, &team);
    let said = passed.as_ref().err().map(String::as_str);
    let _ = db.execute(
        "UPDATE teams SET busy = 0, unreachable = ?1, reached = CASE WHEN ?1 IS NULL THEN ?2 ELSE reached END",
        (said, now()),
    );
    look_after(db, &team);
    passed
}

/// What time alone changes, whether or not the repository showed anything new.
fn look_after(db: &Connection, team: &Team) {
    let (Ok(keys), Some((roster, _, _))) = (team.keys(), team.roster(db)) else {
        return;
    };
    asks::give_up(db, Some(&roster));
    if inbox::tidy(db, team, &keys, &roster) {
        changed_here(db);
    }
    inbox::start_queued(db);
}

/// Passes for as long as somebody is working here, then ends. Only one runs at a time.
pub fn stay() {
    let Ok(db) = store::open() else {
        return;
    };
    if !claim(&db, "alive", 0) {
        return;
    }
    while local::team(&db).is_some() && somebody_is_working(&db) {
        let _ = once(&db);
        for _ in 0..REST / 10 {
            std::thread::sleep(Duration::from_secs(10));
            let _ = db.execute("UPDATE teams SET alive = ?1", [now()]);
        }
    }
    let _ = db.execute("UPDATE teams SET alive = 0", []);
}

/// For hooks: sees to it that the loop runs on a computer that is in a team. Costs one look at
/// an empty table anywhere else.
pub fn keep_going(db: &Connection) {
    let is_gone = db
        .query_row(
            "SELECT 1 FROM teams WHERE alive < ?1",
            [now() - GONE],
            |_| Ok(()),
        )
        .is_ok();
    if !is_gone {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut command = Command::new(exe);
    if let Some(home) = store::home() {
        command.current_dir(home);
    }
    command
        .args(["sync", "--stay"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    on_its_own(&mut command);
    let _ = command.spawn();
}

/// What a command changed here has to go out even if nothing changed in the repository.
pub fn changed_here(db: &Connection) {
    let _ = db.execute("UPDATE teams SET listing = NULL", []);
}

fn claim(db: &Connection, what: &str, waits: u32) -> bool {
    for _ in 0..=waits {
        let claimed = db.execute(
            &format!("UPDATE teams SET {what} = ?1 WHERE {what} < ?2"),
            (now(), now() - GONE),
        );
        if claimed.is_ok_and(|rows| rows > 0) {
            return true;
        }
        if waits > 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    false
}

fn somebody_is_working(db: &Connection) -> bool {
    db.query_row(
        "SELECT 1 FROM sessions WHERE seen >= ?1 OR (state = 'working' AND seen >= ?2) LIMIT 1",
        [now() - IDLE, now() - LONGEST_TURN],
        |_| Ok(()),
    )
    .is_ok()
}

/// How long ago the repository was last reached, and what it said if it could not be since.
pub fn out_of_reach(db: &Connection) -> Option<(i64, String)> {
    db.query_row(
        "SELECT reached, unreachable FROM teams WHERE unreachable IS NOT NULL",
        [],
        |row| Ok((now() - row.get::<_, i64>(0)?, row.get(1)?)),
    )
    .ok()
}

pub fn hub_of(team: &Team) -> Result<Hub, String> {
    let home = store::home().ok_or("this computer names no home folder to keep Pelta's file in")?;
    let address = Address::read(&team.hub)
        .ok_or_else(|| format!("`{}` is not a repository address", team.hub))?;
    Hub::open(&home, &team.id, address)
}

fn pass(db: &Connection, team: &Team) -> Result<(), String> {
    if team.trouble.as_deref() == Some(REMOVED) {
        return Ok(());
    }
    let hub = hub_of(team)?;
    let checked: i64 = db
        .query_row("SELECT checked FROM teams", [], |row| row.get(0))
        .unwrap_or(0);
    let is_due = now() - checked >= DAY;
    // A repository that anyone can read shows them who is in the team and when they are active.
    if is_due && hub.can_anyone_read_it() == Some(true) {
        team.set_trouble(db, Some(OPEN_TO_ANYONE));
        return Ok(());
    }
    if team.trouble.as_deref() == Some(OPEN_TO_ANYONE) {
        changed_here(db);
    }
    let keys = team.keys()?;
    let me = keys.public();
    let mut known: Vec<Key> = team
        .roster(db)
        .map(|(roster, _, _)| roster.members().map(|member| member.sign).collect())
        .unwrap_or_default();
    if !known.contains(&me.sign) {
        known.push(me.sign);
    }
    let places = if team.mine {
        hub.places(&known)?
    } else {
        hub.places_of(&known)?
    };
    if is_due {
        // Only now is it known that the repository answered at all, and not to everyone.
        let _ = db.execute("UPDATE teams SET checked = ?1", [now()]);
    }
    let last: Option<String> = db
        .query_row("SELECT listing FROM teams", [], |row| row.get(0))
        .unwrap_or(None);
    if last.as_deref() == Some(listing(&places).as_str()) {
        return Ok(());
    }
    hub.fetch(&places)?;
    let held: Vec<(Key, &str, Vec<u8>)> = places
        .iter()
        .flat_map(|place| {
            hub.read(place)
                .into_iter()
                .map(|(kind, record)| (place.member, kind, record))
        })
        .collect();
    let of = |kind: &'static str| {
        held.iter()
            .filter(move |(_, its, _)| *its == kind)
            .map(|(member, _, record)| (member, record.as_slice()))
    };

    let mut trouble = None;
    if team.mine {
        owner_takes_up(db, team, &keys, &hub, of("join"), of("leave"))?;
    } else {
        trouble = member_takes_up(db, team, of("roster"));
    }
    let Some((roster, seen, roster_record)) = team.roster(db) else {
        return Err("this computer holds no member list for its team".to_string());
    };
    let is_in = roster.has(&me.sign);
    if !team.mine {
        if is_in && team.code.is_some() {
            team.arrived(db);
        } else if !is_in && team.code.is_none() {
            team.set_trouble(db, Some(REMOVED));
            return Ok(());
        }
        follow(db, team, &roster);
    }

    if is_in {
        let (said, asked) = hear(db, team, &keys, &roster, &seen, of("state"));
        trouble = trouble.or(said);
        // Only now does every member have the name the owner gave them.
        for (from, items) in &asked {
            asks::hear(db, team, &keys, &roster, from, items);
            inbox::hear(db, team, &keys, &roster, from, items);
        }
    }
    team.set_trouble(db, trouble.as_deref());

    let mine = match local::team(db).and_then(|team| team.said(db)) {
        Some(asked) if !is_in => vec![("join", asked.record)],
        _ if !is_in => Vec::new(),
        said => {
            let state = what_i_say(db, team, &me, &roster, seen);
            let mut mine = vec![("state", say(db, team, &keys, &roster, said, &state)?)];
            if team.mine {
                mine.insert(0, ("roster", roster_record));
            }
            mine
        }
    };
    let mut places = places;
    if !mine.is_empty() {
        let records: Vec<(&str, &[u8])> = mine
            .iter()
            .map(|(kind, record)| (*kind, record.as_slice()))
            .collect();
        let at = hub.object_for(&records)?;
        if !places.contains(&Place {
            member: me.sign,
            at: at.clone(),
        }) {
            hub.put(&me.sign, &at)?;
        }
        places.retain(|place| place.member != me.sign);
        places.push(Place {
            member: me.sign,
            at,
        });
    }
    let _ = db.execute("UPDATE teams SET listing = ?1", [listing(&places)]);
    Ok(())
}

fn listing(places: &[Place]) -> String {
    let mut lines: Vec<String> = places
        .iter()
        .map(|place| format!("{} {}\n", hex(&place.member), place.at))
        .collect();
    lines.sort();
    hex(&Sha256::digest(lines.concat()))
}

/// A member takes the roster in the owner's place if it is the team's and no older than the one
/// held.
fn member_takes_up<'a>(
    db: &Connection,
    team: &Team,
    rosters: impl Iterator<Item = (&'a Key, &'a [u8])>,
) -> Option<String> {
    let mut trouble = None;
    for (place, record) in rosters {
        let last = match team.roster(db) {
            Some((_, seen, _)) => Last::Seen(seen),
            None => Last::AtLeast(0),
        };
        match roster::read(&team.id, last, record) {
            Ok((roster, _)) if roster.owner == *place => team.keep_roster(db, &roster, record),
            Ok(_) => {}
            Err(roster::Bad::TwoAtOneVersion) => trouble = Some(SPLIT.to_string()),
            Err(_) => {}
        }
    }
    trouble
}

/// The members table follows the roster. Names come later, from the owner's state.
fn follow(db: &Connection, team: &Team, roster: &Roster) {
    let known = team.members(db);
    for member in roster.members() {
        team.add(db, &member.sign, None, roster.version);
    }
    for member in known.iter().filter(|member| !roster.has(&member.sign)) {
        team.drop_member(db, &member.sign);
    }
}

/// The owner lets in whoever answers an open invite with keys of their own, and lets go of
/// whoever asked to leave.
fn owner_takes_up<'a>(
    db: &Connection,
    team: &Team,
    keys: &Keys,
    hub: &Hub,
    joins: impl Iterator<Item = (&'a Key, &'a [u8])>,
    leaves: impl Iterator<Item = (&'a Key, &'a [u8])>,
) -> Result<(), String> {
    let Some((roster, _, _)) = team.roster(db) else {
        return Ok(());
    };
    let me = keys.public().sign;
    let mut staying: Vec<Public> = roster.members().copied().collect();
    let known = team.members(db);
    let mut coming: Vec<(Id, Key, String)> = Vec::new();
    let mut asked_twice: Vec<(Id, Key)> = Vec::new();
    for (place, record) in joins {
        let asked = invite::joined(
            &team.id,
            |id| team.open_invite(db, id).map(|(invite, _)| invite),
            record,
        );
        let Ok((id, asking)) = asked else {
            let again = invite::joined(&team.id, |id| team.spent_invite(db, id), record);
            if let Ok((id, another)) = again {
                asked_twice.push((id, another.sign));
            }
            continue;
        };
        if coming.iter().any(|(used, _, _)| *used == id) {
            asked_twice.push((id, asking.sign));
            continue;
        }
        let is_new = asking.sign == *place
            && staying.len() < MEMBERS
            && staying
                .iter()
                .all(|member| member.sign != asking.sign && member.seal != asking.seal);
        let is_free = |name: &String| {
            known
                .iter()
                .all(|member| member.name.as_ref() != Some(name))
        };
        let name = team
            .open_invite(db, &id)
            .map(|(_, name)| name)
            .filter(is_free);
        if let (true, Some(name)) = (is_new, name) {
            staying.push(asking);
            coming.push((id, asking.sign, name));
        }
    }
    let mut going = Vec::new();
    for (place, record) in leaves {
        let came_in_at = known
            .iter()
            .find(|member| member.sign == *place)
            .map(|member| member.version);
        match (invite::left(&roster, record), came_in_at) {
            (Ok((signer, made_at)), Some(came_in_at))
                if signer == *place && signer != me && made_at >= came_in_at =>
            {
                staying.retain(|member| member.sign != signer);
                going.push(signer);
            }
            _ => {}
        }
    }
    let tell_of_second_uses = || {
        for (id, another) in &asked_twice {
            team.also_used_by(db, id, another);
        }
    };
    if coming.is_empty() && going.is_empty() {
        tell_of_second_uses();
        return Ok(());
    }
    let version = next_roster(db, team, keys, &roster, &staying, !going.is_empty())?;
    for (id, sign, name) in &coming {
        team.use_invite(db, id, sign);
        team.add(db, sign, Some(name), version);
    }
    tell_of_second_uses();
    for sign in &going {
        team.drop_member(db, sign);
        let _ = hub.clear(sign);
    }
    Ok(())
}

/// Writes and keeps the roster that follows `roster`, with these members. Whenever somebody
/// goes, the team gets a new key, so that what is said afterwards is closed to them.
pub fn next_roster(
    db: &Connection,
    team: &Team,
    keys: &Keys,
    roster: &Roster,
    members: &[Public],
    somebody_went: bool,
) -> Result<u64, String> {
    let version = roster.version + 1;
    let generation = roster.generation + u64::from(somebody_went);
    let key = team
        .key_of(db, keys, generation)
        .ok_or("the team's key could not be made")?;
    let record = roster::write(keys, version, generation, &key, members)?;
    let (next, _) = roster::read(&team.id, Last::AtLeast(version), &record)
        .map_err(|_| "the new member list does not read back".to_string())?;
    team.keep_roster(db, &next, &record);
    Ok(version)
}

/// Takes up what the other members say: something the person has to know, if there is any, and
/// what each of them holds out to a teammate.
fn hear<'a>(
    db: &Connection,
    team: &Team,
    keys: &Keys,
    roster: &Roster,
    seen: &Seen,
    states: impl Iterator<Item = (&'a Key, &'a [u8])>,
) -> (Option<String>, Vec<(Key, Vec<Item>)>) {
    let me = keys.public().sign;
    let known = team.members(db);
    let called = |sign: &Key| {
        known
            .iter()
            .find(|member| member.sign == *sign)
            .and_then(|member| member.name.clone())
            .unwrap_or_else(|| "a teammate".to_string())
    };
    let mut trouble = None;
    let mut asked = Vec::new();
    for (place, record) in states.filter(|(place, _)| **place != me) {
        let read = state::read(
            roster,
            |generation| team.key_of(db, keys, generation).map(|key| *key),
            |sign| {
                known
                    .iter()
                    .find(|member| member.sign == *sign)
                    .and_then(|member| member.said)
            },
            record,
        );
        match read {
            Ok(read) if read.signer == *place => {
                team.heard(db, place, read.serial, &read.digest);
                if read.signer == roster.owner && !team.mine {
                    for member in roster.members() {
                        let name = read
                            .state
                            .names
                            .iter()
                            .find(|(key, _)| *key == member.sign)
                            .map(|(_, name)| name.as_str())
                            .filter(|name| local::can_be_a_teammate(db, name));
                        team.name(db, &member.sign, name);
                    }
                }
                match seen.against(&read.state.roster) {
                    Standing::Behind => {
                        trouble = Some(format!(
                            "its repository shows an older member list than {} goes by, so nothing is sent until it shows the newer one",
                            called(place)
                        ))
                    }
                    Standing::Split => trouble = Some(SPLIT.to_string()),
                    Standing::Same | Standing::Ahead => {}
                }
                asked.push((*place, read.state.items));
            }
            Err(state::Bad::TwoAtOneSerial) => {
                trouble = Some(format!(
                    "{} published two different states under one number, so theirs is not taken",
                    called(place)
                ))
            }
            Err(state::Bad::Record(record::Bad::Newer(signer))) if signer == *place => {
                trouble = Some(format!(
                    "{} writes with a newer Pelta than this one (update this one to read them)",
                    called(place)
                ))
            }
            _ => {}
        }
    }
    (trouble, asked)
}

fn what_i_say(db: &Connection, team: &Team, me: &Public, roster: &Roster, seen: Seen) -> State {
    let names = if team.mine && roster.owner == me.sign {
        team.members(db)
            .into_iter()
            .filter(|member| roster.has(&member.sign))
            .filter_map(|member| Some((member.sign, member.name?)))
            .collect()
    } else {
        Vec::new()
    };
    let mut items = asks::items(db);
    items.extend(inbox::items(db));
    items.retain(|item| roster.has(&item.to));
    items.sort_by_key(|item| std::cmp::Reverse(item.at));
    let mut room = SEALED;
    items.truncate(ITEMS);
    items.retain(|item| {
        let fits = item.sealed.len() <= room;
        room = room.saturating_sub(item.sealed.len());
        fits
    });
    State {
        roster: seen,
        names,
        items,
    }
}

/// This computer's state as a record: the one already published while it says the same, a new
/// one under the next number as soon as it says anything else.
fn say(
    db: &Connection,
    team: &Team,
    keys: &Keys,
    roster: &Roster,
    said: Option<Said>,
    state: &State,
) -> Result<Vec<u8>, String> {
    let content = format!("{} {}", roster.generation, state::content(state));
    match said {
        Some(said) if said.content == content => Ok(said.record),
        said => {
            let serial = said.map_or(1, |said| said.serial + 1);
            let key = team
                .key_of(db, keys, roster.generation)
                .ok_or("this computer holds no key for its team")?;
            let record = state::write(keys, &team.id, roster.generation, &key, serial, state)?;
            let mine = Said {
                serial,
                content,
                record,
            };
            if team.say(db, &mine) {
                Ok(mine.record)
            } else {
                team.said(db)
                    .map(|said| said.record)
                    .ok_or_else(|| "this computer's state could not be kept".to_string())
            }
        }
    }
}
