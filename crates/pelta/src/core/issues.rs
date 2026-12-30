//! The project's issues on GitHub, through the `gh` its person is signed in with. Pelta makes one
//! only where the person said so, and then tells GitHub what became of it: who is at it, and that
//! its change is in the main branch. No hook an agent waits for comes through here.

use super::checkout::Checkout;
use super::courier::{on_github, run};
use super::desk::{self, now, Desk};
use super::git;
use super::ledger::Ledger;
use super::open;
use super::share;
use super::team::Others;
use super::text::one_line;
use super::work::{id_of, Priority, State, Work, GOAL};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(20);
const DAY: i64 = 24 * 60 * 60;
/// How old what is known may be, beside an agent and when it is asked for.
const EVERY: i64 = 10 * 60;
const FRESH: i64 = 60;
const MOST: usize = 50;
const PREFIX: &str = "issue-";
/// Anyone can open an issue in a public repository. These people are of the project.
const OF_THE_PROJECT: &[&str] = &["OWNER", "MEMBER", "COLLABORATOR"];
/// How many of the issues in one prompt are told of.
const MOST_NAMED: usize = 3;
const SPOKEN_OF_AS: &[&str] = &["issue", "이슈"];
const LABELS: &[(&str, Priority)] = &[
    ("urgent", Priority::Urgent),
    ("critical", Priority::Urgent),
    ("high", Priority::Urgent),
    ("p0", Priority::Urgent),
    ("p1", Priority::Urgent),
    ("low", Priority::Low),
];

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Issues {
    /// What the person said about reading them here. Unsaid, they come with sharing.
    pub wanted: Option<bool>,
    me: String,
    me_since: i64,
    place: String,
    pub tried: i64,
    pub trouble: Option<String>,
    pub mine: Vec<Issue>,
    /// Those nobody is at, opened by people of the project.
    pub free: Vec<Issue>,
    /// How far GitHub was told of the issues that work here is linked to.
    told: BTreeMap<String, Told>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub priority: Priority,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "lowercase")]
enum Told {
    Taken,
    Closed,
    /// The work is done, and its issue was not this person's to close.
    Left,
}

/// `#12` would begin a comment in a shell.
pub fn name(number: u64) -> String {
    format!("{PREFIX}{number}")
}

pub fn number(name: &str) -> Option<u64> {
    let digits = name.strip_prefix(PREFIX)?;
    let is_plain = !digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit());
    digits.parse().ok().filter(|_| is_plain)
}

/// What work on an issue goes by here.
pub fn id_of_work(number: u64) -> String {
    id_of(&["issue", &number.to_string()])
}

impl Issues {
    pub fn of(desk: &Desk) -> Issues {
        desk::read(&desk.at.join("issues.json"))
    }

    fn keep(&self, desk: &Desk) -> Result<(), String> {
        desk::write(&desk.at.join("issues.json"), self)
    }

    fn is_read(&self, desk: &Desk) -> bool {
        self.wanted.unwrap_or_else(|| share::is_on(desk))
    }

    /// Without those that work here or a teammate's request is linked to: they are told of as that.
    pub fn not_linked<'a>(
        of: &'a [Issue],
        ledger: &Ledger,
        others: Option<&Others>,
    ) -> Vec<&'a Issue> {
        let is_linked = |issue: &&Issue| {
            ledger.work.iter().any(|work| work.issue == issue.number)
                || others.is_some_and(|others| others.is_asked_as(issue.number))
        };
        of.iter().filter(|issue| !is_linked(issue)).collect()
    }

    /// Those among what is to be done here that the person's words name: the id to start each by, its
    /// number and what it is. What is between them and a teammate is told of as that.
    pub fn named_in(
        &self,
        words: &str,
        ledger: &Ledger,
        others: Option<&Others>,
    ) -> Vec<(String, u64, String)> {
        let is_here = |work: &Work| self.place.is_empty() || work.issue_in == self.place;
        let to_do = |number: u64| {
            if others.is_some_and(|others| others.is_asked_as(number)) {
                return None;
            }
            let of_it = |work: &&Work| work.issue == number && is_here(work);
            if let Some(work) = ledger.work.iter().rfind(of_it) {
                let is_kept = matches!(work.state, State::Later | State::Waiting);
                return (is_kept && !work.is_put_to_a_person())
                    .then(|| (work.id.clone(), number, work.goal.clone()));
            }
            let mut known = self.mine.iter().chain(&self.free);
            let issue = known.find(|issue| issue.number == number)?;
            Some((name(number), number, issue.title.clone()))
        };
        let numbers = numbers_in(words).into_iter();
        numbers.filter_map(to_do).take(MOST_NAMED).collect()
    }

    /// Whether GitHub was told that this work is done. A part of it may be what landed, so its person
    /// hears of that.
    pub fn is_closed(&self, work: &Work) -> bool {
        work.issue_in == self.place && self.told.get(&name_in_full(work)) == Some(&Told::Closed)
    }

    /// A person who never asked for issues is not told that they do not come.
    pub fn trouble_worth_telling(&self) -> Option<&str> {
        let is_asked_for = self.wanted == Some(true) || !self.told.is_empty();
        self.trouble.as_deref().filter(|_| is_asked_for)
    }
}

/// The person's word on whether the issues of this project are read.
pub fn turn(desk: &Desk, is_on: bool) -> Result<Issues, String> {
    desk::make_folder(&desk.at)?;
    let _alone = desk.alone("issues", LIMIT * 4)?;
    let mut issues = Issues {
        wanted: Some(is_on),
        told: Issues::of(desk).told,
        ..Issues::default()
    };
    if is_on {
        exchange_now(desk, &mut issues)?;
    }
    issues.keep(desk)?;
    if !is_on {
        open::forget(desk);
    }
    Ok(issues)
}

pub fn beside(desks: &[Desk]) {
    exchange_where_due(desks, EVERY);
}

/// For a command that shows them.
pub fn refresh(desks: &[Desk]) {
    exchange_where_due(desks, FRESH);
}

fn exchange_where_due(desks: &[Desk], every: i64) {
    std::thread::scope(|scope| {
        for desk in desks {
            scope.spawn(move || exchange(desk, every));
        }
    });
}

fn exchange(desk: &Desk, every: i64) -> Option<()> {
    let issues = Issues::of(desk);
    let is_due = |issues: &Issues| !(0..every).contains(&(now() - issues.tried));
    let has_news = !untold(&desk.ledger(), &issues).is_empty();
    // What is told once more after a failure waits as long as anything else.
    let is_worth_it = match (&issues.trouble, has_news) {
        (None, true) => true,
        (_, has_news) => is_due(&issues) && (has_news || issues.is_read(desk)),
    };
    if !is_worth_it {
        return None;
    }
    let _alone = desk.alone("issues", Duration::ZERO).ok()?;
    let mut issues = Issues::of(desk);
    issues.trouble = exchange_now(desk, &mut issues).err();
    issues.keep(desk).ok()
}

fn exchange_now(desk: &Desk, issues: &mut Issues) -> Result<(), String> {
    issues.tried = now();
    let hub = Hub::of(desk)?;
    if issues.place != hub.place {
        *issues = Issues {
            wanted: issues.wanted,
            place: hub.place.clone(),
            tried: issues.tried,
            told: std::mem::take(&mut issues.told),
            ..Issues::default()
        };
    }
    if issues.me.is_empty() || now() - issues.me_since > DAY {
        issues.me = hub.me()?;
        issues.me_since = now();
    }
    let ledger = desk.ledger();
    for (work, mut told) in untold(&ledger, issues) {
        // One in a repository that this project has moved away from is left as it is.
        let is_here = work.issue_in == hub.place;
        if told == Told::Closed {
            if !is_here || !hub.close(work.issue, &issues.me)? {
                told = Told::Left;
            }
        } else if is_here {
            hub.take(work.issue, &issues.me)?;
        }
        issues.told.insert(name_in_full(work), told);
        issues.keep(desk)?;
    }
    if issues.is_read(desk) {
        issues.mine = hub.open(&issues.me, |_| true)?;
        issues.free = hub.open("none", is_from_the_project)?;
    }
    Ok(())
}

/// The same number in another repository is another issue.
fn name_in_full(work: &Work) -> String {
    format!("{}#{}", work.issue_in, work.issue)
}

/// The numbers in a person's words that may be of issues: `#12`, or `12` where they speak of an issue.
fn numbers_in(words: &str) -> BTreeSet<u64> {
    let words = words.to_lowercase();
    let is_of_issues = SPOKEN_OF_AS.iter().any(|name| words.contains(name));
    words
        .split(|c: char| !(c.is_ascii_alphanumeric() || ".#".contains(c)))
        .filter_map(|word| {
            let word = word.trim_end_matches('.');
            let number = match word.strip_prefix('#') {
                Some(number) => number,
                None if is_of_issues => word.strip_prefix("issue").unwrap_or(word),
                None => return None,
            };
            number.parse().ok()
        })
        .collect()
}

/// What became of linked work that GitHub was not told.
fn untold<'a>(ledger: &'a Ledger, issues: &Issues) -> Vec<(&'a Work, Told)> {
    let news = |work: &'a Work| {
        let now = match work.state {
            State::Working | State::Yours => Told::Taken,
            // An answer may be a no, and a change of the same files someone else's.
            State::Done if work.is_its_own => Told::Closed,
            _ => return None,
        };
        let before = issues.told.get(&name_in_full(work));
        before
            .is_none_or(|before| *before < now)
            .then_some((work, now))
    };
    let may_tell = issues.wanted != Some(false);
    let linked = ledger.work.iter();
    let linked = linked.filter(|work| may_tell && work.issue != 0);
    linked.filter_map(news).collect()
}

/// An open issue, and the repository it is in.
pub struct Found {
    pub number: u64,
    pub title: String,
    pub place: String,
}

/// `None` where no open issue goes by that number.
pub fn look(desk: &Desk, number: u64) -> Result<Option<Found>, String> {
    let hub = Hub::of(desk)?;
    let issue = match hub.look(number) {
        Err(why) if why.contains("HTTP 404") => None,
        issue => issue?,
    };
    Ok(issue.as_ref().and_then(read).map(|issue| Found {
        number,
        title: issue.title,
        place: hub.place,
    }))
}

/// Makes an issue of something kept for later or put to someone.
pub fn make(desk: &Desk, title: &str, priority: Priority) -> Result<Found, String> {
    let hub = Hub::of(desk)?;
    let mut issue = json!({ "title": title });
    if let Some(name) = in_words(priority) {
        match hub.priority_field(priority) {
            Some(field) => issue["issue_field_values"] = json!([field]),
            None => issue["body"] = json!(format!("Priority: {name}")),
        }
    }
    let made = hub.asks("POST", &hub.path("/issues"), Some(&issue))?;
    let number = made["number"]
        .as_u64()
        .ok_or("GitHub did not say which issue it made")?;
    Ok(Found {
        number,
        title: title.to_string(),
        place: hub.place,
    })
}

fn in_words(priority: Priority) -> Option<&'static str> {
    match priority {
        Priority::Urgent => Some("urgent"),
        Priority::Low => Some("low"),
        Priority::Unsaid => None,
    }
}

/// A folder that this project is in.
pub fn checkout_of(desk: &Desk) -> Option<Checkout> {
    let ledger = desk.ledger();
    let mut folders = ledger.work.iter().rev().map(|work| &work.folder);
    folders
        .find_map(|folder| Checkout::around(folder).filter(|_| folder.is_dir()))
        .or_else(|| Checkout::around(&share::folder(desk)?))
        .or_else(|| {
            let here = Checkout::around(&std::env::current_dir().ok()?)?;
            (Desk::of(&here).as_ref() == Some(desk)).then_some(here)
        })
}

/// One repository on GitHub.
pub(super) struct Hub {
    pub(super) place: String,
    /// Where `gh` runs, so that no setting of the repository has a part in it.
    pub(super) nowhere: PathBuf,
}

impl Hub {
    pub(super) fn of(desk: &Desk) -> Result<Hub, String> {
        desk::make_folder(&desk.at)?;
        let checkout = checkout_of(desk).ok_or("the project's folder is gone")?;
        let address =
            git::shared_address(&checkout.folder).ok_or("this repository has no remote")?;
        Ok(Hub {
            place: on_github(&address).ok_or("this repository is not on GitHub")?,
            nowhere: desk.at.clone(),
        })
    }

    pub(super) fn path(&self, rest: &str) -> String {
        format!("repos/{}{rest}", self.place)
    }

    pub(super) fn asks(
        &self,
        how: &str,
        path: &str,
        what: Option<&Value>,
    ) -> Result<Value, String> {
        let mut command = Command::new("gh");
        command
            .args(["api", "--hostname", "github.com", "--method", how, path])
            .current_dir(&self.nowhere)
            .env("GH_PROMPT_DISABLED", "1")
            .env("NO_COLOR", "1");
        let input = match what {
            Some(what) => {
                command.args(["--input", "-"]);
                what.to_string()
            }
            None => String::new(),
        };
        let out = run(&mut command, input.as_bytes(), LIMIT)?;
        serde_json::from_slice(&out).map_err(|_| "GitHub gave no answer that can be read".into())
    }

    pub(super) fn me(&self) -> Result<String, String> {
        let me = self.asks("GET", "user", None)?;
        let login = me["login"].as_str().unwrap_or_default();
        let is_plain = |b: u8| b.is_ascii_alphanumeric() || b"-_[]".contains(&b);
        match !login.is_empty() && login.bytes().all(is_plain) {
            true => Ok(login.to_string()),
            false => Err("`gh` did not say who is signed in".to_string()),
        }
    }

    fn open(&self, assignee: &str, fits: impl Fn(&Value) -> bool) -> Result<Vec<Issue>, String> {
        let path = self.path(&format!(
            "/issues?state=open&assignee={assignee}&per_page=100"
        ));
        let found = self.asks("GET", &path, None)?;
        let found = found.as_array().into_iter().flatten();
        Ok(found
            .filter(|issue| issue.get("pull_request").is_none() && fits(issue))
            .filter_map(read)
            .take(MOST)
            .collect())
    }

    /// The issue, unless it is closed or a pull request, which goes by a number of the same row.
    fn look(&self, number: u64) -> Result<Option<Value>, String> {
        let issue = self.asks("GET", &self.path(&format!("/issues/{number}")), None)?;
        let is_open = issue["state"] == "open" && issue.get("pull_request").is_none();
        Ok(is_open.then_some(issue))
    }

    fn take(&self, number: u64, me: &str) -> Result<(), String> {
        if self.look(number)?.is_none() {
            return Ok(());
        }
        let path = self.path(&format!("/issues/{number}"));
        let who = json!({ "assignees": [me] });
        self.asks("POST", &format!("{path}/assignees"), Some(&who))?;
        // Not every repository has these, and the issue is taken without.
        let _ = self.asks("PATCH", &path, Some(&json!({ "status": "In progress" })));
        Ok(())
    }

    /// Leaves it to whoever has it now.
    fn close(&self, number: u64, me: &str) -> Result<bool, String> {
        let is_mine = |issue: Value| {
            let who = issue["assignees"].as_array().into_iter().flatten();
            let mut who = who.filter_map(|who| who["login"].as_str());
            who.any(|who| who.eq_ignore_ascii_case(me))
        };
        if !self.look(number)?.is_some_and(is_mine) {
            return Ok(false);
        }
        let path = self.path(&format!("/issues/{number}"));
        let how = json!({ "state": "closed", "state_reason": "completed" });
        self.asks("PATCH", &path, Some(&how)).map(|_| true)
    }

    /// The repository's own field for a priority, with the option that says this one.
    fn priority_field(&self, priority: Priority) -> Option<Value> {
        let (owner, _) = self.place.split_once('/')?;
        let fields = self
            .asks("GET", &format!("orgs/{owner}/issue-fields"), None)
            .or_else(|_| match self.me()?.eq_ignore_ascii_case(owner) {
                true => self.asks("GET", "user/issue-fields", None),
                false => Err(String::new()),
            })
            .ok()?;
        let field = fields.as_array()?.iter().find(|field| {
            let name = field["name"].as_str().unwrap_or_default();
            name.eq_ignore_ascii_case("priority") && field["data_type"] == "single_select"
        })?;
        let options = field["options"].as_array()?;
        let names = LABELS.iter().filter(|(_, means)| *means == priority);
        let option = names.into_iter().find_map(|(name, _)| {
            let mut options = options.iter().filter_map(|option| option["name"].as_str());
            options.find(|option| option.eq_ignore_ascii_case(name))
        })?;
        Some(json!({ "field_id": field["id"].as_u64()?, "value": option }))
    }
}

pub(super) fn is_from_the_project(issue: &Value) -> bool {
    issue["author_association"]
        .as_str()
        .is_some_and(|who| OF_THE_PROJECT.contains(&who))
}

fn read(issue: &Value) -> Option<Issue> {
    let fields = issue["issue_field_values"].as_array().into_iter().flatten();
    let mut said = fields
        .filter(|field| field["issue_field_name"] == "Priority")
        .filter_map(|field| field["single_select_option"]["name"].as_str())
        .chain(
            issue["labels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|label| label["name"].as_str()),
        )
        .filter_map(priority_in);
    Some(Issue {
        number: issue["number"].as_u64()?,
        title: one_line(issue["title"].as_str()?, GOAL),
        priority: said.next().unwrap_or_default(),
    })
}

/// Repositories write it as `urgent`, `P1`, `priority: high` or `priority/high`.
fn priority_in(label: &str) -> Option<Priority> {
    let label = label.to_lowercase();
    let word = match label.strip_prefix("priority") {
        Some(rest) => rest.trim_start_matches([':', '/', '-', ' ']),
        None => &label,
    };
    let is_it = |(name, _): &&(&str, Priority)| *name == word;
    LABELS.iter().find(is_it).map(|(_, priority)| *priority)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_issue_goes_by_a_name_a_shell_leaves_alone() {
        assert_eq!(number(&name(12)), Some(12));
        for odd in [
            "12",
            "#12",
            "issue-",
            "issue-0",
            "issue-012",
            "issue-+1",
            "issue-1;x",
        ] {
            assert_eq!(number(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_priority_is_read_from_the_field_or_a_label_and_not_from_other_labels() {
        let said = |labels: &[&str], field: Value| {
            let labels: Vec<Value> = labels.iter().map(|name| json!({ "name": name })).collect();
            let issue =
                json!({"number": 1, "title": "x", "labels": labels, "issue_field_values": field});
            read(&issue).unwrap().priority
        };
        let field = |name: &str, option: &str| json!([{"issue_field_name": name, "single_select_option": {"name": option}}]);
        assert_eq!(
            said(&["bug", "priority: high"], json!([])),
            Priority::Urgent
        );
        assert_eq!(said(&["P1"], Value::Null), Priority::Urgent);
        assert_eq!(said(&["P1"], field("Priority", "Low")), Priority::Low);
        assert_eq!(
            said(&["highlight"], field("Effort", "High")),
            Priority::Unsaid
        );
    }

    #[test]
    fn github_is_told_when_work_begins_and_when_it_is_in_the_main_branch() {
        let work = |issue, state, is_its_own| Work {
            issue,
            state,
            is_its_own,
            issue_in: "laf/shop".to_string(),
            ..Work::default()
        };
        let ledger = Ledger {
            work: vec![
                work(0, State::Working, false),
                work(1, State::Working, false),
                work(2, State::Yours, false),
                work(3, State::Done, true),
                work(4, State::Done, false),
                work(5, State::Later, false),
                work(6, State::Dropped, false),
            ],
            ..Ledger::default()
        };
        let issues = Issues {
            told: ["laf/shop#1", "laf/till#2", "laf/shop#3"]
                .map(|name| (name.to_string(), Told::Taken))
                .into(),
            ..Issues::default()
        };
        let news = untold(&ledger, &issues).into_iter();
        let news: Vec<_> = news.map(|(work, told)| (work.issue, told)).collect();
        assert_eq!(news, [(2, Told::Taken), (3, Told::Closed)]);
    }
}
