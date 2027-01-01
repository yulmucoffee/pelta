//! Which pieces of work are steps of one task. What was said of them tells it alone. Else it takes all
//! that git knows to agree: of the same conversation, on the same part of the project, one begun
//! soon after the other was done, and at mostly the same files. Any one of these holds for work that has nothing in common.

use std::collections::{BTreeSet, HashMap};

const SOON: i64 = 30 * 60;
const DAY: i64 = 24 * 60 * 60;
/// A file that one in so many pieces of work changes tells nothing of what they are about.
const COMMON: usize = 10;
/// In a young project nearly every file would be one of those.
const FEW: usize = 3;

#[derive(Debug, Default)]
pub struct Piece<'a> {
    pub person: Option<&'a str>,
    pub title: &'a str,
    pub goal: &'a str,
    pub topic: &'a str,
    /// The conversations and branches it was done in.
    pub done_in: BTreeSet<&'a str>,
    pub files: BTreeSet<&'a str>,
    pub began: i64,
    pub ended: i64,
}

/// For each the first of its task, where that has more than one. They come in the order they began.
pub fn wholes(pieces: &[Piece]) -> Vec<Option<usize>> {
    let mut changed: HashMap<&str, usize> = HashMap::new();
    for file in pieces.iter().flat_map(|piece| &piece.files) {
        *changed.entry(file).or_default() += 1;
    }
    let most = FEW.max(pieces.len() / COMMON);
    let telling: Vec<BTreeSet<&str>> = pieces
        .iter()
        .map(|piece| {
            let files = piece.files.iter().copied();
            files.filter(|file| changed[file] <= most).collect()
        })
        .collect();
    let mut first: Vec<usize> = (0..pieces.len()).collect();
    for (at, piece) in pieces.iter().enumerate() {
        for before in 0..at {
            let (one, other) = (first[before], first[at]);
            if one != other && is_one(&pieces[before], piece, &telling[before], &telling[at]) {
                let (to, from) = (one.min(other), one.max(other));
                first
                    .iter_mut()
                    .filter(|it| **it == from)
                    .for_each(|it| *it = to);
            }
        }
    }
    let is_more = |of: usize| first.iter().filter(|it| **it == of).count() > 1;
    first.iter().map(|of| is_more(*of).then_some(*of)).collect()
}

fn is_one(before: &Piece, after: &Piece, its: &BTreeSet<&str>, files: &BTreeSet<&str>) -> bool {
    let since = after.began - before.ended;
    if before.person != after.person {
        return false;
    }
    if !before.goal.is_empty() && !after.goal.is_empty() {
        return before.goal == after.goal;
    }
    if let (Some(one), Some(other)) = (version(before.title), version(after.title)) {
        return one == other && since <= DAY;
    }
    let shared = its.intersection(files).count();
    (0..=SOON).contains(&since)
        && before.topic == after.topic
        && !before.done_in.is_disjoint(&after.done_in)
        && shared > 0
        && shared * 2 >= its.len().min(files.len())
}

/// The release that a title is about: it begins or ends with it.
fn version(title: &str) -> Option<&str> {
    let mut words = title.split_whitespace();
    let ends = [words.next(), words.next_back()];
    ends.into_iter().flatten().find_map(|word| {
        let number = word.trim_start_matches('v').trim_end_matches(':');
        let is_number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        let parts = number.split('.');
        (parts.clone().count() > 2 && parts.take(3).all(is_number)).then_some(number)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece<'a>(title: &'a str, at: i64, files: &[&'a str]) -> Piece<'a> {
        Piece {
            title,
            topic: "pay",
            done_in: BTreeSet::from(["talk"]),
            files: files.iter().copied().collect(),
            began: at * 60,
            ended: at * 60 + 600,
            ..Piece::default()
        }
    }

    #[test]
    fn it_takes_everything_to_agree_to_be_one_task() {
        let first = || piece("Round refunds", 0, &["pay.ts", "total.ts"]);
        let next = || piece("Round them down", 20, &["pay.ts"]);
        let whole = |after: Piece| wholes(&[first(), after])[1];
        assert_eq!(whole(next()), Some(0));
        let others = [
            Piece {
                topic: "mail",
                ..next()
            },
            Piece {
                person: Some("Ada"),
                ..next()
            },
            Piece {
                done_in: BTreeSet::from(["other talk"]),
                ..next()
            },
            piece("Round them down", 20, &["mail.ts"]),
            piece("Round them down", 120, &["pay.ts"]),
            piece("Round them down", 5, &["pay.ts"]),
        ];
        assert!(others.into_iter().all(|other| whole(other).is_none()));
    }

    #[test]
    fn what_was_said_goes_before_what_git_tells() {
        let said = |goal, at, files| Piece {
            goal,
            ..piece("", at, files)
        };
        let pieces = [
            said("Round refunds", 0, &["pay.ts"]),
            said("Log payments", 20, &["pay.ts"]),
            said("Round refunds", 900, &["total.ts"]),
        ];
        assert_eq!(wholes(&pieces), [Some(0), None, Some(0)]);
    }

    #[test]
    fn a_release_is_one_task_and_the_next_release_another() {
        let pieces = [
            piece("Version 0.2.5", 0, &["Cargo.toml"]),
            piece("Bring the plugin to 0.2.5", 20, &["plugin.json"]),
            piece("Version 0.2.6", 40, &["Cargo.toml"]),
            piece("v0.2.6: the plugin", 60, &["plugin.json"]),
        ];
        assert_eq!(wholes(&pieces), [Some(0), Some(0), Some(2), Some(2)]);
    }
}
