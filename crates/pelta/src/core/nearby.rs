//! The repositories on this computer, found from the folders agents ran in, and who else works in
//! them.

use super::agent;
use super::checkout::Checkout;
use super::desk::{self, now};
use super::git;
use super::text::one_line;
use super::wire::NAME;
use std::path::{Path, PathBuf};

/// An agent is often started one or two folders above the repositories it works in.
const DEPTH: usize = 2;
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

const MOST: usize = 64;
const AT_ONCE: usize = 8;
const MOST_NAMES: usize = 8;
/// Whoever did nothing in a repository for longer is not at work in it.
const LATELY: i64 = 180 * 24 * 60 * 60;

/// A folder that is a repository, or the ones a little below one that is not.
pub fn below(folder: &Path) -> Vec<PathBuf> {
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

/// The checkouts that agents ran in or beside, one of each repository.
pub fn checkouts() -> Vec<Checkout> {
    let folders = desk::folders();
    let tops = folders.iter().filter_map(|folder| {
        let checkout = Checkout::around(folder)?;
        checkout.folder.parent().map(Path::to_path_buf)
    });
    let beside: Vec<PathBuf> = tops.collect();
    let mut found: Vec<Checkout> = Vec::new();
    for at in folders
        .iter()
        .chain(&beside)
        .flat_map(|folder| below(folder))
    {
        if let Some(checkout) = Checkout::around(&at) {
            if !found.iter().any(|known| known.shared == checkout.shared) {
                found.push(checkout);
            }
        }
    }
    found.truncate(MOST);
    found
}

/// Who else lately had a commit in it, as they sign, the latest first. Agents and bots are nobody.
pub fn others_in(folder: &Path) -> Vec<String> {
    let (_, mine) = git::signature(folder);
    let mine = mine.to_lowercase();
    let mut names = Vec::new();
    let signed = git::signatures(folder, now() - LATELY).unwrap_or_default();
    for (name, mail) in signed.lines().filter_map(|line| line.split_once('\t')) {
        let mail = mail.to_lowercase();
        let is_a_program = name.ends_with("[bot]")
            || agent::all()
                .iter()
                .any(|agent| agent.signs_as() == Some(&mail));
        let name = one_line(name, NAME);
        if mail != mine && !is_a_program && !names.contains(&name) {
            names.push(name);
        }
    }
    names.truncate(MOST_NAMES);
    names
}

/// The same for many, at once.
pub fn with_others(checkouts: Vec<Checkout>) -> Vec<(Checkout, Vec<String>)> {
    let mut all = Vec::new();
    let mut left = checkouts.into_iter().peekable();
    while left.peek().is_some() {
        let some: Vec<Checkout> = left.by_ref().take(AT_ONCE).collect();
        let names: Vec<Vec<String>> = std::thread::scope(|scope| {
            let asking: Vec<_> = some
                .iter()
                .map(|checkout| scope.spawn(|| others_in(&checkout.folder)))
                .collect();
            asking
                .into_iter()
                .map(|one| one.join().unwrap_or_default())
                .collect()
        });
        all.extend(some.into_iter().zip(names));
    }
    all.retain(|(_, names)| !names.is_empty());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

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
