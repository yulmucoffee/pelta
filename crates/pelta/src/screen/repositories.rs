//! The repositories a person works in on this computer, found from the folders their agents ran in.

use super::told::{self, Told, Written};
use super::work::{History, Work};
use crate::core::checkout::Checkout;
use crate::core::courier::on_github;
use crate::core::desk::Desk;
use crate::core::issues::Issues;
use crate::core::pulls::{Pulls, Waiting};
use crate::core::{git, tend};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// An agent is often started one or two folders above the repositories it works in.
const DEPTH: usize = 2;
const MOST: usize = 64;
const AT_ONCE: usize = 8;
/// Large folders without a person's own repositories in them. macOS also asks before a program may
/// look into some, so they are looked into only where an agent was started there.
const NOT_WORK: &[&str] = &[
    "Applications",
    "Desktop",
    "Documents",
    "Downloads",
    "Library",
    "Movies",
    "Music",
    "Pictures",
    "Public",
    "node_modules",
    "target",
    "vendor",
];

pub struct Repository<'a> {
    pub folder: &'a Path,
    pub name: &'a str,
    pub work: &'a Work,
    pub told: &'a Told,
}

struct Read {
    refs: String,
    name: String,
    /// The same for every clone of one repository.
    origin: Option<String>,
    /// The same as `owner/name`, where that is on GitHub.
    on_github: Option<String>,
    history: Option<History>,
    desk: Option<Desk>,
    written: Written,
    told: Told,
    work: Work,
}

/// What was read stays until a branch moves or an agent tells more, so looking again costs one git
/// call for each repository, and hearing whether there is more costs none.
#[derive(Default)]
pub struct Repositories {
    /// Each project, and the checkout of it that was found first.
    found: Vec<(PathBuf, PathBuf)>,
    read: HashMap<PathBuf, Read>,
    pulls: Pulls,
}

impl Repositories {
    /// Takes in what became of pull requests.
    pub fn learn(&mut self, pulls: Pulls) {
        self.pulls = pulls;
        for read in self.read.values_mut() {
            read.tell(&self.pulls);
        }
    }

    /// The branches that GitHub is to be asked about now, but for projects whose person said not to.
    pub fn to_ask(&self, now: i64) -> (Pulls, Vec<Waiting>) {
        let of_each = self.read.values().filter_map(|read| {
            let place = read.on_github.as_ref()?;
            let desk = read.desk.as_ref();
            let is_unwanted = desk.is_some_and(|desk| Issues::of(desk).wanted == Some(false));
            let waiting = read.history.as_ref().filter(|_| !is_unwanted)?.waiting(now);
            Some(waiting.into_iter().map(move |(branch, tip)| Waiting {
                place: place.clone(),
                branch: branch.to_string(),
                tip: tip.to_string(),
            }))
        });
        let mut waiting: Vec<Waiting> = of_each.flatten().collect();
        waiting.sort();
        waiting.dedup();
        (self.pulls.clone(), self.pulls.due(waiting))
    }

    pub fn look(&mut self, folders: &[PathBuf], now: i64) {
        self.found.clear();
        let mut seen = HashSet::new();
        for folder in folders {
            for at in below(folder) {
                if let Some(project) = Checkout::around(&at).map(|checkout| checkout.shared) {
                    if seen.insert(project.clone()) {
                        self.found.push((project, at));
                    }
                }
            }
        }
        self.found.truncate(MOST);
        self.read.retain(|project, _| seen.contains(project));

        for some in self.found.chunks(AT_ONCE) {
            let (read, pulls) = (&self.read, &self.pulls);
            let fresh: Vec<(PathBuf, Read)> = std::thread::scope(|scope| {
                let looking: Vec<_> = some
                    .iter()
                    .map(|(project, folder)| {
                        scope.spawn(move || {
                            let refs = git::refs(folder)?;
                            if read.get(project).is_some_and(|before| before.refs == refs) {
                                return None;
                            }
                            Some((project.clone(), read_one(folder, refs, pulls, now)))
                        })
                    })
                    .collect();
                looking
                    .into_iter()
                    .filter_map(|one| one.join().ok().flatten())
                    .collect()
            });
            self.read.extend(fresh);
        }
    }

    /// Takes in what agents told since the last time. Says whether there was anything.
    pub fn hear(&mut self) -> bool {
        self.found.iter().fold(false, |is_more, (project, folder)| {
            let read = self.read.get_mut(project);
            read.is_some_and(|read| read.hear(folder, &self.pulls)) || is_more
        })
    }

    pub fn shown(&self) -> Vec<Repository<'_>> {
        let mut newest: HashMap<&str, i64> = HashMap::new();
        for read in self.read.values().filter(|read| read.history.is_some()) {
            if let Some(origin) = &read.origin {
                let last = newest.entry(origin).or_default();
                *last = read.work.last.max(*last);
            }
        }
        let mut shown = HashSet::new();
        self.found
            .iter()
            .filter_map(|(project, folder)| {
                let read = self.read.get(project)?;
                read.history.as_ref()?;
                if let Some(origin) = &read.origin {
                    if newest.get(origin.as_str()) != Some(&read.work.last) || !shown.insert(origin)
                    {
                        return None;
                    }
                }
                Some(Repository {
                    folder,
                    name: &read.name,
                    work: &read.work,
                    told: &read.told,
                })
            })
            .collect()
    }
}

impl Read {
    fn hear(&mut self, folder: &Path, pulls: &Pulls) -> bool {
        if self.desk.is_none() {
            self.desk = told::desk(folder);
        }
        let Some(desk) = &self.desk else {
            return false;
        };
        let written = told::written(desk);
        if written == self.written {
            return false;
        }
        self.written = written;
        let told = Told::of(desk);
        if told == self.told {
            return false;
        }
        if told.mates.is_empty() != self.told.mates.is_empty() {
            // The commits of others were left out until now, so the next look reads them again.
            self.refs.clear();
        }
        self.told = told;
        self.tell(pulls);
        true
    }

    fn tell(&mut self, pulls: &Pulls) {
        if let Some(history) = &self.history {
            self.work = history.with(&self.told, |branch, tip| {
                let place = self.on_github.clone().unwrap_or_default();
                pulls.fate(&Waiting {
                    place,
                    branch: branch.to_string(),
                    tip: tip.to_string(),
                })
            });
        }
    }
}

fn read_one(folder: &Path, refs: String, pulls: &Pulls, now: i64) -> Read {
    let address = git::origin(folder);
    let origin = address.as_deref().and_then(place);
    let name = origin
        .as_deref()
        .and_then(|origin| origin.rsplit('/').next())
        .map(str::to_string)
        .or_else(|| {
            folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    let desk = told::desk(folder);
    if let Some(desk) = &desk {
        // A branch moved, so work may have ended without an agent there to notice.
        tend::look(desk);
    }
    let told = desk.as_ref().map(Told::of).unwrap_or_default();
    let mut read = Read {
        history: History::read(folder, &refs, !told.mates.is_empty(), now),
        on_github: address.as_deref().and_then(on_github),
        origin: origin.map(|origin| origin.to_lowercase()),
        written: desk.as_ref().map(told::written).unwrap_or_default(),
        told,
        work: Work::default(),
        desk,
        name,
        refs,
    };
    read.tell(pulls);
    read
}

/// `owner/name` of the place a repository was cloned from, however the address is written.
fn place(origin: &str) -> Option<String> {
    let origin = origin.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = origin.rsplit(['/', ':']).filter(|part| !part.is_empty());
    let (name, owner) = (parts.next()?, parts.next()?);
    Some(format!("{owner}/{name}"))
}

/// A folder that is a repository, or the ones a little below one that is not.
fn below(folder: &Path) -> Vec<PathBuf> {
    if let Some(top) = folder.ancestors().find(|at| at.join(".git").exists()) {
        return vec![top.to_path_buf()];
    }
    if folder.starts_with(std::env::temp_dir()) {
        return Vec::new();
    }
    search(folder)
}

fn search(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut next = vec![(folder.to_path_buf(), 0)];
    while let Some((at, depth)) = next.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if !is_folder || name.starts_with('.') || NOT_WORK.contains(&name.as_ref()) {
                continue;
            }
            let path = entry.path();
            if path.join(".git").exists() {
                found.push(path);
            } else if depth + 1 < DEPTH {
                next.push((path, depth + 1));
            }
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_of_one_repository_are_the_same_place() {
        for origin in [
            "https://github.com/me/shop.git",
            "https://user@github.com/me/shop/",
            "git@github.com:me/shop.git",
            "ssh://git@github.com/me/shop",
        ] {
            assert_eq!(place(origin).as_deref(), Some("me/shop"), "{origin}");
        }
    }

    #[test]
    fn repositories_are_found_a_little_below_and_worktrees_count_once() {
        let root = std::env::temp_dir().join(format!("below-{}", std::process::id()));
        for folder in [
            "one/.git",
            "team/two/.git/worktrees/wip",
            "team/deep/er/three/.git",
            "node_modules/x/.git",
            "wip",
        ] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        let two = root.join("team/two/.git").canonicalize().unwrap();
        std::fs::write(two.join("worktrees/wip/commondir"), "../..\n").unwrap();
        std::fs::write(
            root.join("wip/.git"),
            format!(
                "gitdir: {}\n",
                root.join("team/two/.git/worktrees/wip").display()
            ),
        )
        .unwrap();
        let found = search(&root);
        assert_eq!(found, ["one", "team/two", "wip"].map(|at| root.join(at)));
        let [wip, own] = ["wip", "team/two"].map(|at| Checkout::around(&root.join(at)).unwrap());
        assert_eq!(wip.shared, own.shared);
        std::fs::remove_dir_all(root).unwrap();
    }
}
