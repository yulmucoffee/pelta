//! The repository a team's records pass through. It is storage and nothing more: what comes out
//! of it is checked by the readers, and nothing in it ever chooses a program, a path or an option
//! for git. Pelta keeps a git folder of its own for this and never goes through a project's.

use super::keys::{hex, unhex_exact, Key, TeamId};
use super::record;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How many places of people who are not members are looked at: more than a team can invite.
const OTHERS: usize = 32;
const PATIENCE: Duration = Duration::from_secs(60);
/// Hosts whose repositories answer at the same path over https, so an ssh address can be checked.
const ALSO_HTTPS: [&str; 3] = ["github.com", "gitlab.com", "bitbucket.org"];
/// What a member's place in the repository may hold.
pub const KINDS: [&str; 4] = ["roster", "state", "join", "leave"];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Address {
    written: String,
    host: String,
    path: String,
    way: Way,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Https,
    Ssh,
    #[cfg(feature = "dev-fake")]
    Folder,
}

impl Way {
    fn protocols(self) -> &'static str {
        match self {
            Way::Https | Way::Ssh => "https:ssh",
            #[cfg(feature = "dev-fake")]
            Way::Folder => "file",
        }
    }
}

impl Address {
    /// `None` for anything but a plain https or ssh address: nothing git could take for an option
    /// or for a program to start.
    pub fn read(written: &str) -> Option<Address> {
        let plain = |part: &str, also: &str| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || also.contains(c))
        };
        let (way, host, path) = if let Some(rest) = written.strip_prefix("https://") {
            let (host, path) = rest.split_once('/')?;
            (Way::Https, host, path)
        } else if let Some(rest) = written.strip_prefix("ssh://") {
            let (host, path) = rest.split_once('/')?;
            (Way::Ssh, host, path)
        } else if let Some(folder) = folder(written) {
            return Some(folder);
        } else {
            let (host, path) = written.split_once(':')?;
            (Way::Ssh, host, path)
        };
        let named = match way {
            Way::Ssh => {
                let host = host.split_once('@').map_or(host, |(user, host)| {
                    if plain(user, "._-") && !user.starts_with('-') {
                        host
                    } else {
                        ""
                    }
                });
                match host.split_once(':') {
                    Some((host, port)) if written.starts_with("ssh://") && plain(port, "") => host,
                    Some(_) => "",
                    None => host,
                }
            }
            _ => host,
        };
        let is_an_address = plain(named, ".-")
            && !named.starts_with(['.', '-'])
            && plain(path, "._-/~")
            && !path.starts_with(['/', '-'])
            && !path
                .split('/')
                .any(|part| part.is_empty() || part.starts_with('.'));
        is_an_address.then(|| Address {
            written: written.to_string(),
            host: named.to_ascii_lowercase(),
            path: path.to_string(),
            way,
        })
    }

    /// The same for every way of writing one repository, so two people can tell they mean it.
    pub fn mark(&self) -> [u8; 8] {
        let path = self.path.strip_suffix(".git").unwrap_or(&self.path);
        let named = format!("pelta hub 1 {}/{}", self.host, path.to_ascii_lowercase());
        let mut mark = [0u8; 8];
        mark.copy_from_slice(&Sha256::digest(named)[..8]);
        mark
    }

    /// The same repository by ssh when this says https, and by https when this says ssh, on the
    /// hosts known to answer both: two people in a team do not always sign in to it the same way.
    pub fn the_other_way(&self) -> Option<Address> {
        if !ALSO_HTTPS.contains(&self.host.as_str()) {
            return None;
        }
        Address::read(&match self.way {
            Way::Https => format!("git@{}:{}", self.host, self.path),
            _ => format!("https://{}/{}", self.host, self.path),
        })
    }

    /// Its owner and name there, when it is a repository on this host.
    pub fn on(&self, host: &str) -> Option<(&str, &str)> {
        let path = match self.way {
            #[cfg(feature = "dev-fake")]
            Way::Folder => {
                let stands_in = std::env::var("PELTA_TEST_GITHUB").ok()?;
                self.path.strip_prefix(&stands_in)?.trim_start_matches('/')
            }
            _ if self.host == host => &self.path,
            _ => return None,
        };
        let (owner, name) = path.strip_suffix(".git").unwrap_or(path).split_once('/')?;
        (!name.contains('/')).then_some((owner, name))
    }

    /// Where anyone at all would read this repository, if anyone can.
    fn for_anyone(&self) -> Option<String> {
        match self.way {
            Way::Https => Some(self.written.clone()),
            Way::Ssh if ALSO_HTTPS.contains(&self.host.as_str()) => {
                Some(format!("https://{}/{}", self.host, self.path))
            }
            _ => None,
        }
    }
}

impl Address {
    /// The only ways git may speak on the way there, whatever its settings say.
    pub fn protocols(&self) -> &'static str {
        self.way.protocols()
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.written)
    }
}

#[cfg(feature = "dev-fake")]
fn folder(written: &str) -> Option<Address> {
    let path = written.strip_prefix("file://")?;
    Some(Address {
        written: written.to_string(),
        host: String::new(),
        path: path.to_string(),
        way: Way::Folder,
    })
}

#[cfg(not(feature = "dev-fake"))]
fn folder(_: &str) -> Option<Address> {
    None
}

/// One member's place, as the repository showed it: whose it is and what it now points at.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    pub member: Key,
    pub at: String,
}

pub struct Hub {
    folder: PathBuf,
    address: Address,
    team: TeamId,
}

#[derive(Clone, Copy, PartialEq)]
enum As {
    Me,
    Anyone,
}

impl Hub {
    /// `home` is Pelta's own folder. The git folder for this team is made there on first use.
    pub fn open(home: &Path, team: &TeamId, address: Address) -> Result<Hub, String> {
        let folder = home.join("hub").join(hex(team));
        let hub = Hub {
            folder,
            address,
            team: *team,
        };
        if !hub.folder.join("HEAD").exists() {
            std::fs::create_dir_all(&hub.folder)
                .map_err(|e| format!("cannot create {}: {e}", hub.folder.display()))?;
            hub.git(As::Me, &["init", "--quiet", "--bare"], None)?;
        }
        Ok(hub)
    }

    pub fn forget(self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }

    /// `None` when there is no telling: an ssh address on a host Pelta does not know.
    pub fn can_anyone_read_it(&self) -> Option<bool> {
        #[cfg(feature = "dev-fake")]
        if self.address.way == Way::Folder {
            return Some(std::env::var_os("PELTA_TEST_HUB_IS_OPEN").is_some());
        }
        let open = self.address.for_anyone()?;
        Some(
            self.git(As::Anyone, &["ls-remote", "--", &open], None)
                .is_ok(),
        )
    }

    /// The places of these members, however many others the repository holds.
    pub fn places_of(&self, members: &[Key]) -> Result<Vec<Place>, String> {
        if members.is_empty() {
            return Ok(Vec::new());
        }
        let team = hex(&self.team);
        let asked: Vec<String> = members
            .iter()
            .map(|member| format!("refs/pelta/{team}/{}", hex(member)))
            .collect();
        let mut args = vec!["ls-remote", "--refs", "--", &self.address.written];
        args.extend(asked.iter().map(String::as_str));
        let listed = self.listed(&self.git(As::Me, &args, None)?);
        Ok(listed
            .into_iter()
            .filter(|place| members.contains(&place.member))
            .collect())
    }

    /// The members' places and those of whoever else has one, who may be asking to join. Only so
    /// many of the others are looked at, so making more of them keeps nobody but newcomers out.
    pub fn places(&self, members: &[Key]) -> Result<Vec<Place>, String> {
        let everything = format!("refs/pelta/{}/*", hex(&self.team));
        let whole = self.git(
            As::Me,
            &[
                "ls-remote",
                "--refs",
                "--",
                &self.address.written,
                &everything,
            ],
            None,
        );
        let listed = match whole {
            Ok(lines) => self.listed(&lines),
            // A list too long to take fails like a repository out of reach, so the members are
            // asked for by name, which says which of the two it was.
            Err(_) if !members.is_empty() => return self.places_of(members),
            Err(unreachable) => return Err(unreachable),
        };
        let (mut theirs, others): (Vec<Place>, Vec<Place>) = listed
            .into_iter()
            .partition(|place| members.contains(&place.member));
        if others.len() > OTHERS {
            // So many that the list may have been cut short before a member's place.
            theirs = self.places_of(members)?;
        }
        theirs.extend(others.into_iter().take(OTHERS));
        Ok(theirs)
    }

    fn listed(&self, lines: &[u8]) -> Vec<Place> {
        let prefix = format!("refs/pelta/{}/", hex(&self.team));
        String::from_utf8_lossy(lines)
            .lines()
            .filter_map(|line| {
                let (at, name) = line.split_once('\t')?;
                Some(Place {
                    member: unhex_exact(name.strip_prefix(&prefix)?)?,
                    at: Some(at).filter(|at| is_an_object(at))?.to_string(),
                })
            })
            .collect()
    }

    /// Brings what is at these places here, and leaves out whatever is larger than a record.
    pub fn fetch(&self, places: &[Place]) -> Result<(), String> {
        if places.is_empty() {
            return Ok(());
        }
        let team = hex(&self.team);
        let limit = format!("--filter=blob:limit={}", record::LIMIT);
        let mut args = vec![
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--depth=1",
            &limit,
            "--",
            &self.address.written,
        ];
        let wanted: Vec<String> = places
            .iter()
            .map(|place| {
                let member = hex(&place.member);
                format!("+refs/pelta/{team}/{member}:refs/in/{member}")
            })
            .collect();
        args.extend(wanted.iter().map(String::as_str));
        self.git(As::Me, &args, None).map(|_| ())
    }

    /// What a place held when it was last fetched, by kind. A record that is missing, larger than
    /// a record may be, or not where the repository said it was, is simply not there.
    pub fn read(&self, place: &Place) -> Vec<(&'static str, Vec<u8>)> {
        let asked: String = KINDS
            .iter()
            .map(|kind| format!("{}:{kind}\n", place.at))
            .collect();
        let Ok(sizes) = self.git(
            As::Me,
            &["cat-file", "--batch-check"],
            Some(asked.as_bytes()),
        ) else {
            return Vec::new();
        };
        let fits = |line: &str| {
            let mut parts = line.split(' ');
            let (object, kind, size) = (parts.next()?, parts.next()?, parts.next()?);
            (kind == "blob" && size.parse::<usize>().ok()? <= record::LIMIT)
                .then(|| object.to_string())
        };
        String::from_utf8_lossy(&sizes)
            .lines()
            .zip(KINDS)
            .filter_map(|(line, kind)| {
                let object = fits(line)?;
                let held = self
                    .git(As::Me, &["cat-file", "blob", &object], None)
                    .ok()?;
                Some((kind, held))
            })
            .collect()
    }

    /// The object that holds exactly these records. The same records always make the same one,
    /// so it tells whether a place still holds them.
    pub fn object_for(&self, records: &[(&str, &[u8])]) -> Result<String, String> {
        let mut tree = String::new();
        for (kind, record) in records {
            let blob = self.object(&["hash-object", "-w", "--stdin"], Some(record))?;
            tree.push_str(&format!("100644 blob {blob}\t{kind}\n"));
        }
        let tree = self.object(&["mktree"], Some(tree.as_bytes()))?;
        self.object(&["commit-tree", &tree, "-m", "pelta"], Some(b""))
    }

    /// Puts an object at a member's place, in place of whatever was there.
    pub fn put(&self, member: &Key, object: &str) -> Result<(), String> {
        if !is_an_object(object) {
            return Err("that is not an object to put there".to_string());
        }
        self.push(&format!(
            "{object}:refs/pelta/{}/{}",
            hex(&self.team),
            hex(member)
        ))
    }

    /// Takes a member's place out of the repository, if it is there.
    pub fn clear(&self, member: &Key) -> Result<(), String> {
        if self.places_of(&[*member])?.is_empty() {
            return Ok(());
        }
        self.push(&format!(":refs/pelta/{}/{}", hex(&self.team), hex(member)))
    }

    fn push(&self, place: &str) -> Result<(), String> {
        self.git(
            As::Me,
            &[
                "push",
                "--quiet",
                "--force",
                "--no-verify",
                "--",
                &self.address.written,
                place,
            ],
            None,
        )
        .map(|_| ())
    }

    fn object(&self, args: &[&str], input: Option<&[u8]>) -> Result<String, String> {
        let out = self.git(As::Me, args, input)?;
        let object = String::from_utf8_lossy(&out).trim().to_string();
        if is_an_object(&object) {
            Ok(object)
        } else {
            Err(self.cannot_keep())
        }
    }

    /// Whatever git or the repository's server prints stays out of the answer: the errors are
    /// Pelta's own words, since agents read them.
    fn git(&self, who: As, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
        let mut command = Command::new("git");
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        command
            .arg("--git-dir")
            .arg(&self.folder)
            .args(SETTINGS.iter().flat_map(|setting| ["-c", setting]));
        if who == As::Anyone {
            // Nothing this person is signed in with may answer for them here.
            command
                .args(["-c", "credential.helper="])
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", null_device())
                .env("HOME", &self.folder)
                .env("USERPROFILE", &self.folder)
                .env("XDG_CONFIG_HOME", &self.folder);
        }
        command
            .args(args)
            .envs(SURROUNDINGS)
            .env("GIT_ALLOW_PROTOCOL", self.address.protocols())
            .env_remove("SSH_ASKPASS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command
            .spawn()
            .map_err(|_| "git could not be started on this computer".to_string())?;
        if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
            let _ = stdin.write_all(input);
        }
        let out = gather(child.stdout.take(), 4 * record::LIMIT);
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() < PATIENCE => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "{} did not answer in {} seconds",
                        self.address,
                        PATIENCE.as_secs()
                    ));
                }
            }
        };
        let out = out.join().unwrap_or_default();
        if status.success() {
            return Ok(out);
        }
        Err(match args.first() {
            Some(&("ls-remote" | "fetch" | "push")) => {
                format!("git could not reach {}, or was refused there", self.address)
            }
            _ => self.cannot_keep(),
        })
    }

    fn cannot_keep(&self) -> String {
        format!(
            "git could not keep a record under {}",
            self.folder.display()
        )
    }
}

/// What git may never do on the way: run a hook or a helper that a repository names.
pub const SETTINGS: [&str; 5] = [
    "core.hooksPath=/dev/null",
    "core.fsmonitor=false",
    "gc.auto=0",
    "push.negotiate=false",
    "fetch.recurseSubmodules=false",
];

/// A record's object says nothing of who made it or when.
const SURROUNDINGS: [(&str, &str); 9] = [
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("GIT_AUTHOR_NAME", "pelta"),
    ("GIT_AUTHOR_EMAIL", "pelta@localhost"),
    ("GIT_AUTHOR_DATE", "@1 +0000"),
    ("GIT_COMMITTER_NAME", "pelta"),
    ("GIT_COMMITTER_EMAIL", "pelta@localhost"),
    ("GIT_COMMITTER_DATE", "@1 +0000"),
];

pub fn null_device() -> &'static str {
    if cfg!(windows) {
        "NUL"
    } else {
        "/dev/null"
    }
}

fn is_an_object(name: &str) -> bool {
    matches!(name.len(), 40 | 64) && name.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Reads a pipe to its end beside the wait, so a child with much to say is never left blocked.
pub(super) fn gather<R: Read + Send + 'static>(
    pipe: Option<R>,
    limit: usize,
) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut held = Vec::new();
        if let Some(pipe) = pipe {
            let _ = pipe.take(limit as u64).read_to_end(&mut held);
        }
        held
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_https_and_ssh_addresses_are_addresses() {
        for written in [
            "https://github.com/yuna/team.git",
            "https://git.example.com/a/b/c",
            "git@github.com:yuna/team.git",
            "ssh://git@example.com:2222/yuna/team",
            "ssh://example.com/yuna/team",
        ] {
            assert!(Address::read(written).is_some(), "{written}");
        }
        for written in [
            "",
            "--upload-pack=touch x",
            "-oProxyCommand=x:y/z",
            "-oX@github.com:a/b",
            "ssh://-oX@github.com/a/b",
            "ext::sh -c 'touch x'",
            "http://github.com/yuna/team",
            "git://github.com/yuna/team",
            "https://user:secret@github.com/yuna/team",
            "https://github.com/yuna/team?x=1",
            "https://github.com/yuna/../other",
            "https://github.com//team",
            "https://github.com/",
            "https://-host/yuna/team",
            "git@github.com:-yuna/team",
            "git@github.com:/etc/passwd",
            "a b@github.com:yuna/team",
            "github.com:2222:yuna/team",
            "https://github.com/yuna/team\n--upload-pack=x",
            "/tmp/team.git",
            "team",
        ] {
            assert!(Address::read(written).is_none(), "{written:?}");
        }
        #[cfg(not(feature = "dev-fake"))]
        assert!(Address::read("file:///tmp/team.git").is_none());
    }

    #[test]
    fn one_repository_has_one_mark_however_its_address_is_written() {
        let mark = |written| Address::read(written).unwrap().mark();
        let https = mark("https://github.com/Yuna/team");
        assert_eq!(https, mark("https://github.com/yuna/team.git"));
        assert_eq!(https, mark("git@github.com:yuna/team.git"));
        assert_eq!(https, mark("ssh://git@GitHub.com/yuna/team"));
        assert_ne!(https, mark("https://github.com/yuna/other"));
        assert_ne!(https, mark("https://gitlab.com/yuna/team"));
    }

    #[test]
    fn an_ssh_address_is_checked_over_https_only_where_that_is_the_same_repository() {
        let anyone = |written| Address::read(written).unwrap().for_anyone();
        assert_eq!(
            anyone("git@github.com:yuna/team.git").as_deref(),
            Some("https://github.com/yuna/team.git")
        );
        assert_eq!(anyone("git@git.example.com:yuna/team"), None);
        assert_eq!(
            anyone("https://git.example.com/yuna/team").as_deref(),
            Some("https://git.example.com/yuna/team")
        );
    }
}
