//! Coming into a team and going out of it.
//!
//! The owner hands a code to one person. Whoever holds it can ask to join once, with keys of
//! their own; nobody can ask with the keys of somebody else, and the code says nothing to the
//! repository it is used through.

use super::keys::{derive, hex, seal, unhex_exact, unseal, Key, Keys, Public, Secret, TeamId};
use super::number;
use super::record::{self, Kind};
use super::roster::Roster;
use super::state::Id;
use sha2::{Digest, Sha256};

const CODE: usize = 16 + 16 + 8 + 4 + 4;
const JOIN: &[u8] = b"pelta join 1";

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Invite {
    pub team: TeamId,
    pub secret: [u8; 16],
    /// Tells the repository the owner meant from any other.
    pub hub: [u8; 8],
    /// The roster's version when the code was made: the person joining accepts nothing older.
    pub version: u32,
    /// Seconds since 1970 after which the owner no longer takes it.
    pub until: u32,
}

impl Invite {
    pub fn code(&self) -> String {
        hex(&[
            &self.team[..],
            &self.secret,
            &self.hub,
            &self.version.to_be_bytes(),
            &self.until.to_be_bytes(),
        ]
        .concat())
    }

    pub fn read(code: &str) -> Option<Invite> {
        let bytes: [u8; CODE] = unhex_exact(code)?;
        Some(Invite {
            team: bytes[..16].try_into().ok()?,
            secret: bytes[16..32].try_into().ok()?,
            hub: bytes[32..40].try_into().ok()?,
            version: u32::from_be_bytes(bytes[40..44].try_into().ok()?),
            until: u32::from_be_bytes(bytes[44..].try_into().ok()?),
        })
    }

    /// How the owner finds the code a join answers, without the code itself being published.
    pub fn id(&self) -> Id {
        let mut id = Id::default();
        id.copy_from_slice(&derive(&self.secret, &self.team, b"pelta invite 1")[..16]);
        id
    }

    fn key(&self) -> Secret {
        derive(&self.secret, &self.team, JOIN)
    }
}

#[derive(PartialEq, Eq, Debug)]
pub enum Bad {
    Record(record::Bad),
    AnotherTeam,
    /// No code of the owner's answers to it: never made, ended, or used before.
    NoSuchInvite,
    /// Made without the code, or with the keys of somebody else.
    Forged,
    NotAMember,
    Unreadable,
}

/// What the holder of a code publishes to ask in.
pub fn join(mine: &Keys, invite: &Invite) -> Result<Vec<u8>, String> {
    let me = mine.public();
    let proof = seal(&invite.key(), &bound(&invite.team, &me.sign), &me.seal)?;
    let body = [&invite.team[..], &invite.id(), &proof].concat();
    Ok(record::write(mine, Kind::Join, &body))
}

/// `open` gives the owner's code for an id while it may still be used.
pub fn joined(
    team: &TeamId,
    open: impl Fn(&Id) -> Option<Invite>,
    record: &[u8],
) -> Result<(Id, Public), Bad> {
    let signed = record::read(Kind::Join, record).map_err(Bad::Record)?;
    let (head, proof) = signed.body.split_at_checked(32).ok_or(Bad::Unreadable)?;
    if head[..16] != *team {
        return Err(Bad::AnotherTeam);
    }
    let id: Id = head[16..].try_into().map_err(|_| Bad::Unreadable)?;
    let invite = open(&id)
        .filter(|invite| invite.team == *team && invite.id() == id)
        .ok_or(Bad::NoSuchInvite)?;
    let seal = unseal(&invite.key(), &bound(team, &signed.signer), proof)
        .and_then(|seal| Key::try_from(seal).ok())
        .ok_or(Bad::Forged)?;
    Ok((
        id,
        Public {
            sign: signed.signer,
            seal,
        },
    ))
}

/// The same short word on the owner's side and the new member's, if both hold the same keys.
pub fn check_word(owner: &Key, joined: &Public) -> String {
    const START: &[u8; 16] = b"bdfghjklmnprstvz";
    const END: &[u8; 4] = b"aiou";
    let digest =
        Sha256::digest([&b"pelta check 1"[..], owner, &joined.sign, &joined.seal].concat());
    let bits = number(&digest[..8]).unwrap_or_default();
    (0..8)
        .map(|at| {
            let six = (bits >> (58 - 6 * at)) as usize & 63;
            let dash = if at > 0 && at % 2 == 0 { "-" } else { "" };
            format!("{dash}{}{}", START[six >> 2] as char, END[six & 3] as char)
        })
        .collect()
}

/// What a member publishes to go. It names the roster it was made under, so that a copy kept by
/// the repository cannot put the same person out again after they come back.
pub fn leave(mine: &Keys, team: &TeamId, version: u64) -> Vec<u8> {
    record::write(
        mine,
        Kind::Leave,
        &[&team[..], &version.to_be_bytes()].concat(),
    )
}

pub fn left(roster: &Roster, record: &[u8]) -> Result<(Key, u64), Bad> {
    let signed = record::read(Kind::Leave, record).map_err(Bad::Record)?;
    let (team, version) = signed.body.split_at_checked(16).ok_or(Bad::Unreadable)?;
    if team != roster.team {
        return Err(Bad::AnotherTeam);
    }
    if !roster.has(&signed.signer) {
        return Err(Bad::NotAMember);
    }
    Ok((signed.signer, number(version).ok_or(Bad::Unreadable)?))
}

fn bound(team: &TeamId, joiner: &Key) -> Vec<u8> {
    [JOIN, team, joiner].concat()
}

#[cfg(test)]
mod tests {
    use super::super::roster::tests::*;
    use super::*;

    fn invite(secret: u8, team: &TeamId) -> Invite {
        Invite {
            team: *team,
            secret: [secret; 16],
            hub: [8; 8],
            version: 3,
            until: 1_800_000_000,
        }
    }

    #[test]
    fn a_code_reads_back_and_nothing_else_is_a_code() {
        let invite = invite(1, &[2; 16]);
        let code = invite.code();
        assert_eq!(code.len(), 96);
        assert_eq!(Invite::read(&code), Some(invite));
        assert_eq!(Invite::read(&code[2..]), None);
        assert_eq!(Invite::read(&format!("{code}00")), None);
        assert_eq!(Invite::read("--hub"), None);
    }

    #[test]
    fn the_holder_of_a_code_joins_with_their_own_keys() {
        let (_, _, _, roster) = team_of_three();
        let dan = person(4);
        let invite = invite(1, &roster.team);
        let record = join(&dan, &invite).unwrap();
        let open = |id: &Id| (*id == invite.id()).then(|| invite.clone());
        assert_eq!(
            joined(&roster.team, open, &record),
            Ok((invite.id(), dan.public()))
        );
        assert!(!String::from_utf8_lossy(&record).contains(&hex(&invite.secret)));
        assert!(!record.windows(16).any(|part| part == invite.secret));
    }

    #[test]
    fn a_join_without_the_code_or_with_borrowed_proof_is_refused() {
        let (_, _, _, roster) = team_of_three();
        let (dan, eve) = (person(4), person(5));
        let invite = invite(1, &roster.team);
        let open = |id: &Id| (*id == invite.id()).then(|| invite.clone());
        let guessed = Invite {
            secret: [9; 16],
            ..invite.clone()
        };
        assert_eq!(
            joined(&roster.team, open, &join(&eve, &guessed).unwrap()),
            Err(Bad::NoSuchInvite)
        );
        let dans = join(&dan, &invite).unwrap();
        let body = record::read(Kind::Join, &dans).unwrap().body.to_vec();
        let borrowed = record::write(&eve, Kind::Join, &body);
        assert_eq!(joined(&roster.team, open, &borrowed), Err(Bad::Forged));
        assert_eq!(
            joined(&roster.team, |_| None, &dans),
            Err(Bad::NoSuchInvite)
        );
        assert_eq!(joined(&[0; 16], open, &dans), Err(Bad::AnotherTeam));
        let for_another_team = Invite {
            team: [7; 16],
            ..invite.clone()
        };
        assert_eq!(
            joined(&roster.team, |_| Some(for_another_team.clone()), &dans),
            Err(Bad::NoSuchInvite)
        );
    }

    #[test]
    fn the_check_word_is_the_same_only_for_the_same_keys() {
        let (ana, ben, cho, _) = team_of_three();
        let word = check_word(&ana.public().sign, &ben.public());
        assert_eq!(word.len(), 19);
        assert!(word
            .split('-')
            .all(|part| part.len() == 4 && part.bytes().all(|c| c.is_ascii_lowercase())));
        assert_eq!(word, check_word(&ana.public().sign, &ben.public()));
        assert_ne!(word, check_word(&ana.public().sign, &cho.public()));
        let swapped = Public {
            seal: cho.public().seal,
            ..ben.public()
        };
        assert_ne!(word, check_word(&ana.public().sign, &swapped));
    }

    #[test]
    fn only_a_member_leaves_and_only_their_own_team() {
        let (_, ben, _, roster) = team_of_three();
        let record = leave(&ben, &roster.team, 1);
        assert_eq!(left(&roster, &record), Ok((ben.public().sign, 1)));
        assert_eq!(
            left(&roster, &leave(&person(4), &roster.team, 1)),
            Err(Bad::NotAMember)
        );
        assert_eq!(
            left(&roster, &leave(&ben, &[0; 16], 1)),
            Err(Bad::AnotherTeam)
        );
        assert_eq!(
            left(&roster, &record::write(&ben, Kind::Leave, &roster.team)),
            Err(Bad::Unreadable)
        );
    }
}
