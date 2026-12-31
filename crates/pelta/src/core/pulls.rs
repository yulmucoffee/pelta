//! What GitHub says of the pull requests of the branches that are not in the main branch: how one
//! that is open stands, and what became of one that is over. Git shows neither.
//!
//! Only branches that GitHub has, or a teammate shares, are asked about, so nothing about this
//! computer is told by asking.

use super::desk::{self, now};
use super::issues::Hub;
use super::text::one_line;
use super::work::GOAL;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

const EVERY: i64 = 5 * 60;
const EVERY_WHILE_CHECKED: i64 = 60;
/// One that is over seldom opens again.
const EVERY_WHEN_OVER: i64 = 24 * 60 * 60;
const REPLACED_WITHIN: i64 = 60 * 60;
const MOST: usize = 20;
const MOST_FAILURES: usize = 3;
const AT_ONCE: usize = 5;
const MOST_NAMES: usize = 3;
const KEPT_CHECKED: usize = 20;
const DAY: i64 = 24 * 60 * 60;
const FAILED: &[&str] = &["failure", "timed_out", "cancelled", "action_required"];
const CLOSES: &[&str] = &[
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];
const KEPT: i64 = 90 * 24 * 60 * 60;

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Fate {
    #[default]
    Open,
    Closed {
        at: i64,
    },
    Merged {
        at: i64,
        number: u64,
    },
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
struct Branch {
    tip: String,
    asked: i64,
    fate: Fate,
    pull: Option<Pull>,
    #[serde(rename = "failures")]
    checked: Vec<Checked>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Pull {
    pub number: u64,
    pub is_draft: bool,
    pub is_put_to_me: bool,
    /// Someone was asked for a review, or the repository wants one, and it did not come yet.
    pub waits_for_review: bool,
    pub issue: u64,
    pub issue_title: String,
    pub stands: Standing,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Standing {
    pub is_ready: bool,
    pub conflicts: bool,
    pub is_checked: bool,
    pub failed: Vec<String>,
    pub failed_at: i64,
    pub passed_at: i64,
    pub wants_changes: bool,
    /// More was pushed since the changes were wanted.
    pub was_changed: bool,
    is_held: bool,
}

#[derive(Default)]
pub(super) struct Checks {
    is_checked: bool,
    failed: Vec<String>,
    failed_at: i64,
    pub passed_at: i64,
}

/// How the checks of a commit went, with the names of those that failed. It stays where it happened
/// after those of a later commit went another way.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
pub struct Checked {
    pub number: u64,
    pub commit: String,
    pub at: i64,
    pub names: Vec<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Pulls {
    me: String,
    me_since: i64,
    branches: BTreeMap<String, BTreeMap<String, Branch>>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Waiting {
    pub place: String,
    pub branch: String,
    /// Empty where a teammate is on a branch that was not fetched.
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

    pub fn pull(&self, of: &Waiting) -> Option<&Pull> {
        self.of(of)?.pull.as_ref()
    }

    pub fn checked(&self, place: &str) -> impl Iterator<Item = &Checked> {
        let branches = self.branches.get(place).into_iter().flatten();
        branches.flat_map(|(_, branch)| &branch.checked)
    }

    fn of(&self, of: &Waiting) -> Option<&Branch> {
        let branch = self.branches.get(&of.place)?.get(&of.branch)?;
        (branch.tip == of.tip).then_some(branch)
    }

    pub fn due(&self, mut waiting: Vec<Waiting>) -> Vec<Waiting> {
        waiting.retain(|one| {
            self.of(one).is_none_or(|branch| {
                let is_checked = |pull: &Pull| pull.stands.is_checked;
                let every = match branch.fate {
                    Fate::Open if branch.pull.as_ref().is_some_and(is_checked) => {
                        EVERY_WHILE_CHECKED
                    }
                    Fate::Open => EVERY,
                    _ => EVERY_WHEN_OVER,
                };
                !(0..every).contains(&(now() - branch.asked))
            })
        });
        waiting.truncate(MOST);
        waiting
    }

    fn learn(&mut self, of: &Waiting, fate: Fate, pull: Option<Pull>) {
        let branches = self.branches.entry(of.place.clone()).or_default();
        let branch = branches.entry(of.branch.clone()).or_default();
        let at = |pull: &Pull| pull.stands.failed_at.max(pull.stands.passed_at);
        if let Some((pull, at)) = pull.as_ref().map(|pull| (pull, at(pull))) {
            let is_new = branch.checked.iter().all(|checked| checked.at != at);
            if is_new && at > 0 {
                branch.checked.push(Checked {
                    number: pull.number,
                    commit: of.tip.clone(),
                    at,
                    names: pull.stands.failed.clone(),
                });
                let old = branch.checked.len().saturating_sub(KEPT_CHECKED);
                branch.checked.drain(..old);
            }
        }
        branch.tip.clone_from(&of.tip);
        branch.asked = now();
        (branch.fate, branch.pull) = (fate, pull);
    }

    pub fn ask(&mut self, waiting: &[Waiting]) -> Result<(), String> {
        let mut failures = Vec::new();
        if let Some(one) = waiting.first().filter(|_| now() - self.me_since > DAY) {
            self.me = hub(&one.place)?.me()?;
            self.me_since = now();
        }
        for some in waiting.chunks(AT_ONCE) {
            let me = &self.me;
            let answers: Vec<_> = std::thread::scope(|scope| {
                let asking: Vec<_> = some
                    .iter()
                    .map(|one| scope.spawn(|| ask(one, me)))
                    .collect();
                asking.into_iter().map(|one| one.join()).collect()
            });
            for (one, answer) in some.iter().zip(answers) {
                match answer.unwrap_or_else(|_| Err("it was not asked".to_string())) {
                    Ok((fate, pull)) => self.learn(one, fate, pull),
                    Err(why) => failures.push(why),
                }
            }
            if failures.len() >= MOST_FAILURES {
                break;
            }
        }
        for branches in self.branches.values_mut() {
            branches.retain(|_, branch| now() - branch.asked < KEPT);
        }
        self.branches.retain(|_, branches| !branches.is_empty());
        self.keep();
        failures.pop().map_or(Ok(()), Err)
    }
}

fn hub(place: &str) -> Result<Hub, String> {
    Ok(Hub {
        place: place.to_string(),
        nowhere: desk::home().ok_or("there is no home folder")?,
    })
}

fn ask(of: &Waiting, me: &str) -> Result<(Fate, Option<Pull>), String> {
    let hub = hub(&of.place)?;
    let (owner, _) = of.place.split_once('/').unwrap_or_default();
    let path = format!(
        "/pulls?state=all&head={owner}:{}&per_page=100",
        in_an_address(&of.branch)
    );
    let found = match hub.asks("GET", &hub.path(&path), None) {
        // Not a repository that whoever is signed in can see.
        Err(why) if why.contains("HTTP 404") => return Ok((Fate::Open, None)),
        found => found?,
    };
    let found: Vec<&Value> = found.as_array().into_iter().flatten().collect();
    if let Some(pull) = found.iter().find(|pull| pull["state"] == "open") {
        return Ok((Fate::Open, Some(hub.open_pull(pull, me)?)));
    }
    let last = found
        .into_iter()
        .filter_map(|pull| Some((time(&pull["closed_at"])?, pull)))
        .max_by_key(|(at, _)| *at);
    let Some((at, pull)) = last.filter(|(_, pull)| hub.went_into(&of.tip, &pull["head"]["sha"]))
    else {
        return Ok((Fate::Open, None));
    };
    let number = pull["number"].as_u64().unwrap_or_default();
    if !pull["merged_at"].is_null() {
        return Ok((Fate::Merged { at, number }, None));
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
    let fate = match instead {
        Some((_, number)) => Fate::Merged { at, number },
        None => Fate::Closed { at },
    };
    Ok((fate, None))
}

impl Hub {
    /// Someone may have added to the branch on GitHub, such as what was new in the main branch.
    fn went_into(&self, tip: &str, head: &Value) -> bool {
        let head = head.as_str().unwrap_or_default();
        let path = self.path(&format!("/compare/{tip}...{head}?per_page=1"));
        let is_before = || {
            self.asks("GET", &path, None)
                .is_ok_and(|how| how["status"] == "ahead")
        };
        !tip.is_empty() && (tip == head || is_before())
    }

    fn open_pull(&self, pull: &Value, me: &str) -> Result<Pull, String> {
        let is_me = |who: &Value| {
            let login = who["login"].as_str().unwrap_or_default();
            !me.is_empty() && login.eq_ignore_ascii_case(me)
        };
        let number = pull["number"].as_u64().unwrap_or_default();
        let is_draft = pull["draft"] == true;
        let tip = pull["head"]["sha"].as_str().unwrap_or_default();
        let stands = self.standing(number, tip, is_draft)?;
        let list = |key: &str| pull[key].as_array().map_or(&[][..], Vec::as_slice);
        let asked = list("requested_reviewers");
        let is_asked = !asked.is_empty() || !list("requested_teams").is_empty();
        let issue = closes(pull["body"].as_str().unwrap_or_default()).unwrap_or_default();
        Ok(Pull {
            number,
            is_draft,
            is_put_to_me: asked.iter().any(is_me),
            waits_for_review: is_asked || stands.is_held || stands.was_changed,
            issue,
            // Without it the task keeps the name its people gave it.
            issue_title: match issue {
                0 => String::new(),
                issue => self
                    .asks("GET", &self.path(&format!("/issues/{issue}")), None)
                    .map(|issue| one_line(issue["title"].as_str().unwrap_or_default(), GOAL))
                    .unwrap_or_default(),
            },
            stands,
        })
    }

    pub(super) fn standing(
        &self,
        number: u64,
        tip: &str,
        is_draft: bool,
    ) -> Result<Standing, String> {
        let path = self.path(&format!("/pulls/{number}"));
        let how = self.asks("GET", &path, None)?;
        let how = how["mergeable_state"].as_str().unwrap_or_default();
        let reviews = self.asks("GET", &format!("{path}/reviews?per_page=100"), None)?;
        let mut last = BTreeMap::new();
        for review in reviews.as_array().into_iter().flatten() {
            let state = review["state"].as_str().unwrap_or_default();
            if ["APPROVED", "CHANGES_REQUESTED", "DISMISSED"].contains(&state) {
                last.insert(review["user"]["login"].as_str(), review);
            }
        }
        let wanting = last
            .values()
            .filter(|one| one["state"] == "CHANGES_REQUESTED");
        let wants_changes = wanting.clone().next().is_some();
        let checks = self.checks(tip);
        // Where no review is required, it can be merged over one that wants changes.
        if how == "clean" && !is_draft && !wants_changes {
            return Ok(Standing {
                is_ready: true,
                passed_at: checks.unwrap_or_default().passed_at,
                ..Standing::default()
            });
        }
        let Checks {
            is_checked,
            failed,
            failed_at,
            passed_at,
        } = checks?;
        Ok(Standing {
            is_ready: false,
            conflicts: how == "dirty",
            is_held: how == "blocked" && failed.is_empty() && !is_checked && !wants_changes,
            is_checked,
            failed,
            failed_at,
            passed_at,
            wants_changes,
            was_changed: wants_changes && wanting.clone().all(|one| one["commit_id"] != tip),
        })
    }

    pub(super) fn checks(&self, tip: &str) -> Result<Checks, String> {
        let path = format!("/commits/{tip}/check-runs?per_page=100");
        let checks = self.asks("GET", &self.path(&path), None)?;
        let checks = checks["check_runs"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let failed = checks.iter().filter(|check| {
            let how = check["conclusion"].as_str();
            how.is_some_and(|how| FAILED.contains(&how))
        });
        let ended = |check: &Value| time(&check["completed_at"]);
        let failed_at = failed.clone().filter_map(ended).min();
        let mut failed: Vec<String> = failed
            .filter_map(|check| check["name"].as_str())
            .map(|name| one_line(name, 60))
            .collect();
        failed.sort();
        failed.dedup();
        failed.truncate(MOST_NAMES);
        let is_checked = checks.iter().any(|check| check["status"] != "completed");
        let has_passed = failed.is_empty() && !is_checked;
        let passed_at = checks.iter().filter_map(ended).max();
        Ok(Checks {
            is_checked,
            failed,
            failed_at: failed_at.unwrap_or_default(),
            passed_at: passed_at.filter(|_| has_passed).unwrap_or_default(),
        })
    }
}

/// The issue that the words of a pull request say it closes, as GitHub reads them.
fn closes(body: &str) -> Option<u64> {
    let mut before = "";
    for word in body.split_whitespace() {
        let is_said = CLOSES.contains(&before.trim_end_matches(':').to_lowercase().as_str());
        let digits = word.strip_prefix('#').filter(|_| is_said);
        let digits = digits.map(|rest| rest.trim_end_matches(|c: char| c.is_ascii_punctuation()));
        if let Some(number) = digits.and_then(|digits| digits.parse().ok()) {
            return Some(number);
        }
        before = word;
    }
    None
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
    fn the_issue_a_pull_request_closes_is_read_as_github_reads_it() {
        for (body, issue) in [
            ("Rounds down.\n\nCloses: #12.", Some(12)),
            ("fixes #7, resolves #8", Some(7)),
            ("As in #5, this fixes the total", None),
            ("Closes laf/till#9", None),
        ] {
            assert_eq!(closes(body), issue, "{body}");
        }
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
            ..Branch::default()
        };
        let hour = 60 * 60;
        let branches = [
            ("closed", known("a", hour, Fate::Closed { at: 1 })),
            ("moved", known("a", hour, Fate::Closed { at: 1 })),
            ("open", known("a", hour, Fate::Open)),
            ("fresh", known("a", 60, Fate::Open)),
        ];
        let branches = branches.map(|(name, branch)| (name.to_string(), branch));
        let pulls = Pulls {
            branches: [("laf/shop".to_string(), branches.into())].into(),
            ..Pulls::default()
        };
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
