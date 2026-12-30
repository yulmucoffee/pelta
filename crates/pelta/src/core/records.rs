//! What Pelta keeps on this computer: a folder for each project under `~/.pelta` (or
//! `$PELTA_HOME`), with what the person's agents are doing there and what was last read of others.

use super::checkout::Checkout;
use super::state::{Answer, Ask, State};
use super::text::short_name;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The name in the environment that puts the records somewhere other than `~/.pelta`.
const HOME: &str = "PELTA_HOME";
const KEPT: i64 = 14 * 24 * 60 * 60;
const MOST_SESSIONS: usize = 60;
/// A hook that cannot write by then lets the agent carry on.
const PATIENCE: Duration = Duration::from_millis(400);
const FOLDERS: usize = 64;
const NEW_FOR: i64 = 7 * 24 * 60 * 60;
/// What was read of the others this recently is as good as new.
const FRESH: i64 = 20;

/// One project as this computer knows it.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct Project {
    pub folder: PathBuf,
    pub sharing: Option<Sharing>,
    pub sessions: BTreeMap<String, Session>,
    /// What this person asked of others, and what they answered to others.
    pub asks: Vec<Ask>,
    pub answers: Vec<Answer>,
    /// The requests and answers from others that the person was told of.
    pub told: Vec<String>,
    /// When a sync was last begun, so that hooks do not start one for every change.
    pub synced: i64,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct Sharing {
    /// Names this computer's own state among those of the others.
    pub id: String,
    /// Where it was agreed to share. A repository that points elsewhere since is not shared.
    pub address: String,
    pub even_if_public: bool,
    /// When it was last known who can read the repository.
    pub looked: i64,
    /// What went up last.
    pub sent: Option<State>,
    /// The commits it may be at there: the one last seen there, and those sent since, which may
    /// not have arrived.
    pub commits: Vec<String>,
    /// When someone else had changed it there and it was put back.
    pub restored: i64,
    /// The person was told that sharing is on, whoever turned it on.
    pub announced: bool,
    /// Turned off, and what was shared is still to be taken down.
    pub ending: bool,
}

/// What one session of an agent is doing in this project.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct Session {
    pub agent: String,
    pub folder: PathBuf,
    pub branch: String,
    /// The start of each thing the person typed, with when. It is shown to them and never leaves
    /// this computer.
    pub asked: Vec<(i64, String)>,
    /// What the agent said the work is for.
    pub goal: String,
    pub blocked: String,
    pub working: bool,
    pub began: i64,
    pub at: i64,
    /// The files the agent changed.
    pub files: Vec<String>,
    pub briefed: bool,
    pub reminded: bool,
    /// The overlaps this session was told of.
    pub told: Vec<String>,
}

/// What the others share, as it was last read.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct Others {
    pub read: i64,
    /// Why the last try did not work.
    pub trouble: Option<String>,
    pub people: BTreeMap<String, Person>,
    /// How many more there are than are read.
    pub left_out: usize,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct Person {
    pub commit: String,
    pub state: State,
    /// When this state first came under a name that was already known.
    pub another_of_theirs: Option<i64>,
}

impl Person {
    /// Their name, and a word about it for a while when it is on a computer not seen before. A
    /// name is what someone says of themselves.
    pub fn called(&self, at: i64) -> String {
        match self.another_of_theirs {
            Some(since) if at - since < NEW_FOR => {
                format!("{} (on a new computer)", self.state.name)
            }
            _ => self.state.name.clone(),
        }
    }
}

impl Project {
    pub fn is_shared(&self) -> bool {
        self.sharing.as_ref().is_some_and(|sharing| !sharing.ending)
    }

    /// Keeps the folder that names the project: the first checkout seen that is still there.
    pub fn is_at(&mut self, folder: &Path) {
        if !self.folder.is_dir() {
            self.folder = folder.to_path_buf();
        }
    }

    pub fn name(&self) -> String {
        self.folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// The folder Pelta keeps for one project.
#[derive(Clone)]
pub struct Records {
    pub at: PathBuf,
}

impl Records {
    /// `None` when this computer names no home folder. Pelta then keeps nothing rather than guess a place.
    pub fn of(checkout: &Checkout) -> Option<Records> {
        let name = short_name(&checkout.shared.to_string_lossy());
        Some(Records {
            at: home()?.join("projects").join(name),
        })
    }

    pub fn named(name: &str) -> Option<Records> {
        let is_name = name.bytes().all(|b| b.is_ascii_hexdigit()) && !name.is_empty();
        is_name.then_some(Records {
            at: home()?.join("projects").join(name),
        })
    }

    pub fn all() -> Vec<Records> {
        let Some(entries) = home().and_then(|home| std::fs::read_dir(home.join("projects")).ok())
        else {
            return Vec::new();
        };
        entries
            .flatten()
            .map(|entry| Records { at: entry.path() })
            .collect()
    }

    pub fn name(&self) -> String {
        self.at
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn project(&self) -> Project {
        read(&self.at.join("project.json"))
    }

    pub fn others(&self) -> Others {
        read(&self.at.join("others.json"))
    }

    /// Whether someone who asks now is worth a look at what the others share.
    pub fn is_stale(&self) -> bool {
        self.project().is_shared() && now() - self.others().read > FRESH
    }

    pub fn keep_others(&self, others: &Others) -> Result<(), String> {
        write(&self.at.join("others.json"), others)
    }

    /// Changes the project's record while nobody else can. Agents run several hooks at once.
    pub fn change<T>(&self, change: impl FnOnce(&mut Project) -> T) -> Result<T, String> {
        make_folder(&self.at)?;
        let _alone = self.alone("lock", PATIENCE)?;
        let before = self.project();
        let mut project = before.clone();
        let said = change(&mut project);
        project.forget_old();
        if project != before {
            write(&self.at.join("project.json"), &project)?;
        }
        Ok(said)
    }

    /// Holds a lock of this name until the returned file is dropped.
    pub fn alone(&self, name: &str, patience: Duration) -> Result<File, String> {
        let path = self.at.join(name);
        let cannot = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(cannot)?;
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) if start.elapsed() < patience => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(TryLockError::WouldBlock) => {
                    return Err(format!("{} is held by another pelta", path.display()))
                }
                Err(TryLockError::Error(error)) => return Err(cannot(error)),
            }
        }
    }
}

impl Project {
    fn forget_old(&mut self) {
        let since = now() - KEPT;
        self.sessions.retain(|_, session| session.at >= since);
        while self.sessions.len() > MOST_SESSIONS {
            let oldest = self
                .sessions
                .iter()
                .min_by_key(|(_, session)| session.at)
                .map(|(id, _)| id.clone());
            oldest.map(|id| self.sessions.remove(&id));
        }
    }
}

pub fn home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os(HOME).filter(|home| !home.is_empty()) {
        return Some(PathBuf::from(home));
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".pelta"))
}

/// A computer where nobody ran `pelta init` keeps no records.
pub fn is_in_use() -> bool {
    home().is_some_and(|home| home.is_dir())
}

/// The folders agents were started in, latest first. The screen looks for repositories in them.
pub fn folders() -> Vec<PathBuf> {
    home()
        .map(|home| read(&home.join("folders.json")))
        .unwrap_or_default()
}

pub fn add_folder(folder: &Path) {
    let Some(home) = home() else {
        return;
    };
    let mut all = folders();
    if all.first().is_some_and(|first| first == folder) {
        return;
    }
    all.retain(|other| other != folder);
    all.insert(0, folder.to_path_buf());
    all.truncate(FOLDERS);
    let _ = make_folder(&home).and_then(|()| write(&home.join("folders.json"), &all));
}

fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

/// Writes beside the file and renames over it, so whoever reads it finds all of one version.
fn write(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let text = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let beside = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut new = OpenOptions::new();
    new.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut new, 0o600);
    new.open(&beside)
        .and_then(|mut file| std::io::Write::write_all(&mut file, &text))
        .and_then(|()| std::fs::rename(&beside, path))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// What a person works on is nobody else's to read on a shared computer.
pub fn make_folder(folder: &Path) -> Result<(), String> {
    if folder.is_dir() {
        return Ok(());
    }
    let mut new = std::fs::DirBuilder::new();
    new.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut new, 0o700);
    new.create(folder)
        .map_err(|e| format!("cannot create {}: {e}", folder.display()))
}

/// Unpredictable bytes from the operating system, as lowercase hex.
pub fn random(bytes: usize) -> Result<String, String> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer)
        .map_err(|e| format!("the operating system gave no random numbers: {e}"))?;
    Ok(buffer.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn now() -> i64 {
    #[cfg(feature = "test-clock")]
    if let Some(at) = std::env::var("PELTA_TEST_NOW")
        .ok()
        .and_then(|at| at.parse().ok())
    {
        return at;
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
