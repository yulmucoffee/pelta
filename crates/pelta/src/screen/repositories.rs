//! The repositories a person works in on this computer, found from the folders their agents ran in.

use super::work::{self, Work};
use crate::core::git;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

pub struct Repository {
    /// Its git data, which every worktree of it shares.
    pub project: PathBuf,
    pub folder: PathBuf,
    pub name: String,
    pub work: Arc<Work>,
}

struct Read {
    refs: String,
    name: String,
    /// The same for every clone of one repository.
    origin: Option<String>,
    work: Option<Arc<Work>>,
}

/// What was read stays until a branch moves, so looking again costs one git call for each repository.
#[derive(Default)]
pub struct Repositories {
    read: HashMap<PathBuf, Read>,
}

impl Repositories {
    pub fn look(&mut self, folders: &[PathBuf], now: i64) -> Vec<Repository> {
        let mut found: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut seen = HashSet::new();
        for folder in folders {
            for at in below(folder) {
                if let Some(project) = data_of(&at) {
                    if seen.insert(project.clone()) {
                        found.push((project, at));
                    }
                }
            }
        }
        found.truncate(MOST);
        self.read.retain(|project, _| seen.contains(project));

        for some in found.chunks(AT_ONCE) {
            let read = &self.read;
            let fresh: Vec<(PathBuf, Read)> = std::thread::scope(|scope| {
                let looking: Vec<_> = some
                    .iter()
                    .map(|(project, folder)| {
                        scope.spawn(move || {
                            let refs = git::refs(folder)?;
                            if read.get(project).is_some_and(|before| before.refs == refs) {
                                return None;
                            }
                            Some((project.clone(), read_one(folder, refs, now)))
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

        let mut newest: HashMap<&str, i64> = HashMap::new();
        for read in self.read.values() {
            if let (Some(origin), Some(work)) = (&read.origin, &read.work) {
                let last = newest.entry(origin).or_default();
                *last = work.last.max(*last);
            }
        }
        let mut shown = HashSet::new();
        found
            .into_iter()
            .filter_map(|(project, folder)| {
                let read = self.read.get(&project)?;
                let work = read.work.as_ref()?;
                if let Some(origin) = &read.origin {
                    if newest.get(origin.as_str()) != Some(&work.last) || !shown.insert(origin) {
                        return None;
                    }
                }
                Some(Repository {
                    name: read.name.clone(),
                    work: Arc::clone(work),
                    project,
                    folder,
                })
            })
            .collect()
    }
}

fn read_one(folder: &Path, refs: String, now: i64) -> Read {
    let origin = git::origin(folder).as_deref().and_then(place);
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
    Read {
        work: work::read(folder, &refs, now).map(Arc::new),
        origin: origin.map(|origin| origin.to_lowercase()),
        name,
        refs,
    }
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

/// Where a checkout keeps its git data. A worktree has a file there that names the shared one.
fn data_of(folder: &Path) -> Option<PathBuf> {
    let git = folder.join(".git");
    if git.is_dir() {
        return git.canonicalize().ok();
    }
    let text = std::fs::read_to_string(&git).ok()?;
    let named = folder.join(text.strip_prefix("gitdir:")?.trim());
    let shared = named
        .ancestors()
        .find(|at| at.file_name().is_some_and(|name| name == "worktrees"))?
        .parent()?;
    shared.canonicalize().ok()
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
        std::fs::write(
            root.join("wip/.git"),
            format!("gitdir: {}/worktrees/wip\n", two.display()),
        )
        .unwrap();
        let found = search(&root);
        let names: Vec<_> = found
            .iter()
            .map(|at| at.strip_prefix(&root).unwrap().to_str().unwrap())
            .collect();
        assert_eq!(names, ["one", "team/two", "wip"]);
        assert_eq!(data_of(&root.join("wip")), Some(two.clone()));
        assert_eq!(data_of(&root.join("team/two")), Some(two));
        std::fs::remove_dir_all(root).unwrap();
    }
}
