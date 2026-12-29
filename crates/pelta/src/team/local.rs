//! The team as this computer keeps it. Everything secret comes from one seed file; the store
//! holds only what the repository shows anyway, and what this computer has accepted of it.

use super::invite::Invite;
use super::keys::{derive, hex, unhex, unhex_exact, Key, Keys, Secret, TeamId};
use super::roster::{self, Last, Roster, Seen};
use super::state::Id;
use crate::core::run;
use crate::core::store::{self, now, only_mine};
use rusqlite::{Connection, OptionalExtension};
use std::io::{Read, Write};

/// Words a command could take for something other than a person.
const KEPT: [&str; 4] = ["pelta", "me", "all", "team"];

/// True for a name that nothing on this computer already goes by, so `pelta ask <name>` can only
/// mean the teammate.
pub fn can_be_a_teammate(db: &Connection, name: &str) -> bool {
    !KEPT.contains(&name) && run::argv(db, name).is_none()
}

/// A computer is in one team at most.
pub struct Team {
    pub id: TeamId,
    context: Vec<u8>,
    pub hub: String,
    pub mine: bool,
    /// The invite this computer came in on, until the owner has let it in.
    pub code: Option<String>,
    pub trouble: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Member {
    pub sign: Key,
    pub name: Option<String>,
    pub since: i64,
    /// The roster's version when they came in.
    pub version: u64,
    /// The serial and digest of the state last accepted from them.
    pub said: Option<(u64, Key)>,
}

/// What this computer last published as its own state.
pub struct Said {
    pub serial: u64,
    pub content: String,
    pub record: Vec<u8>,
}

/// The one secret this computer keeps for teams. Made the first time it is needed.
pub fn seed() -> Result<Secret, String> {
    let folder = store::home()
        .ok_or("this computer names no home folder to keep Pelta's file in")?
        .join("keys");
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    only_mine(&folder, true);
    let path = folder.join("seed");
    let mut seed = Secret::default();
    let mut making = std::fs::OpenOptions::new();
    making.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut making, 0o600);
    match making.open(&path) {
        Ok(mut file) => {
            getrandom::fill(&mut *seed)
                .map_err(|e| format!("the operating system gave no random numbers: {e}"))?;
            file.write_all(&*seed)
                .and_then(|()| file.sync_all())
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            only_mine(&path, false);
        }
        Err(_) => {
            let unreadable = || format!("{} is not a seed Pelta wrote", path.display());
            let mut held = Vec::new();
            std::fs::File::open(&path)
                .and_then(|file| file.take(33).read_to_end(&mut held))
                .map_err(|_| unreadable())?;
            if held.len() != seed.len() {
                return Err(unreadable());
            }
            seed.copy_from_slice(&held);
            held.fill(0);
        }
    }
    Ok(seed)
}

pub fn team(db: &Connection) -> Option<Team> {
    db.query_row(
        "SELECT id, context, hub, mine, code, trouble FROM teams",
        [],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        },
    )
    .optional()
    .ok()
    .flatten()
    .and_then(|(id, context, hub, mine, code, trouble)| {
        Some(Team {
            id: unhex_exact(&id)?,
            context: unhex(&context)?,
            hub,
            mine,
            code,
            trouble,
        })
    })
}

/// Makes this computer's place in a team: its own, or one it asks to join.
pub fn start(
    db: &Connection,
    context: &[u8],
    id: &TeamId,
    hub: &str,
    code: Option<&str>,
) -> Result<Team, String> {
    db.execute(
        "INSERT INTO teams (id, context, hub, mine, code, checked) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        (hex(id), hex(context), hub, code.is_none(), code, now()),
    )
    .map_err(|e| e.to_string())?;
    team(db).ok_or_else(|| "the team was not kept".to_string())
}

pub fn keys(context: &[u8]) -> Result<Keys, String> {
    Ok(Keys::in_team(&*seed()?, context))
}

impl Team {
    pub fn keys(&self) -> Result<Keys, String> {
        keys(&self.context)
    }

    /// The roster this computer goes by, with the bytes it came in.
    pub fn roster(&self, db: &Connection) -> Option<(Roster, Seen, Vec<u8>)> {
        let record: Vec<u8> = db
            .query_row(
                "SELECT record FROM rosters WHERE team = ?1 ORDER BY generation DESC LIMIT 1",
                [hex(&self.id)],
                |row| row.get(0),
            )
            .ok()?;
        let (roster, seen) = roster::read(&self.id, Last::AtLeast(0), &record).ok()?;
        Some((roster, seen, record))
    }

    pub fn keep_roster(&self, db: &Connection, roster: &Roster, record: &[u8]) {
        let _ = db.execute(
            "INSERT INTO rosters (team, generation, record) VALUES (?1, ?2, ?3) ON CONFLICT (team, generation) DO UPDATE SET record = ?3",
            (hex(&self.id), roster.generation as i64, record),
        );
    }

    /// The team's key of a generation: the owner makes each from the seed, a member opens the
    /// one wrapped for them in the roster of that generation.
    pub fn key_of(&self, db: &Connection, mine: &Keys, generation: u64) -> Option<Secret> {
        if self.mine {
            let seed = seed().ok()?;
            let of = [&self.context[..], &generation.to_be_bytes()].concat();
            return Some(derive(&*seed, &of, b"pelta team key 1"));
        }
        let record: Vec<u8> = db
            .query_row(
                "SELECT record FROM rosters WHERE team = ?1 AND generation = ?2",
                (hex(&self.id), generation as i64),
                |row| row.get(0),
            )
            .ok()?;
        let (roster, _) = roster::read(&self.id, Last::AtLeast(0), &record).ok()?;
        roster.team_key(mine)
    }

    pub fn members(&self, db: &Connection) -> Vec<Member> {
        let Ok(mut statement) = db.prepare(
            "SELECT sign, name, since, version, serial, digest FROM members WHERE team = ?1 ORDER BY name IS NULL, name, sign",
        ) else {
            return Vec::new();
        };
        let rows = statement.query_map([hex(&self.id)], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<String>>(5)?,
            ))
        });
        let Ok(rows) = rows else {
            return Vec::new();
        };
        rows.flatten()
            .filter_map(|(sign, name, since, version, serial, digest)| {
                Some(Member {
                    sign: unhex_exact(&sign)?,
                    name,
                    since,
                    version: version as u64,
                    said: digest
                        .and_then(|digest| unhex_exact(&digest))
                        .map(|digest| (serial as u64, digest)),
                })
            })
            .collect()
    }

    pub fn add(&self, db: &Connection, sign: &Key, name: Option<&str>, version: u64) {
        let _ = db.execute(
            "INSERT OR IGNORE INTO members (team, sign, name, since, version) VALUES (?1, ?2, ?3, ?4, ?5)",
            (hex(&self.id), hex(sign), name, now(), version as i64),
        );
    }

    pub fn drop_member(&self, db: &Connection, sign: &Key) {
        let _ = db.execute(
            "DELETE FROM members WHERE team = ?1 AND sign = ?2",
            (hex(&self.id), hex(sign)),
        );
    }

    pub fn name(&self, db: &Connection, sign: &Key, name: Option<&str>) {
        let _ = db.execute(
            "UPDATE members SET name = ?3 WHERE team = ?1 AND sign = ?2",
            (hex(&self.id), hex(sign), name),
        );
    }

    pub fn heard(&self, db: &Connection, sign: &Key, serial: u64, digest: &Key) {
        let _ = db.execute(
            "UPDATE members SET serial = ?3, digest = ?4 WHERE team = ?1 AND sign = ?2",
            (hex(&self.id), hex(sign), serial as i64, hex(digest)),
        );
    }

    pub fn said(&self, db: &Connection) -> Option<Said> {
        db.query_row(
            "SELECT serial, said, record FROM teams WHERE id = ?1 AND record IS NOT NULL",
            [hex(&self.id)],
            |row| {
                Ok(Said {
                    serial: row.get::<_, i64>(0)? as u64,
                    content: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    record: row.get(2)?,
                })
            },
        )
        .ok()
    }

    /// Keeps what this computer now says, unless another of its processes said something first.
    pub fn say(&self, db: &Connection, said: &Said) -> bool {
        let kept = db.execute(
            "UPDATE teams SET serial = ?2, said = ?3, record = ?4 WHERE id = ?1 AND serial < ?2",
            (
                hex(&self.id),
                said.serial as i64,
                &said.content,
                &said.record,
            ),
        );
        kept.is_ok_and(|rows| rows == 1)
    }

    /// Keeps the record this computer asks to be let in with, to publish until it is.
    pub fn ask(&self, db: &Connection, record: &[u8]) {
        let _ = db.execute(
            "UPDATE teams SET record = ?2 WHERE id = ?1",
            (hex(&self.id), record),
        );
    }

    /// The invite is behind this computer: the owner has let it in.
    pub fn arrived(&self, db: &Connection) {
        let _ = db.execute(
            "UPDATE teams SET code = NULL, record = NULL, said = NULL WHERE id = ?1",
            [hex(&self.id)],
        );
    }

    pub fn set_trouble(&self, db: &Connection, trouble: Option<&str>) {
        let _ = db.execute(
            "UPDATE teams SET trouble = ?2 WHERE id = ?1",
            (hex(&self.id), trouble),
        );
    }

    /// The owner's secret for one invite, made again from the seed whenever it is needed.
    fn invite_secret(&self, nonce: &[u8]) -> Option<[u8; 16]> {
        let seed = seed().ok()?;
        let of = [&self.context[..], nonce].concat();
        derive(&*seed, &of, b"pelta invite secret 1")[..16]
            .try_into()
            .ok()
    }

    pub fn invite(
        &self,
        db: &Connection,
        name: &str,
        hub: [u8; 8],
        version: u64,
        lasts: i64,
    ) -> Result<Invite, String> {
        let nonce = unhex(&store::random(16)?).unwrap_or_default();
        let invite = Invite {
            team: self.id,
            secret: self
                .invite_secret(&nonce)
                .ok_or("the seed could not be read")?,
            hub,
            version: version as u32,
            until: (now() + lasts) as u32,
        };
        db.execute("DELETE FROM invites WHERE team = ?1 AND (name = ?2 OR until < ?3)", (hex(&self.id), name, now()))
            .and_then(|_| {
                db.execute(
                    "INSERT INTO invites (id, team, name, nonce, hub, version, until) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    (hex(&invite.id()), hex(&self.id), name, hex(&nonce), hex(&hub), version as i64, invite.until),
                )
            })
            .map_err(|e| e.to_string())?;
        Ok(invite)
    }

    /// The invite an id stands for, with the name it was made for, while it may still be used.
    pub fn open_invite(&self, db: &Connection, id: &Id) -> Option<(Invite, String)> {
        self.kept_invite(db, id, "used = 0 AND until >= ?3")
    }

    /// An invite that has let somebody in. Its secret still tells whether another asked with it.
    pub fn spent_invite(&self, db: &Connection, id: &Id) -> Option<Invite> {
        self.kept_invite(db, id, "used = 1 AND ?3 > 0")
            .map(|(invite, _)| invite)
    }

    fn kept_invite(&self, db: &Connection, id: &Id, which: &str) -> Option<(Invite, String)> {
        let (name, nonce, hub, version, until): (String, String, String, i64, i64) = db
            .query_row(
                &format!("SELECT name, nonce, hub, version, until FROM invites WHERE id = ?1 AND team = ?2 AND {which}"),
                (hex(id), hex(&self.id), now()),
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .ok()?;
        let invite = Invite {
            team: self.id,
            secret: self.invite_secret(&unhex(&nonce)?)?,
            hub: unhex_exact(&hub)?,
            version: version as u32,
            until: until as u32,
        };
        Some((invite, name))
    }

    pub fn use_invite(&self, db: &Connection, id: &Id, by: &Key) {
        let _ = db.execute(
            "UPDATE invites SET used = 1, taken_by = ?2 WHERE id = ?1",
            (hex(id), hex(by)),
        );
    }

    /// Somebody else asked with an invite that had already let one computer in.
    pub fn also_used_by(&self, db: &Connection, id: &Id, another: &Key) {
        let _ = db.execute(
            "UPDATE invites SET twice = 1 WHERE id = ?1 AND used = 1 AND taken_by != ?2",
            (hex(id), hex(another)),
        );
    }

    /// The names whose invite was used from more than one computer.
    pub fn used_twice(&self, db: &Connection) -> Vec<String> {
        let Ok(mut statement) =
            db.prepare("SELECT name FROM invites WHERE team = ?1 AND twice = 1 ORDER BY name")
        else {
            return Vec::new();
        };
        let rows = statement.query_map([hex(&self.id)], |row| row.get(0));
        rows.map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// Lets go of every invite made for a name, used or not. True if one was still open.
    pub fn forget_invites(&self, db: &Connection, name: &str) -> bool {
        let was_open = db
            .query_row(
                "SELECT 1 FROM invites WHERE team = ?1 AND name = ?2 AND used = 0",
                (hex(&self.id), name),
                |_| Ok(()),
            )
            .is_ok();
        let _ = db.execute(
            "DELETE FROM invites WHERE team = ?1 AND name = ?2",
            (hex(&self.id), name),
        );
        was_open
    }

    /// Who has been invited and has not come in, with the time their invite ends.
    pub fn invited(&self, db: &Connection) -> Vec<(String, i64)> {
        let Ok(mut statement) = db.prepare(
            "SELECT name, until FROM invites WHERE team = ?1 AND used = 0 AND until >= ?2 ORDER BY until",
        ) else {
            return Vec::new();
        };
        let rows =
            statement.query_map((hex(&self.id), now()), |row| Ok((row.get(0)?, row.get(1)?)));
        rows.map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// Lets go of the team: its keys cannot be made again once the context is gone.
    pub fn forget(self, db: &Connection) {
        let id = hex(&self.id);
        for table in ["members", "rosters", "invites"] {
            let _ = db.execute(&format!("DELETE FROM {table} WHERE team = ?1"), [&id]);
        }
        for table in ["sent", "received", "notices"] {
            let _ = db.execute(&format!("DELETE FROM {table}"), []);
        }
        let _ = db.execute("DELETE FROM teams WHERE id = ?1", [&id]);
    }
}
