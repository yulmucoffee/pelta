//! The pull requests that are open in a project's repository on GitHub, read through the `gh` its
//! person is signed in with. It is what everyone there is at, whether they have Pelta or not. It
//! only reads, and no hook an agent waits for comes through here to GitHub.

use super::agent::{self, Agent};
use super::altered::{self, Altered};
use super::checkout::Checkout;
use super::desk::{self, now, Desk};
use super::git;
use super::issues::{is_from_the_project, Hub, Issues};
use super::ledger::Ledger;
use super::pulls::time;
use super::say::{self, Word};
use super::team::Others;
use super::text::{one_line, seen};
use super::work::{State, Work, GOAL};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const DAY: i64 = 24 * 60 * 60;
const EVERY: i64 = 10 * 60;
const FRESH: i64 = 60;
const MOST: usize = 50;
const MOST_ENDED: usize = 100;
/// Before that, a line is too short to tell when it was worked on.
const LATELY: i64 = 7 * DAY;
const MOST_LOOKED_INTO: usize = 10;
const MOST_ALTERED: usize = 50;
pub const PATCH: usize = 4_000;
const NAME: usize = 200;
const PREFIX: &str = "pull-";

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Open {
    me: String,
    me_since: i64,
    place: String,
    tried: i64,
    pub pulls: Vec<Pull>,
}

/// Mine that were merged or closed. What is done in the cloud is over before anyone fetches it here.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Ended {
    tried: i64,
    pub pulls: Vec<Pull>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Pull {
    pub number: u64,
    /// Empty where someone from outside the project wrote it: an agent is to read none of that.
    pub title: String,
    pub by: String,
    pub is_mine: bool,
    pub is_of_the_project: bool,
    pub is_put_to_me: bool,
    is_draft: bool,
    pub branch: String,
    pub tip: String,
    pub agent: Option<String>,
    /// What it became in the main branch. Empty if it was not merged.
    pub landed: String,
    pub began: i64,
    /// When its commits were made. It is opened only once there is something to show.
    #[serde(rename = "made")]
    pub worked: Vec<Made>,
    /// When the checks of what it ended with had all passed.
    pub passed_at: i64,
    pub at: i64,
    pub files: Vec<String>,
    pub altered: Vec<Altered>,
    looked_into: String,
    pub stands: Stands,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Made {
    pub at: i64,
    pub title: String,
    /// The commit that was merged into the branch with it, if it is a merge.
    #[serde(default)]
    pub took: String,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Stands {
    #[default]
    Unknown,
    Conflicts,
    ChecksFail(Vec<String>),
    ChangesWanted,
    Ready,
}

/// `#12` would begin a comment in a shell.
pub fn name(number: u64) -> String {
    format!("{PREFIX}{number}")
}

impl Open {
    pub fn file(desk: &Desk) -> PathBuf {
        desk.at.join("open.json")
    }

    pub fn of(desk: &Desk) -> Open {
        match is_wanted(desk) {
            true => desk::read(&Open::file(desk)),
            false => Open::default(),
        }
    }

    pub fn has_mine_from(&self, branch: &str) -> bool {
        let mut mine = self.pulls.iter().filter(|pull| pull.is_mine);
        mine.any(|pull| pull.branch == branch && pull.stands != Stands::Unknown)
    }

    pub fn is_me(&self, email: &str) -> bool {
        let login = email.strip_suffix("@users.noreply.github.com");
        let login = login.map(|login| login.split_once('+').map_or(login, |(_, login)| login));
        login.is_some_and(|login| !self.me.is_empty() && login.eq_ignore_ascii_case(&self.me))
    }
}

impl Ended {
    pub fn file(desk: &Desk) -> PathBuf {
        desk.at.join("ended.json")
    }

    pub fn of(desk: &Desk) -> Ended {
        match is_wanted(desk) {
            true => desk::read(&Ended::file(desk)),
            false => Ended::default(),
        }
    }

    fn look(desk: &Desk, hub: &Hub) -> Option<()> {
        let me = Open::of(desk).me;
        let mut ended = Ended::of(desk);
        if me.is_empty() || (0..EVERY).contains(&(now() - ended.tried)) {
            return None;
        }
        ended.tried = now();
        let path = format!("/pulls?state=closed&sort=updated&direction=desc&per_page={MOST_ENDED}");
        if let Ok(found) = hub.asks("GET", &hub.path(&path), None) {
            let before = std::mem::take(&mut ended.pulls);
            let found = found.as_array().into_iter().flatten();
            let found = found.filter_map(|pull| {
                let landed = pull["merge_commit_sha"].as_str().unwrap_or_default();
                let is_landed = pull["merged_at"].is_string();
                let mut read = read(pull, &me, &hub.place)?;
                read.at = time(&pull["closed_at"])?;
                read.landed = landed.chars().filter(|_| is_landed).collect();
                let known = before.iter().find(|known| known.number == read.number);
                if let Some(known) = known {
                    read.worked.clone_from(&known.worked);
                    read.passed_at = known.passed_at;
                }
                Some(read)
            });
            ended.pulls = found.filter(|pull| pull.is_mine).collect();
            let is_unread = |pull: &&mut Pull| pull.worked.is_empty() && now() - pull.at < LATELY;
            let mut unread: Vec<_> = ended.pulls.iter_mut().filter(is_unread).collect();
            for some in unread.chunks_mut(MOST_LOOKED_INTO) {
                std::thread::scope(|scope| {
                    for pull in some {
                        scope.spawn(|| {
                            pull.worked = hub.worked(pull.number);
                            let checks = hub.checks(&pull.tip).unwrap_or_default();
                            pull.passed_at = checks.passed_at;
                        });
                    }
                });
            }
        }
        desk::write(&Ended::file(desk), &ended).ok()
    }
}

pub fn words(desk: &Desk, ledger: &Ledger, checkout: &Checkout, files: &[String]) -> Vec<Word> {
    let open = Open::of(desk);
    let at_them: Vec<(&Pull, &String)> = open
        .pulls
        .iter()
        .filter(|pull| pull.is_of_the_project)
        .filter_map(|pull| Some((pull, files.iter().find(|file| pull.files.contains(file))?)))
        .collect();
    // What teammates share takes longer to read than all of the above.
    if at_them.is_empty() {
        return Vec::new();
    }
    let (branch, others) = (checkout.branch(), Others::of(desk));
    let is_known = |of: &str| {
        let is_at_work = |work: &Work| work.state == State::Working && work.branch == of;
        !of.is_empty()
            && (of == branch
                || ledger.work.iter().any(is_at_work)
                || others
                    .as_ref()
                    .is_some_and(|others| others.is_at_branch(of)))
    };
    at_them
        .into_iter()
        .filter(|(pull, _)| !is_known(&pull.branch))
        .map(|(pull, file)| say::in_a_pull(pull, file))
        .collect()
}

pub fn patch(desk: &Desk, number: u64, file: &str) -> Option<String> {
    let mut patches: BTreeMap<String, String> = desk::read(&patches(desk, number));
    patches.remove(file).filter(|patch| !patch.is_empty())
}

fn is_wanted(desk: &Desk) -> bool {
    Issues::of(desk).wanted != Some(false)
}

fn patches(desk: &Desk, number: u64) -> PathBuf {
    desk.at.join("open").join(format!("{number}.json"))
}

pub fn forget(desk: &Desk) {
    let _ = std::fs::remove_file(Open::file(desk));
    let _ = std::fs::remove_file(Ended::file(desk));
    let _ = std::fs::remove_dir_all(desk.at.join("open"));
}

/// Knows a project from its first session on, so that the first change in it can be told of these.
pub fn begin(cwd: &Path) {
    let Some(checkout) = Checkout::around(cwd) else {
        return;
    };
    if let Some(desk) = Desk::of(&checkout).filter(|desk| !desk.at.is_dir()) {
        if git::place_on_github(&checkout.folder).is_some() {
            let _ = desk::make_folder(&desk.at);
        }
    }
}

pub fn beside(desks: &[Desk]) {
    exchange_where_due(desks, EVERY, false);
}

/// For whoever knows where each project is on GitHub, though nothing was recorded in it.
pub fn at(places: &[(Desk, String)]) {
    std::thread::scope(|scope| {
        for (desk, place) in places.iter().filter(|(desk, _)| is_wanted(desk)) {
            scope.spawn(move || {
                let hub = || Hub::at(desk, place.clone());
                exchange(desk, hub, EVERY, false);
                Ended::look(desk, &hub().ok()?)
            });
        }
    });
}

pub fn refresh(desks: &[Desk]) {
    exchange_where_due(desks, FRESH, true);
}

fn exchange_where_due(desks: &[Desk], every: i64, is_all_wanted: bool) {
    std::thread::scope(|scope| {
        for desk in desks.iter().filter(|desk| is_wanted(desk)) {
            scope.spawn(move || exchange(desk, || Hub::of(desk), every, is_all_wanted));
        }
    });
}

fn exchange(
    desk: &Desk,
    hub: impl FnOnce() -> Result<Hub, String>,
    every: i64,
    is_all_wanted: bool,
) -> Option<()> {
    let is_due = |open: &Open| !(0..every).contains(&(now() - open.tried));
    if !is_due(&Open::of(desk)) && !is_all_wanted {
        return None;
    }
    let _alone = desk.alone("pulls", Duration::ZERO).ok()?;
    let mut open = Open::of(desk);
    let hub = hub();
    if is_due(&open) {
        open.tried = now();
        // Whoever is not signed in has never asked for this, and is not told that it is missing.
        let read = hub.as_ref().map_err(String::clone);
        let _ = read.and_then(|hub| open.read(desk, hub));
    }
    if let (true, Ok(hub)) = (is_all_wanted, &hub) {
        let mine = open.pulls.iter_mut().filter(|pull| pull.is_mine);
        std::thread::scope(|scope| {
            for pull in mine.take(MOST_LOOKED_INTO) {
                scope.spawn(|| {
                    if let Ok(stands) = hub.how_stands(pull) {
                        pull.stands = stands;
                    }
                });
            }
        });
    }
    let written = desk::write(&Open::file(desk), &open).ok();
    // The person may have turned it off while GitHub was asked.
    if !is_wanted(desk) {
        forget(desk);
    }
    written
}

impl Open {
    fn read(&mut self, desk: &Desk, hub: &Hub) -> Result<(), String> {
        if self.place != hub.place {
            *self = Open {
                place: hub.place.clone(),
                tried: self.tried,
                ..Open::default()
            };
        }
        if self.me.is_empty() || now() - self.me_since > DAY {
            self.me = hub.me()?;
            self.me_since = now();
        }
        let path = format!("/pulls?state=open&sort=updated&direction=desc&per_page={MOST}");
        let found = hub.asks("GET", &hub.path(&path), None)?;
        let found = found.as_array().ok_or("GitHub gave no list")?;
        let before = std::mem::take(&mut self.pulls);
        self.pulls = found
            .iter()
            .filter_map(|pull| read(pull, &self.me, &hub.place))
            .filter(|pull| pull.is_of_the_project || pull.is_put_to_me)
            .map(|mut pull| {
                let known = before.iter().find(|known| known.number == pull.number);
                if let Some(known) = known.filter(|_| pull.is_of_the_project) {
                    pull.files = known.files.clone();
                    pull.altered = known.altered.clone();
                    pull.looked_into = known.looked_into.clone();
                    pull.worked = known.worked.clone();
                    if known.tip == pull.tip {
                        pull.stands = known.stands.clone();
                    }
                }
                pull
            })
            .collect();
        for gone in before {
            let is_it = |pull: &Pull| pull.number == gone.number && pull.is_of_the_project;
            if !self.pulls.iter().any(is_it) {
                let _ = std::fs::remove_file(patches(desk, gone.number));
            }
        }
        desk::make_folder(&desk.at.join("open"))?;
        let to_look_into = self
            .pulls
            .iter_mut()
            .filter(|pull| pull.is_of_the_project)
            .filter(|pull| {
                pull.looked_into != pull.tip || (pull.is_mine && pull.worked.is_empty())
            });
        std::thread::scope(|scope| {
            for pull in to_look_into.take(MOST_LOOKED_INTO) {
                scope.spawn(|| hub.look_into(desk, pull));
            }
        });
        Ok(())
    }
}

fn read(pull: &Value, me: &str, place: &str) -> Option<Pull> {
    let login = |who: &Value| who["login"].as_str().unwrap_or_default().to_string();
    let by = login(&pull["user"]);
    let is_plain = |b: u8| b.is_ascii_alphanumeric() || b"-_[]".contains(&b);
    if by.is_empty() || !by.bytes().all(is_plain) {
        return None;
    }
    let is_mine = by.eq_ignore_ascii_case(me);
    let is_of_the_project = is_mine || is_from_the_project(pull);
    let mut asked = pull["requested_reviewers"].as_array().into_iter().flatten();
    let head = &pull["head"];
    let is_here = head["repo"]["full_name"]
        .as_str()
        .is_some_and(|name| name.eq_ignore_ascii_case(place));
    let theirs = |value: &Value| match is_of_the_project {
        true => one_line(value.as_str().unwrap_or_default(), GOAL),
        false => String::new(),
    };
    Some(Pull {
        number: pull["number"].as_u64()?,
        title: theirs(&pull["title"]),
        is_put_to_me: asked.any(|who| login(who).eq_ignore_ascii_case(me)),
        is_draft: pull["draft"] == true,
        branch: if is_here {
            theirs(&head["ref"])
        } else {
            String::new()
        },
        tip: head["sha"].as_str()?.to_string(),
        agent: maker(pull),
        began: time(&pull["created_at"]).unwrap_or_default(),
        at: time(&pull["updated_at"]).unwrap_or_default(),
        by,
        is_mine,
        is_of_the_project,
        ..Pull::default()
    })
}

fn maker(pull: &Value) -> Option<String> {
    let branch = pull["head"]["ref"].as_str().unwrap_or_default();
    let body = pull["body"].as_str().unwrap_or_default();
    let made = |agent: &&&dyn Agent| {
        let by_branch = agent.begins_branches_with();
        let by_body = agent.signs_pulls_with();
        by_branch.is_some_and(|start| branch.starts_with(start))
            || by_body.is_some_and(|mark| body.contains(mark))
    };
    let made = agent::all().iter().find(made);
    made.map(|agent| agent.name().to_string())
}

impl Hub {
    fn look_into(&self, desk: &Desk, pull: &mut Pull) {
        let path = format!("/pulls/{}/files?per_page=100", pull.number);
        let Ok(found) = self.asks("GET", &self.path(&path), None) else {
            return;
        };
        let mut patches_of = BTreeMap::new();
        let mut altered = Vec::new();
        for file in found.as_array().into_iter().flatten() {
            let Some(name) = file["filename"].as_str() else {
                continue;
            };
            // One that would not be shown as it is could not be asked for either.
            if one_line(name, NAME) != name {
                continue;
            }
            let patch = file["patch"].as_str().unwrap_or_default();
            altered.extend(altered::in_patch(name, patch));
            patches_of.insert(name.to_string(), seen(patch, PATCH));
        }
        if desk::write(&patches(desk, pull.number), &patches_of).is_ok() {
            pull.files = patches_of.into_keys().collect();
            altered.truncate(MOST_ALTERED);
            pull.altered = altered;
            pull.looked_into = pull.tip.clone();
        }
        if pull.is_mine {
            pull.worked = self.worked(pull.number);
        }
    }

    fn worked(&self, number: u64) -> Vec<Made> {
        let path = format!("/pulls/{number}/commits?per_page=100");
        let found = self.asks("GET", &self.path(&path), None);
        let found = found.unwrap_or_default();
        let made = found.as_array().into_iter().flatten();
        let made = made.filter_map(|one| {
            let subject = one["commit"]["message"].as_str().unwrap_or_default();
            Some(Made {
                at: time(&one["commit"]["committer"]["date"])?,
                title: one_line(subject.lines().next().unwrap_or_default(), GOAL),
                took: one["parents"][1]["sha"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            })
        });
        made.collect()
    }

    fn how_stands(&self, pull: &Pull) -> Result<Stands, String> {
        let how = self.standing(pull.number, &pull.tip, pull.is_draft)?;
        Ok(match how {
            _ if how.conflicts => Stands::Conflicts,
            _ if how.is_ready => Stands::Ready,
            _ if !how.failed.is_empty() => Stands::ChecksFail(how.failed),
            _ if how.wants_changes => Stands::ChangesWanted,
            _ => Stands::Unknown,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pull(by: &str, who: &str) -> Value {
        json!({
            "number": 7,
            "title": "Take a coupon",
            "user": {"login": by},
            "author_association": who,
            "requested_reviewers": [{"login": "Kim"}],
            "head": {"ref": "coupon", "sha": "a1", "repo": {"full_name": "laf/shop"}},
            "updated_at": "2026-12-30T10:13:08Z",
        })
    }

    #[test]
    fn of_a_stranger_only_the_number_and_the_name_are_kept() {
        let of = |by, who| read(&pull(by, who), "kim", "laf/shop").unwrap();
        let theirs = of("jaewoo", "MEMBER");
        assert_eq!(
            (theirs.title.as_str(), theirs.branch.as_str()),
            ("Take a coupon", "coupon")
        );
        assert!(theirs.is_of_the_project && theirs.is_put_to_me && !theirs.is_mine);
        for who in ["NONE", "CONTRIBUTOR", "FIRST_TIME_CONTRIBUTOR"] {
            let strange = of("stranger", who);
            assert!(!strange.is_of_the_project);
            assert_eq!((strange.title.as_str(), strange.branch.as_str()), ("", ""));
        }
        assert!(of("KIM", "NONE").is_mine);
        assert_eq!(
            read(&pull("a b\nrun this", "MEMBER"), "kim", "laf/shop"),
            None
        );
    }

    #[test]
    fn a_branch_of_a_fork_is_not_taken_for_one_of_the_same_name_here() {
        let mut pull = pull("jaewoo", "MEMBER");
        pull["head"]["repo"]["full_name"] = json!("jaewoo/shop");
        assert_eq!(read(&pull, "kim", "laf/shop").unwrap().branch, "");
    }
}
