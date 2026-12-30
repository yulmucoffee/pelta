//! The pull requests that are open in a project's repository on GitHub, read through the `gh` its
//! person is signed in with. It is what everyone there is at, whether they have Pelta or not. It
//! only reads, and no hook an agent waits for comes through here to GitHub.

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
/// How old what is known may be, beside an agent and when it is asked for.
const EVERY: i64 = 10 * 60;
const FRESH: i64 = 60;
/// The ones that changed last, as many as one answer of GitHub's holds here.
const MOST: usize = 50;
/// How many are looked into at a time. The rest have their turn the next time.
const MOST_LOOKED_INTO: usize = 10;
/// How much is kept of how one changes a file.
pub const PATCH: usize = 4_000;
const NAME: usize = 200;
const CHECKS: usize = 3;
const PREFIX: &str = "pull-";
const FAILED: &[&str] = &["failure", "timed_out", "cancelled", "action_required"];

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Open {
    me: String,
    me_since: i64,
    place: String,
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
    /// Empty where it is a branch of another repository.
    pub branch: String,
    tip: String,
    pub at: i64,
    pub files: Vec<String>,
    /// The commit that `files` are of.
    looked_into: String,
    pub stands: Stands,
}

/// What keeps a pull request of the person's own from the main branch.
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
    /// Nothing where the person does not want GitHub read here.
    pub fn of(desk: &Desk) -> Open {
        match is_wanted(desk) {
            true => desk::read(&desk.at.join("open.json")),
            false => Open::default(),
        }
    }

    pub fn has_mine_from(&self, branch: &str) -> bool {
        let mut mine = self.pulls.iter().filter(|pull| pull.is_mine);
        mine.any(|pull| pull.branch == branch && pull.stands != Stands::Unknown)
    }

    /// Whether this is the email GitHub signs with where it merges for the person.
    pub fn is_me(&self, email: &str) -> bool {
        let login = email.strip_suffix("@users.noreply.github.com");
        let login = login.map(|login| login.split_once('+').map_or(login, |(_, login)| login));
        login.is_some_and(|login| !self.me.is_empty() && login.eq_ignore_ascii_case(&self.me))
    }
}

/// The open pull requests that change one of these files too, each with what a session is told of it.
/// Work that is told of in another way is left to that.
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

/// How a pull request changes a file. `None` where that is not known here.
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

/// Forgets all of it, once the person does not want GitHub read here.
pub fn forget(desk: &Desk) {
    let _ = std::fs::remove_file(desk.at.join("open.json"));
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

/// For a command that shows them, with how the person's own stand.
pub fn refresh(desks: &[Desk]) {
    exchange_where_due(desks, FRESH, true);
}

fn exchange_where_due(desks: &[Desk], every: i64, is_all_wanted: bool) {
    std::thread::scope(|scope| {
        for desk in desks.iter().filter(|desk| is_wanted(desk)) {
            scope.spawn(move || exchange(desk, every, is_all_wanted));
        }
    });
}

fn exchange(desk: &Desk, every: i64, is_all_wanted: bool) -> Option<()> {
    let is_due = |open: &Open| !(0..every).contains(&(now() - open.tried));
    if !is_due(&Open::of(desk)) && !is_all_wanted {
        return None;
    }
    let _alone = desk.alone("pulls", Duration::ZERO).ok()?;
    let mut open = Open::of(desk);
    let hub = Hub::of(desk);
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
    let written = desk::write(&desk.at.join("open.json"), &open).ok();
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
                    pull.looked_into = known.looked_into.clone();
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
            .filter(|pull| pull.is_of_the_project && pull.looked_into != pull.tip);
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
        at: time(&pull["updated_at"]).unwrap_or_default(),
        by,
        is_mine,
        is_of_the_project,
        ..Pull::default()
    })
}

impl Hub {
    fn look_into(&self, desk: &Desk, pull: &mut Pull) {
        let path = format!("/pulls/{}/files?per_page=100", pull.number);
        let Ok(found) = self.asks("GET", &self.path(&path), None) else {
            return;
        };
        let mut patches_of = BTreeMap::new();
        for file in found.as_array().into_iter().flatten() {
            let Some(name) = file["filename"].as_str() else {
                continue;
            };
            // One that would not be shown as it is could not be asked for either.
            if one_line(name, NAME) != name {
                continue;
            }
            let patch = file["patch"].as_str().unwrap_or_default();
            patches_of.insert(name.to_string(), seen(patch, PATCH));
        }
        if desk::write(&patches(desk, pull.number), &patches_of).is_ok() {
            pull.files = patches_of.into_keys().collect();
            pull.looked_into = pull.tip.clone();
        }
    }

    fn how_stands(&self, pull: &Pull) -> Result<Stands, String> {
        let path = self.path(&format!("/pulls/{}", pull.number));
        let how = self.asks("GET", &path, None)?;
        let how = how["mergeable_state"].as_str().unwrap_or_default();
        if how == "dirty" {
            return Ok(Stands::Conflicts);
        }
        if how == "clean" && !pull.is_draft {
            return Ok(Stands::Ready);
        }
        let checks = format!("/commits/{}/check-runs?per_page=100", pull.tip);
        let checks = self.asks("GET", &self.path(&checks), None)?;
        let checks = checks["check_runs"].as_array().into_iter().flatten();
        let mut failed: Vec<String> = checks
            .filter(|check| {
                let how = check["conclusion"].as_str();
                how.is_some_and(|how| FAILED.contains(&how))
            })
            .filter_map(|check| check["name"].as_str())
            .map(|name| one_line(name, 60))
            .collect();
        if !failed.is_empty() {
            failed.sort();
            failed.dedup();
            failed.truncate(CHECKS);
            return Ok(Stands::ChecksFail(failed));
        }
        let reviews = self.asks("GET", &format!("{path}/reviews?per_page=100"), None)?;
        let mut last = BTreeMap::new();
        for review in reviews.as_array().into_iter().flatten() {
            let state = review["state"].as_str().unwrap_or_default();
            if ["APPROVED", "CHANGES_REQUESTED", "DISMISSED"].contains(&state) {
                last.insert(review["user"]["login"].as_str(), state);
            }
        }
        Ok(
            match last.values().any(|state| *state == "CHANGES_REQUESTED") {
                true => Stands::ChangesWanted,
                false => Stands::Unknown,
            },
        )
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
