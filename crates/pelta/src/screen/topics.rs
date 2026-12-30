//! What each task was about, in a word: the topic its agent gave it, or else the folder it changed most.
//!
//! A project gets a handful of topics however many tasks it has. The folders are chosen by where the
//! tasks went, going deeper only where most of them are, so that no topic swallows the others.

use std::collections::{BTreeMap, BTreeSet};

const MOST: usize = 7;
/// A topic that holds more than this share of the tasks is looked into for smaller ones, if it has
/// more than a few.
const TOO_MUCH: f64 = 0.25;
const FEW: usize = 3;
/// Folders that say how code is laid out and not what it is about.
const LAYOUT: &[&str] = &[
    "app", "apps", "crates", "lib", "main", "packages", "pkg", "source", "src",
];

/// The folder of every task, given the files each one changed. Empty where only the top of the project was.
pub fn folders(tasks: &[Vec<&str>]) -> Vec<String> {
    let mut chosen = vec![""];
    // No folder is chosen twice, so this ends whatever the tasks are.
    let mut tried = BTreeSet::new();
    loop {
        let homes: Vec<&str> = tasks.iter().map(|files| home(files, &chosen)).collect();
        let used = |folder: &str| homes.iter().filter(|home| **home == folder).count();
        chosen.retain(|folder| folder.is_empty() || used(folder) > 0);
        let named = chosen
            .iter()
            .filter(|folder| !folder.is_empty() && used(folder) > 0)
            .count();
        let too_much = FEW.max((tasks.len() as f64 * TOO_MUCH) as usize);
        let is_full = |folder: &str| {
            let says_nothing = folder.split('/').all(|part| LAYOUT.contains(&part));
            folder.is_empty() || says_nothing || used(folder) > too_much
        };
        let mut full: Vec<&str> = chosen
            .iter()
            .copied()
            .filter(|folder| is_full(folder))
            .collect();
        full.sort_by_key(|folder| std::cmp::Reverse(used(folder)));
        let next = full.iter().find_map(|folder| {
            let mut inside: BTreeMap<&str, usize> = BTreeMap::new();
            for (files, _) in tasks.iter().zip(&homes).filter(|(_, home)| *home == folder) {
                let child = most(files.iter().filter_map(|file| child(file, folder)));
                // A task spread over many folders stays where it is.
                let would_move =
                    |child: &&str| home(files, &[&chosen[..], &[*child]].concat()) == *child;
                if let Some(child) = child.filter(would_move) {
                    *inside.entry(child).or_default() += 1;
                }
            }
            inside
                .into_iter()
                .filter(|(child, _)| !tried.contains(child))
                .max_by_key(|(_, n)| *n)
                // One that takes all of its parent's tasks takes its place, not another one.
                .filter(|(_, n)| named < MOST || *n == used(folder))
                .map(|(child, _)| child)
        });
        match next {
            Some(child) => {
                tried.insert(child);
                chosen.push(child);
            }
            None => return names(&homes),
        }
    }
}

/// Where most of a task's files are. A file at the top of a project belongs to every kind of work.
fn home<'a>(files: &[&str], chosen: &[&'a str]) -> &'a str {
    let folder = |file: &&str| {
        chosen
            .iter()
            .copied()
            .filter(|folder| !folder.is_empty() && is_in(file, folder))
            .max_by_key(|folder| folder.len())
    };
    most(files.iter().filter_map(folder)).unwrap_or_default()
}

fn is_in(file: &str, folder: &str) -> bool {
    folder.is_empty()
        || file
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// The folder one step further down toward a file.
fn child<'a>(file: &'a str, folder: &str) -> Option<&'a str> {
    if !is_in(file, folder) {
        return None;
    }
    let from = if folder.is_empty() {
        0
    } else {
        folder.len() + 1
    };
    file[from..].find('/').map(|at| &file[..from + at])
}

fn most<'a>(names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    names.for_each(|name| *counts.entry(name).or_default() += 1);
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(name, _)| name)
}

/// The last folder that says something. Two that would be called the same keep one more before it.
fn names(folders: &[&str]) -> Vec<String> {
    let telling = |folder: &str| -> Vec<String> {
        let all: Vec<&str> = folder.split('/').collect();
        let telling: Vec<&str> = all
            .iter()
            .copied()
            .filter(|part| !LAYOUT.contains(part))
            .collect();
        let kept = if telling.is_empty() { all } else { telling };
        kept.iter().map(|part| part.to_string()).collect()
    };
    let last = |parts: &[String], n: usize| parts[parts.len().saturating_sub(n)..].join("/");
    let different: BTreeSet<&str> = folders.iter().copied().collect();
    let parts: Vec<(&str, Vec<String>)> = different
        .into_iter()
        .map(|folder| (folder, telling(folder)))
        .collect();
    let named: BTreeMap<&str, String> = parts
        .iter()
        .map(|(folder, own)| {
            let short = last(own, 1);
            let mut others = parts.iter().filter(|(other, _)| other != folder);
            let is_shared = others.any(|(_, other)| last(other, 1) == short);
            (*folder, last(own, if is_shared { 2 } else { 1 }))
        })
        .collect();
    folders.iter().map(|folder| named[folder].clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_topic_is_the_folder_most_of_the_work_was_in() {
        let tasks = vec![
            vec!["src/cart/add.rs", "src/cart/total.rs", "Cargo.lock"],
            vec!["src/cart/coupon.rs", "src/search/index.rs", "src/cart/a.rs"],
            vec!["src/search/index.rs"],
            vec!["src/search/words.rs"],
            vec!["docs/guide.md"],
            vec!["docs/start.md", "README.md"],
            vec!["README.md"],
        ];
        assert_eq!(
            folders(&tasks),
            ["cart", "cart", "search", "search", "docs", "docs", ""]
        );
    }

    #[test]
    fn many_tasks_make_a_handful_of_topics() {
        let files: Vec<String> = (0..1000)
            .map(|i| format!("web/area{}/part{}/f{i}.ts", i % 40, i % 7))
            .collect();
        let tasks: Vec<Vec<&str>> = files.iter().map(|file| vec![file.as_str()]).collect();
        let mut topics = folders(&tasks);
        topics.sort();
        topics.dedup();
        assert!(topics.len() <= MOST + 1, "{topics:?}");
    }

    #[test]
    fn a_task_spread_over_many_folders_is_about_the_one_around_them() {
        let spread = vec!["src/cart/a", "src/mail/a", "src/pay/a", "src/search/a"];
        assert_eq!(folders(std::slice::from_ref(&spread)), ["src"]);
        let tasks = [vec!["src/cart/b"], vec!["src/cart/c"], spread];
        assert_eq!(folders(&tasks), ["cart", "cart", "src"]);
    }

    #[test]
    fn any_mix_of_folders_makes_a_handful_of_topics() {
        let mut state = 1u32;
        let mut random = |below: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 16) as usize % below
        };
        for _ in 0..500 {
            let mut files = vec![Vec::new(); random(30)];
            for files in &mut files {
                for _ in 0..random(9) {
                    let mut file = String::new();
                    for _ in 0..random(5) {
                        file += ["src/", "app/", "web/", "pay/", "docs/"][random(5)];
                    }
                    files.push(file + "file");
                }
            }
            let tasks: Vec<Vec<&str>> = files
                .iter()
                .map(|files| files.iter().map(String::as_str).collect())
                .collect();
            let topics: BTreeSet<String> = folders(&tasks).into_iter().collect();
            assert!(topics.len() <= MOST + 1, "{topics:?} from {tasks:?}");
        }
    }

    #[test]
    fn folders_of_the_same_name_say_where_they_are() {
        let tasks = vec![
            vec!["web/auth/a"],
            vec!["web/auth/b"],
            vec!["api/auth/a"],
            vec!["api/auth/b"],
            vec!["web/pay/a"],
            vec!["web/pay/b"],
            vec!["api/pay/c"],
            vec!["api/pay/d"],
        ];
        let topics = folders(&tasks);
        assert_eq!(topics[4], "web/pay");
        assert_eq!(topics[6], "api/pay");
    }
}
