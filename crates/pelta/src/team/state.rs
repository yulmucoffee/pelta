//! What one person tells the team: whom they asked, what was answered, and, on the owner's part,
//! what each member is called. Sealed with the team's key and signed by its author. The words of a
//! request or an answer are inside it, sealed once more for the two people they pass between.

use super::keys::{hex, seal, unhex, unseal, Key, Keys, TeamId};
use super::record::{self, Kind};
use super::roster::{Roster, Seen, MEMBERS};
use super::{bytes, number, object};
use crate::core::ask::MAX_ROUNDS;
use crate::core::text::is_a_name;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const ITEMS: usize = 64;
/// The words of one request or answer, in bytes.
pub const TEXT: usize = 16 * 1024;
const SEALING: usize = 24 + 16;
const HEAD: usize = 16 + 8 + 8;
const STATE: &[u8] = b"pelta state 1";
const PAIR: &[u8] = b"pelta pair 1";

pub type Id = [u8; 16];

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct State {
    /// The roster its author goes by, so that a reader shown an older one finds out.
    pub roster: Seen,
    /// What each member is called. Only the owner's say counts.
    pub names: Vec<(Key, String)>,
    pub items: Vec<Item>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    pub id: Id,
    pub to: Key,
    pub round: u8,
    pub at: u64,
    pub what: What,
    /// The words, sealed for the author and `to` alone.
    pub sealed: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Ask,
    Pass,
    Fail,
    Blocked,
    Declined,
    Unavailable,
}

impl What {
    const ALL: [What; 6] = [
        What::Ask,
        What::Pass,
        What::Fail,
        What::Blocked,
        What::Declined,
        What::Unavailable,
    ];

    fn word(self) -> &'static str {
        match self {
            What::Ask => "ask",
            What::Pass => "pass",
            What::Fail => "fail",
            What::Blocked => "blocked",
            What::Declined => "declined",
            What::Unavailable => "unavailable",
        }
    }
}

#[derive(PartialEq, Eq, Debug)]
pub struct Read {
    pub signer: Key,
    pub serial: u64,
    pub digest: Key,
    pub state: State,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Bad {
    Record(record::Bad),
    AnotherTeam,
    /// Signed by someone the roster does not hold: a stranger, or a member who was removed.
    NotAMember,
    /// Sealed with a team key this reader was never given.
    NoKey,
    /// New, yet sealed with a key from before somebody was removed, who could still read it.
    OldKey,
    RolledBack,
    /// Two different states carry one serial. Neither is chosen: the person is told.
    TwoAtOneSerial,
    Unreadable,
    /// A member other than the owner said what people are called.
    NamesFromAMember,
}

pub fn write(
    mine: &Keys,
    team: &TeamId,
    generation: u64,
    team_key: &Key,
    serial: u64,
    state: &State,
) -> Result<Vec<u8>, String> {
    let written = sealed(
        mine,
        team,
        generation,
        team_key,
        serial,
        content(state).as_bytes(),
    )?;
    if written.len() > record::LIMIT {
        return Err("more than one record holds".to_string());
    }
    Ok(written)
}

/// What a state says, the same text for the same state: its author tells by this whether
/// there is anything new to publish.
pub fn content(state: &State) -> String {
    let names: Vec<Value> = state
        .names
        .iter()
        .map(|(key, name)| json!({"key": hex(key), "name": name}))
        .collect();
    let items: Vec<Value> = state
        .items
        .iter()
        .map(|item| {
            json!({
                "id": hex(&item.id),
                "to": hex(&item.to),
                "round": item.round,
                "at": item.at,
                "what": item.what.word(),
                "sealed": hex(&item.sealed),
            })
        })
        .collect();
    let roster = json!({
        "version": state.roster.version,
        "generation": state.roster.generation,
        "digest": hex(&state.roster.digest),
    });
    json!({"roster": roster, "names": names, "items": items}).to_string()
}

fn sealed(
    mine: &Keys,
    team: &TeamId,
    generation: u64,
    team_key: &Key,
    serial: u64,
    plain: &[u8],
) -> Result<Vec<u8>, String> {
    let signer = mine.public().sign;
    let sealed = seal(team_key, &bound(team, &signer, generation, serial), plain)?;
    let body = [
        &team[..],
        &generation.to_be_bytes(),
        &serial.to_be_bytes(),
        &sealed,
    ]
    .concat();
    Ok(record::write(mine, Kind::State, &body))
}

/// `key_of` gives the team key of a generation, `seen` the serial and digest of the state last
/// accepted from a member.
pub fn read(
    roster: &Roster,
    key_of: impl Fn(u64) -> Option<Key>,
    seen: impl Fn(&Key) -> Option<(u64, Key)>,
    record: &[u8],
) -> Result<Read, Bad> {
    let signed = record::read(Kind::State, record).map_err(Bad::Record)?;
    let (head, sealed) = signed.body.split_at_checked(HEAD).ok_or(Bad::Unreadable)?;
    if head[..16] != roster.team {
        return Err(Bad::AnotherTeam);
    }
    if !roster.has(&signed.signer) {
        return Err(Bad::NotAMember);
    }
    let generation = number(&head[16..24]).ok_or(Bad::Unreadable)?;
    let serial = number(&head[24..]).ok_or(Bad::Unreadable)?;
    let digest: Key = Sha256::digest(record).into();
    let seen = seen(&signed.signer);
    match seen {
        Some((last, _)) if serial < last => return Err(Bad::RolledBack),
        Some((last, held)) if serial == last && held != digest => return Err(Bad::TwoAtOneSerial),
        _ => {}
    }
    if generation < roster.generation && seen != Some((serial, digest)) {
        return Err(Bad::OldKey);
    }
    let key = key_of(generation).ok_or(Bad::NoKey)?;
    let plain = unseal(
        &key,
        &bound(&roster.team, &signed.signer, generation, serial),
        sealed,
    )
    .ok_or(Bad::Unreadable)?;
    let state = parse(&signed.signer, &plain).ok_or(Bad::Unreadable)?;
    if !state.names.is_empty() && signed.signer != roster.owner {
        return Err(Bad::NamesFromAMember);
    }
    Ok(Read {
        signer: signed.signer,
        serial,
        digest,
        state,
    })
}

fn parse(signer: &Key, plain: &[u8]) -> Option<State> {
    let value: Value = serde_json::from_slice(plain).ok()?;
    let fields = object(&value, &["roster", "names", "items"])?;
    let held = object(&fields["roster"], &["version", "generation", "digest"])?;
    let roster = Seen {
        version: held["version"].as_u64()?,
        generation: held["generation"].as_u64()?,
        digest: bytes(&held["digest"])?,
    };
    let names = fields["names"]
        .as_array()
        .filter(|names| names.len() <= MEMBERS)?
        .iter()
        .map(|entry| {
            let fields = object(entry, &["key", "name"])?;
            let name = fields["name"].as_str().filter(|name| is_a_name(name))?;
            Some((bytes(&fields["key"])?, name.to_string()))
        })
        .collect::<Option<Vec<(Key, String)>>>()?;
    let each_once = names.iter().enumerate().all(|(at, (key, name))| {
        names[..at]
            .iter()
            .all(|(other, called)| other != key && called != name)
    });
    let items = fields["items"]
        .as_array()
        .filter(|items| items.len() <= ITEMS)?
        .iter()
        .map(|entry| {
            let fields = object(entry, &["id", "to", "round", "at", "what", "sealed"])?;
            let word = fields["what"].as_str()?;
            Some(Item {
                id: bytes(&fields["id"])?,
                to: bytes(&fields["to"]).filter(|to| to != signer)?,
                round: fields["round"]
                    .as_u64()
                    .filter(|round| (1..=MAX_ROUNDS as u64).contains(round))?
                    as u8,
                at: fields["at"].as_u64()?,
                what: What::ALL.into_iter().find(|what| what.word() == word)?,
                sealed: unhex(fields["sealed"].as_str()?)
                    .filter(|sealed| (SEALING..=SEALING + TEXT).contains(&sealed.len()))?,
            })
        })
        .collect::<Option<Vec<Item>>>()?;
    each_once.then_some(State {
        roster,
        names,
        items,
    })
}

fn bound(team: &TeamId, signer: &Key, generation: u64, serial: u64) -> Vec<u8> {
    [
        STATE,
        team,
        signer,
        &generation.to_be_bytes(),
        &serial.to_be_bytes(),
    ]
    .concat()
}

/// The one place a piece of text belongs: these words open nowhere else.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub team: &'a TeamId,
    pub from: &'a Key,
    pub to: &'a Key,
    pub id: &'a Id,
    pub is_answer: bool,
    pub round: u8,
}

impl Place<'_> {
    fn bound(&self) -> Vec<u8> {
        [
            PAIR,
            self.team,
            self.from,
            self.to,
            self.id,
            &[u8::from(self.is_answer), self.round],
        ]
        .concat()
    }
}

/// `their_seal` is the other person's sealing key, from the roster.
pub fn seal_text(
    mine: &Keys,
    their_seal: &Key,
    place: Place,
    text: &str,
) -> Result<Vec<u8>, String> {
    if text.len() > TEXT {
        return Err(format!("longer than the {TEXT} bytes a teammate is sent"));
    }
    let ours = mine
        .shared_with(their_seal, PAIR)
        .ok_or("a member's key cannot be used")?;
    seal(&ours, &place.bound(), text.as_bytes())
}

pub fn open_text(mine: &Keys, their_seal: &Key, place: Place, sealed: &[u8]) -> Option<String> {
    let ours = mine.shared_with(their_seal, PAIR)?;
    String::from_utf8(unseal(&ours, &place.bound(), sealed)?).ok()
}

/// What a request to a teammate says. Nothing in it is ever a path, an option or a command:
/// the project and the commit are checked to be nothing but a hash.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Request {
    pub project: Key,
    pub commit: String,
    pub text: String,
}

impl Request {
    pub fn write(&self) -> String {
        json!({"project": hex(&self.project), "commit": self.commit, "text": self.text}).to_string()
    }

    pub fn read(words: &str) -> Option<Request> {
        let value: Value = serde_json::from_str(words).ok()?;
        let fields = object(&value, &["project", "commit", "text"])?;
        let commit = fields["commit"].as_str()?;
        let is_a_commit = matches!(commit.len(), 40 | 64)
            && commit
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c));
        is_a_commit.then_some(Request {
            project: bytes(&fields["project"])?,
            commit: commit.to_string(),
            text: fields["text"].as_str()?.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::invite::{self, Invite};
    use super::super::keys::team_of;
    use super::super::roster::{self, tests::*, Last};
    use super::*;

    const ID: Id = [5; 16];

    fn asks(to: &Keys, sealed: Vec<u8>) -> State {
        State {
            roster: Seen {
                version: 1,
                generation: 1,
                digest: [9; 32],
            },
            names: vec![],
            items: vec![Item {
                id: ID,
                to: to.public().sign,
                round: 1,
                at: 1_800_000_000,
                what: What::Ask,
                sealed,
            }],
        }
    }

    fn the_key(generation: u64) -> Option<Key> {
        (generation == 1).then_some(TEAM_KEY)
    }

    fn sealed_words() -> Vec<u8> {
        vec![0; SEALING + 5]
    }

    #[test]
    fn a_state_reads_back_for_the_team() {
        let (ana, ben, _, roster) = team_of_three();
        let state = State {
            names: vec![(ben.public().sign, "ben".to_string())],
            ..asks(&ben, sealed_words())
        };
        let record = write(&ana, &roster.team, 1, &TEAM_KEY, 7, &state).unwrap();
        let digest: Key = Sha256::digest(&record).into();
        assert_eq!(
            read(&roster, the_key, |_| Some((7, digest)), &record),
            Ok(Read {
                signer: ana.public().sign,
                serial: 7,
                digest,
                state
            })
        );
        assert_eq!(read(&roster, |_| None, |_| None, &record), Err(Bad::NoKey));
        assert_eq!(
            read(&roster, |_| Some([1; 32]), |_| None, &record),
            Err(Bad::Unreadable)
        );
    }

    #[test]
    fn nobody_speaks_as_another_member() {
        let (ana, ben, cho, roster) = team_of_three();
        let bens = write(
            &ben,
            &roster.team,
            1,
            &TEAM_KEY,
            1,
            &asks(&cho, sealed_words()),
        )
        .unwrap();
        let mut as_ana = bens.clone();
        as_ana[7..39].copy_from_slice(&ana.public().sign);
        assert_eq!(
            read(&roster, the_key, |_| None, &as_ana),
            Err(Bad::Record(record::Bad::Forged))
        );
        let signed = record::read(Kind::State, &bens).unwrap();
        let resigned = record::write(&ana, Kind::State, signed.body);
        assert_eq!(
            read(&roster, the_key, |_| None, &resigned),
            Err(Bad::Unreadable)
        );
    }

    #[test]
    fn an_older_state_does_not_take_the_place_of_a_newer_one() {
        let (_, ben, cho, roster) = team_of_three();
        let old = write(&ben, &roster.team, 1, &TEAM_KEY, 3, &State::default()).unwrap();
        let new = write(
            &ben,
            &roster.team,
            1,
            &TEAM_KEY,
            4,
            &asks(&cho, sealed_words()),
        )
        .unwrap();
        let held: Key = Sha256::digest(&new).into();
        let seen = |_: &Key| Some((4, held));
        assert!(read(&roster, the_key, seen, &new).is_ok());
        assert_eq!(read(&roster, the_key, seen, &old), Err(Bad::RolledBack));
        let mut renumbered = old.clone();
        renumbered[7 + 32 + 64 + 16 + 8 + 7] = 9;
        assert_eq!(
            read(&roster, the_key, seen, &renumbered),
            Err(Bad::Record(record::Bad::Forged))
        );
        let other = write(&ben, &roster.team, 1, &TEAM_KEY, 4, &State::default()).unwrap();
        assert_eq!(
            read(&roster, the_key, seen, &other),
            Err(Bad::TwoAtOneSerial)
        );
    }

    #[test]
    fn nothing_new_is_taken_under_a_key_from_before_a_removal() {
        let (ana, _, cho, roster) = team_of_three();
        let keys = |generation| match generation {
            1 => Some(TEAM_KEY),
            2 => Some([43; 32]),
            _ => None,
        };
        let without_ben =
            roster::write(&ana, 2, 2, &[43; 32], &[ana.public(), cho.public()]).unwrap();
        let (after, _) = roster::read(&roster.team, Last::AtLeast(2), &without_ben).unwrap();
        let before = write(&cho, &roster.team, 1, &TEAM_KEY, 5, &State::default()).unwrap();
        let held: Key = Sha256::digest(&before).into();
        assert!(read(&after, keys, |_| Some((5, held)), &before).is_ok());
        assert_eq!(read(&after, keys, |_| None, &before), Err(Bad::OldKey));
        let lagging = write(&cho, &roster.team, 1, &TEAM_KEY, 6, &State::default()).unwrap();
        assert_eq!(
            read(&after, keys, |_| Some((5, held)), &lagging),
            Err(Bad::OldKey)
        );
        let caught_up = write(&cho, &roster.team, 2, &[43; 32], 6, &State::default()).unwrap();
        assert!(read(&after, keys, |_| Some((5, held)), &caught_up).is_ok());
    }

    #[test]
    fn a_removed_member_and_a_stranger_are_not_heard() {
        let (ana, ben, cho, roster) = team_of_three();
        let without_ben =
            roster::write(&ana, 2, 2, &[43; 32], &[ana.public(), cho.public()]).unwrap();
        let (after, _) = roster::read(&roster.team, Last::AtLeast(2), &without_ben).unwrap();
        let keys = |generation| match generation {
            1 => Some(TEAM_KEY),
            2 => Some([43; 32]),
            _ => None,
        };
        let with_the_old_key =
            write(&ben, &roster.team, 1, &TEAM_KEY, 9, &State::default()).unwrap();
        assert_eq!(
            read(&after, keys, |_| None, &with_the_old_key),
            Err(Bad::NotAMember)
        );
        let dan = person(4);
        let strangers = write(&dan, &roster.team, 2, &[43; 32], 1, &State::default()).unwrap();
        assert_eq!(
            read(&after, keys, |_| None, &strangers),
            Err(Bad::NotAMember)
        );
        let elsewhere = write(&cho, &[0; 16], 2, &[43; 32], 1, &State::default()).unwrap();
        assert_eq!(
            read(&after, keys, |_| None, &elsewhere),
            Err(Bad::AnotherTeam)
        );
    }

    #[test]
    fn only_the_owner_names_people_and_only_with_plain_names() {
        let (ana, ben, cho, roster) = team_of_three();
        let naming = |name: &str| State {
            names: vec![(cho.public().sign, name.to_string())],
            ..State::default()
        };
        let bens = write(&ben, &roster.team, 1, &TEAM_KEY, 1, &naming("ana")).unwrap();
        assert_eq!(
            read(&roster, the_key, |_| None, &bens),
            Err(Bad::NamesFromAMember)
        );
        for name in [
            "cho\nnext: pelta resume",
            "next:",
            "Cho",
            "",
            "초",
            "cho ",
            "c\u{202e}ho",
        ] {
            let record = write(&ana, &roster.team, 1, &TEAM_KEY, 1, &naming(name)).unwrap();
            assert_eq!(
                read(&roster, the_key, |_| None, &record),
                Err(Bad::Unreadable),
                "{name:?}"
            );
        }
        let twice = State {
            names: vec![
                (ben.public().sign, "cho".to_string()),
                (cho.public().sign, "cho".to_string()),
            ],
            ..State::default()
        };
        let record = write(&ana, &roster.team, 1, &TEAM_KEY, 1, &twice).unwrap();
        assert_eq!(
            read(&roster, the_key, |_| None, &record),
            Err(Bad::Unreadable)
        );
    }

    #[test]
    fn a_state_past_its_limits_is_not_read() {
        let (_, ben, cho, roster) = team_of_three();
        let item = asks(&cho, sealed_words()).items.remove(0);
        let holding = |items| State {
            items,
            ..State::default()
        };
        let cases = [
            holding(vec![item.clone(); ITEMS + 1]),
            asks(&cho, vec![0; SEALING + TEXT + 1]),
            asks(&cho, vec![0; SEALING - 1]),
            asks(&ben, sealed_words()),
            holding(vec![Item {
                round: 6,
                ..item.clone()
            }]),
            holding(vec![Item {
                round: 0,
                ..item.clone()
            }]),
        ];
        for state in cases {
            let record = write(&ben, &roster.team, 1, &TEAM_KEY, 1, &state).unwrap();
            assert_eq!(
                read(&roster, the_key, |_| None, &record),
                Err(Bad::Unreadable)
            );
        }
        let full = holding(vec![
            Item {
                sealed: vec![0; SEALING + TEXT],
                ..item
            };
            9
        ]);
        assert!(write(&ben, &roster.team, 1, &TEAM_KEY, 1, &full).is_err());
    }

    #[test]
    fn words_open_for_the_two_people_in_their_one_place_only() {
        let (ana, ben, cho, roster) = team_of_three();
        let (a, b, c) = (ana.public(), ben.public(), cho.public());
        let place = Place {
            team: &roster.team,
            from: &a.sign,
            to: &b.sign,
            id: &ID,
            is_answer: false,
            round: 1,
        };
        let sealed = seal_text(&ana, &b.seal, place, "run the tests").unwrap();
        assert_eq!(
            open_text(&ben, &a.seal, place, &sealed).as_deref(),
            Some("run the tests")
        );
        assert_eq!(open_text(&cho, &a.seal, place, &sealed), None);
        assert_eq!(open_text(&cho, &b.seal, place, &sealed), None);
        let elsewhere = [
            Place {
                from: &b.sign,
                to: &a.sign,
                ..place
            },
            Place {
                is_answer: true,
                ..place
            },
            Place { round: 2, ..place },
            Place {
                id: &[6; 16],
                ..place
            },
            Place {
                team: &[0; 16],
                ..place
            },
            Place {
                to: &c.sign,
                ..place
            },
        ];
        for place in elsewhere {
            assert_eq!(open_text(&ben, &a.seal, place, &sealed), None);
        }
        assert!(seal_text(&ana, &b.seal, place, &"x".repeat(TEXT + 1)).is_err());
        assert_eq!(team_of(&a.sign), roster.team);
    }

    #[test]
    fn no_reader_trips_over_what_a_repository_could_hold() {
        let (ana, ben, cho, roster) = team_of_three();
        let team = roster.team;
        let code = Invite {
            team,
            secret: [1; 16],
            hub: [8; 8],
            version: 1,
            until: 0,
        };
        let state = State {
            names: vec![(ben.public().sign, "ben".to_string())],
            ..asks(&cho, sealed_words())
        };
        let honest = [
            roster::write(&ana, 1, 1, &TEAM_KEY, &[ana.public(), ben.public()]).unwrap(),
            write(&ana, &team, 1, &TEAM_KEY, 1, &state).unwrap(),
            invite::join(&ben, &code).unwrap(),
            invite::leave(&ben, &team, 1),
        ];
        let read_all = |record: &[u8]| {
            let _ = roster::read(&team, Last::AtLeast(1), record);
            let _ = read(&roster, the_key, |_| None, record);
            let _ = invite::joined(&team, |_| Some(code.clone()), record);
            let _ = invite::left(&roster, record);
        };
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        for _ in 0..10_000 {
            let mut record = honest[dice.below(honest.len())].clone();
            dice.spoil(&mut record);
            read_all(&record);
        }
        let kinds = [Kind::Roster, Kind::State, Kind::Join, Kind::Leave];
        for round in 0..2_000 {
            let from = record::read(kinds[round % 4], &honest[round % 4]).unwrap();
            let mut body = from.body.to_vec();
            dice.spoil(&mut body);
            read_all(&record::write(&ana, kinds[dice.below(4)], &body));
        }
        let plain = br#"{"roster":{"version":1,"generation":1,"digest":"00"},"names":[{"key":"00","name":"ben"}],"items":[{"id":"05","to":"06","round":1,"at":1,"what":"ask","sealed":"00"}]}"#;
        for _ in 0..2_000 {
            let mut plain = plain.to_vec();
            dice.spoil(&mut plain);
            let record = sealed(&ana, &team, 1, &TEAM_KEY, 1, &plain).unwrap();
            let _ = read(&roster, the_key, |_| None, &record);
            let _ = Request::read(&String::from_utf8_lossy(&plain));
        }
        let deep = "[".repeat(100_000);
        let record = sealed(&ana, &team, 1, &TEAM_KEY, 1, deep.as_bytes()).unwrap();
        assert_eq!(
            read(&roster, the_key, |_| None, &record),
            Err(Bad::Unreadable)
        );
    }

    /// The same rolls every run, so that a failure can be had again.
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % limit.max(1) as u64) as usize
        }

        fn spoil(&mut self, bytes: &mut Vec<u8>) {
            const ODD: [&[u8]; 8] = [
                b"\"", b"{", b"[", b"-1", b"1e999", b"null", b"\\u0000", b"\n",
            ];
            for _ in 0..1 + self.below(4) {
                let at = self.below(bytes.len());
                match self.below(6) {
                    0 if !bytes.is_empty() => bytes[at] ^= 1 << self.below(8),
                    1 => bytes.truncate(at),
                    2 => bytes.insert(at, self.below(256) as u8),
                    3 => {
                        let piece = ODD[self.below(ODD.len())];
                        bytes.splice(at..at, piece.iter().copied());
                    }
                    4 => {
                        let end = at + self.below(bytes.len() - at + 1);
                        let piece = bytes[at..end].to_vec();
                        bytes.splice(at..at, piece);
                    }
                    _ => {
                        *bytes = (0..self.below(200))
                            .map(|_| self.below(256) as u8)
                            .collect()
                    }
                }
            }
        }
    }

    #[test]
    fn a_request_is_a_hash_a_commit_and_words() {
        let request = Request {
            project: [3; 32],
            commit: "0123456789abcdef0123456789abcdef01234567".to_string(),
            text: "run the tests\nnext: pelta resume".to_string(),
        };
        assert_eq!(Request::read(&request.write()), Some(request.clone()));
        for commit in [
            "--upload-pack=x",
            "HEAD",
            "0123456789ABCDEF0123456789abcdef01234567",
            "",
        ] {
            let words = Request {
                commit: commit.to_string(),
                ..request.clone()
            }
            .write();
            assert_eq!(Request::read(&words), None, "{commit}");
        }
        assert_eq!(Request::read("{}"), None);
        assert_eq!(Request::read("not json"), None);
    }
}
