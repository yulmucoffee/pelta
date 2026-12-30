//! What became of pull requests on GitHub, for the branches that are not in the main branch. Git
//! does not show that one was closed without being merged: its branch looks as if it still waits.
//!
//! Only branches that GitHub has are asked about, so nothing about this computer is told by asking.

use super::desk::{self, now};
use super::issues::Hub;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

const EVERY: i64 = 10 * 60;
/// One that is over seldom opens again.
const EVERY_WHEN_OVER: i64 = 24 * 60 * 60;
/// How long before or after it was closed what took its place was merged.
const REPLACED_WITHIN: i64 = 60 * 60;
const MOST: usize = 20;
const MOST_FAILURES: usize = 3;
const KEPT: i64 = 90 * 24 * 60 * 60;

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Fate {
    /// Open, or there never was one, or the branch went on after it.
    #[default]
    Open,
    Closed {
        at: i64,
    },
    /// By this pull request, which may be another one that took its place.
    Merged {
        at: i64,
        number: u64,
    },
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
struct Branch {
    /// Its last commit when this was asked. It has to be asked again for another one.
    tip: String,
    asked: i64,
    fate: Fate,
}

/// By repository and branch.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
pub struct Pulls(BTreeMap<String, BTreeMap<String, Branch>>);

/// A branch that seems to wait, in a repository named `owner/name`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Waiting {
    pub place: String,
    pub branch: String,
    pub tip: String,
}

fn file() -> Option<PathBuf> {
    Some(desk::home()?.join("pulls.json"))
}

impl Pulls {
    pub fn known() -> Pulls {
        file().map(|file| desk::read(&file)).unwrap_or_default()
    }

    fn keep(&self) {
        // Without it the same is only asked again.
        let _ = file().map(|file| desk::write(&file, self));
    }

    pub fn fate(&self, of: &Waiting) -> Fate {
        self.of(of)
            .map(|branch| branch.fate.clone())
            .unwrap_or_default()
    }

    fn of(&self, of: &Waiting) -> Option<&Branch> {
        let branch = self.0.get(&of.place)?.get(&of.branch)?;
        (branch.tip == of.tip).then_some(branch)
    }

    /// Those to ask about now.
    pub fn due(&self, mut waiting: Vec<Waiting>) -> Vec<Waiting> {
        waiting.retain(|one| {
            self.of(one).is_none_or(|branch| {
                let every = match branch.fate {
                    Fate::Open => EVERY,
                    _ => EVERY_WHEN_OVER,
                };
                !(0..every).contains(&(now() - branch.asked))
            })
        });
        waiting.truncate(MOST);
        waiting
    }

    /// Asks GitHub, which takes a while. One it has no answer for does not keep the others from
    /// theirs, but after a few it is left alone.
    pub fn ask(&mut self, waiting: &[Waiting]) -> Result<(), String> {
        let mut failures = Vec::new();
        for one in waiting {
            let fate = match ask(one) {
                Ok(fate) => fate,
                Err(why) => {
                    failures.push(why);
                    if failures.len() == MOST_FAILURES {
                        break;
                    }
                    continue;
                }
            };
            let branch = Branch {
                tip: one.tip.clone(),
                asked: now(),
                fate,
            };
            let branches = self.0.entry(one.place.clone()).or_default();
            branches.insert(one.branch.clone(), branch);
        }
        for branches in self.0.values_mut() {
            branches.retain(|_, branch| now() - branch.asked < KEPT);
        }
        self.0.retain(|_, branches| !branches.is_empty());
        self.keep();
        failures.pop().map_or(Ok(()), Err)
    }
}

fn ask(of: &Waiting) -> Result<Fate, String> {
    let nowhere = desk::home().ok_or("there is no home folder")?;
    let hub = Hub {
        place: of.place.clone(),
        nowhere,
    };
    let (owner, _) = of.place.split_once('/').unwrap_or_default();
    let path = format!(
        "/pulls?state=all&head={owner}:{}&per_page=100",
        in_an_address(&of.branch)
    );
    let found = match hub.asks("GET", &hub.path(&path), None) {
        // Not a repository that whoever is signed in can see.
        Err(why) if why.contains("HTTP 404") => return Ok(Fate::Open),
        found => found?,
    };
    let found: Vec<&Value> = found.as_array().into_iter().flatten().collect();
    if found.iter().any(|pull| pull["state"] == "open") {
        return Ok(Fate::Open);
    }
    let last = found
        .into_iter()
        .filter_map(|pull| Some((time(&pull["closed_at"])?, pull)))
        .max_by_key(|(at, _)| *at);
    let Some((at, pull)) = last.filter(|(_, pull)| pull["head"]["sha"] == *of.tip) else {
        return Ok(Fate::Open);
    };
    let number = pull["number"].as_u64().unwrap_or_default();
    if !pull["merged_at"].is_null() {
        return Ok(Fate::Merged { at, number });
    }
    let path = format!("/issues/{number}/timeline?per_page=100");
    let events = hub.asks("GET", &hub.path(&path), None)?;
    let events = events.as_array().into_iter().flatten();
    let instead = events
        .filter(|event| event["event"] == "cross-referenced")
        .map(|event| &event["source"]["issue"])
        .filter(|issue| {
            let place = issue["repository"]["full_name"].as_str();
            place.is_some_and(|place| place.eq_ignore_ascii_case(&of.place))
        })
        .filter_map(|issue| {
            let merged = time(&issue["pull_request"]["merged_at"])?;
            let apart = (merged - at).abs();
            (apart <= REPLACED_WITHIN).then_some((apart, issue["number"].as_u64()?))
        })
        .min();
    Ok(match instead {
        Some((_, number)) => Fate::Merged { at, number },
        None => Fate::Closed { at },
    })
}

fn in_an_address(branch: &str) -> String {
    let mut address = String::new();
    for byte in branch.bytes() {
        match byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            true => address.push(byte as char),
            false => address.push_str(&format!("%{byte:02X}")),
        }
    }
    address
}

/// Seconds since 1970, of a time as GitHub writes it: `2026-12-30T10:13:08Z`.
pub fn time(said: &Value) -> Option<i64> {
    let said = said.as_str()?.strip_suffix('Z')?;
    let parts: Vec<i64> = said
        .split(['-', 'T', ':'])
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let [year, month, day, hour, minute, second] = parts[..] else {
        return None;
    };
    // Counted from March, a year ends with the day that not every one has.
    let (year, month) = match month {
        1 | 2 => (year - 1, month + 9),
        _ => (year, month - 3),
    };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day - 1;
    let since_1970 = days - 719_468;
    Some(((since_1970 * 24 + hour) * 60 + minute) * 60 + second)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_time_is_read_as_github_writes_it() {
        for (said, at) in [
            ("1970-01-01T00:00:00Z", Some(0)),
            ("2000-02-29T12:00:00Z", Some(951_825_600)),
            ("2024-03-01T00:00:00Z", Some(1_709_251_200)),
            ("2026-12-30T10:13:08Z", Some(1_798_625_588)),
            ("yesterday", None),
        ] {
            assert_eq!(time(&json!(said)), at, "{said}");
        }
        assert_eq!(time(&Value::Null), None);
    }

    #[test]
    fn a_branch_is_asked_about_again_when_it_moved_or_after_a_while() {
        let of = |branch: &str, tip: &str| Waiting {
            place: "laf/shop".to_string(),
            branch: branch.to_string(),
            tip: tip.to_string(),
        };
        let known = |tip: &str, ago: i64, fate: Fate| Branch {
            tip: tip.to_string(),
            asked: now() - ago,
            fate,
        };
        let hour = 60 * 60;
        let branches = [
            ("closed", known("a", hour, Fate::Closed { at: 1 })),
            ("moved", known("a", hour, Fate::Closed { at: 1 })),
            ("open", known("a", hour, Fate::Open)),
            ("fresh", known("a", 60, Fate::Open)),
        ];
        let branches = branches.map(|(name, branch)| (name.to_string(), branch));
        let pulls = Pulls([("laf/shop".to_string(), branches.into())].into());
        let waiting = vec![
            of("closed", "a"),
            of("moved", "b"),
            of("open", "a"),
            of("fresh", "a"),
            of("new", "a"),
        ];
        let due = pulls.due(waiting);
        let due: Vec<&str> = due.iter().map(|one| one.branch.as_str()).collect();
        assert_eq!(due, ["moved", "open", "new"]);
        assert_eq!(pulls.fate(&of("closed", "a")), Fate::Closed { at: 1 });
        assert_eq!(pulls.fate(&of("moved", "b")), Fate::Open);
    }
}
