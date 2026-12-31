use super::checkout::Checkout;
use super::journal::{self, Line};
use super::ledger::Ledger;
use super::text::short_name;
use super::work::Work;
use serde::{de::DeserializeOwned, Serialize};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const HOME: &str = "PELTA_HOME";
const FOLDERS: usize = 64;
const JUST_ASKED: i64 = 10 * 60;

#[derive(Clone, PartialEq, Debug)]
pub struct Desk {
    pub at: PathBuf,
}

impl Desk {
    pub fn of(checkout: &Checkout) -> Option<Desk> {
        let name = short_name(&checkout.shared.to_string_lossy());
        Some(Desk {
            at: home()?.join("projects").join(name),
        })
    }

    pub fn around(folder: &Path) -> Option<Desk> {
        Desk::of(&Checkout::around(folder)?)
    }

    pub fn all() -> Vec<Desk> {
        let entries = home().and_then(|home| std::fs::read_dir(home.join("projects")).ok());
        entries
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| Desk { at: entry.path() })
            .collect()
    }

    pub fn of_session(session: &str) -> Vec<Desk> {
        let Some(home) = home() else {
            return Vec::new();
        };
        std::fs::read_to_string(sessions(&home, session))
            .unwrap_or_default()
            .lines()
            .map(|name| Desk {
                at: home.join("projects").join(name),
            })
            .collect()
    }

    pub fn at_hand(session: &str, folder: &Path) -> Vec<Desk> {
        let mut desks = Desk::of_session(session);
        if let Some(here) = Desk::around(folder).filter(|desk| desk.at.is_dir()) {
            if !desks.contains(&here) {
                desks.push(here);
            }
        }
        desks
    }

    pub fn named(name: &str) -> Option<Desk> {
        let is_one = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric());
        Some(Desk {
            at: home()?.join("projects").join(is_one.then_some(name)?),
        })
    }

    pub fn name(&self) -> String {
        let name = self.at.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    pub fn journal(&self) -> PathBuf {
        self.at.join("journal")
    }

    /// The one before, which only the page still reads, to show what was done and when.
    pub fn journal_before(&self) -> PathBuf {
        self.at.join("journal.before")
    }

    pub fn ledger_file(&self) -> PathBuf {
        self.at.join("ledger.json")
    }

    fn past_file(&self) -> PathBuf {
        self.at.join("past.json")
    }

    pub fn ledger(&self) -> Ledger {
        self.caught_up(false)
    }

    pub fn caught_up(&self, is_everything_wanted: bool) -> Ledger {
        let mut ledger: Ledger = read(&self.ledger_file());
        let (lines, read_to) = journal::read(&self.journal(), ledger.read_to, is_everything_wanted);
        for line in &lines {
            ledger.apply(line);
        }
        ledger.read_to = read_to;
        ledger
    }

    pub fn add(&self, line: &Line) -> Result<(), String> {
        make_folder(&self.at)?;
        journal::add(&self.journal(), line)?;
        if !line.session.is_empty() && !Desk::of_session(&line.session).contains(self) {
            self.remember(&line.session);
        }
        Ok(())
    }

    fn remember(&self, session: &str) {
        let (Some(home), Some(name)) = (home(), self.at.file_name()) else {
            return;
        };
        let file = sessions(&home, session);
        let is_ready = file
            .parent()
            .is_some_and(|folder| make_folder(folder).is_ok());
        if is_ready {
            let _ = OpenOptions::new()
                .create(true)
                .append(true)
                .open(file)
                .and_then(|mut file| writeln!(file, "{}", name.to_string_lossy()));
        }
    }

    pub fn keep(&self, ledger: &Ledger) -> Result<(), String> {
        write(&self.ledger_file(), ledger)
    }

    pub fn past(&self) -> Vec<Work> {
        read(&self.past_file())
    }

    pub fn keep_past(&self, past: &[Work]) -> Result<(), String> {
        write(&self.past_file(), &past)
    }

    pub fn alone(&self, name: &str, patience: Duration) -> Result<File, String> {
        make_folder(&self.at)?;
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

pub fn note_question(session: &str, desks: &[Desk]) {
    if let Some(file) = question(session) {
        if file.parent().is_some_and(|dir| make_folder(dir).is_ok()) {
            let names: Vec<String> = desks.iter().map(Desk::name).collect();
            let _ = write(&file, &(names, now()));
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
pub enum Asked {
    Never,
    OfOthers,
    OfThese,
}

/// Whether that was asked just now, of these and no others. The answer is good for one command. What
/// is left of it then says to the next in the same line that it was used.
pub fn take_question(session: &str, desks: &[Desk]) -> Asked {
    let Some(file) = question(session).filter(|file| file.exists()) else {
        return Asked::Never;
    };
    let (names, at): (Vec<String>, i64) = read(&file);
    let is_used = write(&file, &(Vec::<String>::new(), now())).is_ok();
    let is_of_these = desks.iter().map(Desk::name).eq(names);
    match is_used && is_of_these && (0..=JUST_ASKED).contains(&(now() - at)) {
        true => Asked::OfThese,
        false => Asked::OfOthers,
    }
}

/// Something else happened in this session, so whatever was asked was refused or is done.
pub fn forget_question(session: &str) -> Option<Desk> {
    let file = question(session).filter(|file| file.exists())?;
    let (names, _): (Vec<String>, i64) = read(&file);
    std::fs::remove_file(file).ok()?;
    match &names[..] {
        [name] => Some(Desk {
            at: home()?.join("projects").join(name),
        }),
        _ => None,
    }
}

fn question(session: &str) -> Option<PathBuf> {
    Some(sessions(&home()?, session).with_extension("asked"))
}

fn sessions(home: &Path, session: &str) -> PathBuf {
    home.join("sessions").join(short_name(session))
}

pub fn forget_sessions(older_than: Duration) {
    let entries = home().and_then(|home| std::fs::read_dir(home.join("sessions")).ok());
    for entry in entries.into_iter().flatten().flatten() {
        let age = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|at| at.elapsed().ok());
        if age.is_some_and(|age| age > older_than) {
            let _ = std::fs::remove_file(entry.path());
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

/// That its hooks run is known only from one of them having run.
pub fn hear(agent: &str) {
    if let Some(home) = home() {
        let heard = home.join("heard");
        let _ = make_folder(&heard).and_then(|()| write(&heard.join(agent), &now()));
    }
}

pub fn heard(agent: &str) -> Option<i64> {
    let at: i64 = read(&home()?.join("heard").join(agent));
    (at > 0).then_some(at)
}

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

pub fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

/// Writes beside the file and renames over it, so whoever reads it finds all of one version.
pub fn write(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let text = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let beside = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut new = OpenOptions::new();
    new.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut new, 0o600);
    new.open(&beside)
        .and_then(|mut file| file.write_all(&text))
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
