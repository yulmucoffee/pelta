//! Who is in the team. Only the owner signs it, and it is not secret: it holds public keys and,
//! for each member, the team's key wrapped so that only that member opens it.

use super::keys::{hex, seal, team_of, unhex, unseal, Key, Keys, Public, Secret, TeamId};
use super::record::{self, Kind};
use super::{bytes, object};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const MEMBERS: usize = 10;
const WRAP: &[u8] = b"pelta wrap 1";
const WRAPPED: usize = 24 + 32 + 16;

#[derive(PartialEq, Eq, Debug)]
pub struct Roster {
    pub team: TeamId,
    pub owner: Key,
    /// Goes up with every change to the members.
    pub version: u64,
    /// Goes up when the team's key is replaced, which is whenever somebody is removed.
    pub generation: u64,
    members: Vec<Member>,
}

#[derive(PartialEq, Eq, Debug)]
struct Member {
    keys: Public,
    wrapped: Vec<u8>,
}

/// The roster a reader last accepted, so that neither an older one nor a second one at the same
/// version takes its place.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Seen {
    pub version: u64,
    pub generation: u64,
    pub digest: Key,
}

/// What a reader goes by: the roster it last accepted, or, the first time, the version its
/// invite was made at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Last {
    AtLeast(u64),
    Seen(Seen),
}

/// How the roster somebody else goes by stands to one's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Standing {
    Same,
    /// Theirs is older. They will catch up.
    Ahead,
    /// Theirs is newer: the repository has shown this reader an old one.
    Behind,
    /// One version, two rosters.
    Split,
}

impl Seen {
    pub fn against(&self, theirs: &Seen) -> Standing {
        match self.version.cmp(&theirs.version) {
            std::cmp::Ordering::Less => Standing::Behind,
            std::cmp::Ordering::Greater => Standing::Ahead,
            _ if self.digest == theirs.digest => Standing::Same,
            _ => Standing::Split,
        }
    }
}

#[derive(PartialEq, Eq, Debug)]
pub enum Bad {
    Record(record::Bad),
    NotTheOwner,
    Unreadable,
    RolledBack,
    /// Two different rosters carry one version. Neither is chosen: the person is told.
    TwoAtOneVersion,
}

pub fn write(
    owner: &Keys,
    version: u64,
    generation: u64,
    team_key: &Key,
    members: &[Public],
) -> Result<Vec<u8>, String> {
    let me = owner.public();
    if !is_a_team(&me.sign, members) {
        return Err(format!(
            "a team is its owner and up to {} others, each once",
            MEMBERS - 1
        ));
    }
    let team = team_of(&me.sign);
    let members = members
        .iter()
        .map(|member| {
            let shared = owner
                .shared_with(&member.seal, WRAP)
                .ok_or("a member's key cannot be used")?;
            let wrapped = seal(&shared, &bound(&team, generation, &member.sign), team_key)?;
            Ok(json!({"sign": hex(&member.sign), "seal": hex(&member.seal), "key": hex(&wrapped)}))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let body = json!({"team": hex(&team), "version": version, "generation": generation, "members": members});
    Ok(record::write(
        owner,
        Kind::Roster,
        body.to_string().as_bytes(),
    ))
}

pub fn read(team: &TeamId, last: Last, record: &[u8]) -> Result<(Roster, Seen), Bad> {
    let signed = record::read(Kind::Roster, record).map_err(Bad::Record)?;
    if team_of(&signed.signer) != *team {
        return Err(Bad::NotTheOwner);
    }
    let roster = parse(team, signed.signer, signed.body).ok_or(Bad::Unreadable)?;
    let now = Seen {
        version: roster.version,
        generation: roster.generation,
        digest: Sha256::digest(record).into(),
    };
    match last {
        Last::AtLeast(version) if now.version < version => Err(Bad::RolledBack),
        Last::Seen(seen) if now.version < seen.version || now.generation < seen.generation => {
            Err(Bad::RolledBack)
        }
        Last::Seen(seen) if seen.against(&now) == Standing::Split => Err(Bad::TwoAtOneVersion),
        _ => Ok((roster, now)),
    }
}

impl Roster {
    pub fn has(&self, sign: &Key) -> bool {
        self.seal_of(sign).is_some()
    }

    pub fn seal_of(&self, sign: &Key) -> Option<Key> {
        self.member(sign).map(|member| member.keys.seal)
    }

    pub fn members(&self) -> impl Iterator<Item = &Public> {
        self.members.iter().map(|member| &member.keys)
    }

    /// The team's key of this generation, for a member who is on the roster with these keys.
    pub fn team_key(&self, mine: &Keys) -> Option<Secret> {
        let me = mine.public();
        let member = self.member(&me.sign).filter(|member| member.keys == me)?;
        let shared = mine.shared_with(&self.seal_of(&self.owner)?, WRAP)?;
        let key = unseal(
            &shared,
            &bound(&self.team, self.generation, &me.sign),
            &member.wrapped,
        )?;
        Some(Secret::new(key.try_into().ok()?))
    }

    fn member(&self, sign: &Key) -> Option<&Member> {
        self.members.iter().find(|member| member.keys.sign == *sign)
    }
}

fn parse(team: &TeamId, owner: Key, body: &[u8]) -> Option<Roster> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let fields = object(&value, &["team", "version", "generation", "members"])?;
    if bytes::<16>(&fields["team"])? != *team {
        return None;
    }
    let members = fields["members"]
        .as_array()?
        .iter()
        .map(|member| {
            let fields = object(member, &["sign", "seal", "key"])?;
            Some(Member {
                keys: Public {
                    sign: bytes(&fields["sign"])?,
                    seal: bytes(&fields["seal"])?,
                },
                wrapped: unhex(fields["key"].as_str()?).filter(|key| key.len() == WRAPPED)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let publics: Vec<Public> = members.iter().map(|member| member.keys).collect();
    is_a_team(&owner, &publics).then_some(Roster {
        team: *team,
        owner,
        version: fields["version"].as_u64().filter(|version| *version > 0)?,
        generation: fields["generation"]
            .as_u64()
            .filter(|generation| *generation > 0)?,
        members,
    })
}

fn is_a_team(owner: &Key, members: &[Public]) -> bool {
    let each_once = |key: fn(&Public) -> &Key| {
        members
            .iter()
            .enumerate()
            .all(|(at, member)| members[..at].iter().all(|other| key(other) != key(member)))
    };
    members.len() <= MEMBERS
        && members.iter().any(|member| member.sign == *owner)
        && each_once(|member| &member.sign)
        && each_once(|member| &member.seal)
}

fn bound(team: &TeamId, generation: u64, member: &Key) -> Vec<u8> {
    [WRAP, team, &generation.to_be_bytes(), member].concat()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const TEAM_KEY: Key = [42; 32];

    pub fn person(seed: u8) -> Keys {
        Keys::in_team(&[seed; 32], b"team")
    }

    pub fn team_of_three() -> (Keys, Keys, Keys, Roster) {
        let (ana, ben, cho) = (person(1), person(2), person(3));
        let record = write(
            &ana,
            1,
            1,
            &TEAM_KEY,
            &[ana.public(), ben.public(), cho.public()],
        )
        .unwrap();
        let (roster, _) = read(&team_of(&ana.public().sign), Last::AtLeast(1), &record).unwrap();
        (ana, ben, cho, roster)
    }

    #[test]
    fn every_member_and_nobody_else_gets_the_team_key() {
        let (ana, ben, cho, roster) = team_of_three();
        for member in [&ana, &ben, &cho] {
            assert_eq!(*roster.team_key(member).unwrap(), TEAM_KEY);
        }
        assert!(roster.team_key(&person(4)).is_none());
        assert_eq!(roster.members().count(), 3);
        assert!(roster.has(&ben.public().sign));
        assert!(!roster.has(&person(4).public().sign));
    }

    #[test]
    fn a_roster_signed_by_a_member_is_not_the_teams() {
        let (ana, ben, _, _) = team_of_three();
        let team = team_of(&ana.public().sign);
        let theirs = write(&ben, 2, 1, &TEAM_KEY, &[ben.public(), ana.public()]).unwrap();
        assert_eq!(
            read(&team, Last::AtLeast(1), &theirs),
            Err(Bad::NotTheOwner)
        );
    }

    #[test]
    fn an_older_roster_does_not_take_the_place_of_a_newer_one() {
        let (ana, ben) = (person(1), person(2));
        let team = team_of(&ana.public().sign);
        let both = write(&ana, 1, 1, &TEAM_KEY, &[ana.public(), ben.public()]).unwrap();
        let alone = write(&ana, 2, 2, &[43; 32], &[ana.public()]).unwrap();
        let (_, seen) = read(&team, Last::AtLeast(1), &both).unwrap();
        let (roster, seen) = read(&team, Last::Seen(seen), &alone).unwrap();
        assert!(!roster.has(&ben.public().sign));
        assert!(roster.team_key(&ben).is_none());
        assert_eq!(read(&team, Last::Seen(seen), &both), Err(Bad::RolledBack));
        assert!(read(&team, Last::Seen(seen), &alone).is_ok());
        assert_eq!(read(&team, Last::AtLeast(2), &both), Err(Bad::RolledBack));
        assert!(read(&team, Last::AtLeast(2), &alone).is_ok());
        let old_key_again = write(&ana, 3, 1, &TEAM_KEY, &[ana.public()]).unwrap();
        assert_eq!(
            read(&team, Last::Seen(seen), &old_key_again),
            Err(Bad::RolledBack)
        );
    }

    #[test]
    fn two_rosters_at_one_version_are_reported_not_chosen_between() {
        let (ana, ben) = (person(1), person(2));
        let team = team_of(&ana.public().sign);
        let one = write(&ana, 1, 1, &TEAM_KEY, &[ana.public()]).unwrap();
        let other = write(&ana, 1, 1, &TEAM_KEY, &[ana.public(), ben.public()]).unwrap();
        let (_, seen) = read(&team, Last::AtLeast(1), &one).unwrap();
        assert_eq!(
            read(&team, Last::Seen(seen), &other),
            Err(Bad::TwoAtOneVersion)
        );
        let (_, others) = read(&team, Last::AtLeast(1), &other).unwrap();
        assert_eq!(seen.against(&others), Standing::Split);
        assert_eq!(seen.against(&seen), Standing::Same);
        let newer = Seen {
            version: 2,
            ..others
        };
        assert_eq!(seen.against(&newer), Standing::Behind);
        assert_eq!(newer.against(&seen), Standing::Ahead);
    }

    #[test]
    fn a_wrapped_key_moved_to_another_member_or_generation_does_not_open() {
        let (ana, ben, cho) = (person(1), person(2), person(3));
        let team = team_of(&ana.public().sign);
        let record = write(
            &ana,
            1,
            1,
            &TEAM_KEY,
            &[ana.public(), ben.public(), cho.public()],
        )
        .unwrap();
        let (mut roster, _) = read(&team, Last::AtLeast(1), &record).unwrap();
        let chos = roster.members[2].wrapped.clone();
        roster.members[1].wrapped = chos;
        assert!(roster.team_key(&ben).is_none());
        assert_eq!(*roster.team_key(&cho).unwrap(), TEAM_KEY);
        let (mut roster, _) = read(&team, Last::AtLeast(1), &record).unwrap();
        roster.generation = 2;
        assert!(roster.team_key(&ben).is_none());
    }

    #[test]
    fn a_roster_that_is_not_a_team_is_not_written_or_read() {
        let (ana, ben) = (person(1), person(2));
        let team = team_of(&ana.public().sign);
        assert!(write(&ana, 1, 1, &TEAM_KEY, &[ben.public()]).is_err());
        assert!(write(&ana, 1, 1, &TEAM_KEY, &[ana.public(), ana.public()]).is_err());
        let crowd: Vec<Public> = (1..=11).map(|seed| person(seed).public()).collect();
        assert!(write(&ana, 1, 1, &TEAM_KEY, &crowd).is_err());
        for body in [
            json!({"team": hex(&team), "version": 0, "generation": 1, "members": []}),
            json!({"team": hex(&team), "version": 1, "generation": 1, "members": [], "more": 1}),
            json!({"team": hex(&[0; 16]), "version": 1, "generation": 1, "members": []}),
            json!([]),
        ] {
            let record = record::write(&ana, Kind::Roster, body.to_string().as_bytes());
            assert_eq!(read(&team, Last::AtLeast(1), &record), Err(Bad::Unreadable));
        }
    }
}
