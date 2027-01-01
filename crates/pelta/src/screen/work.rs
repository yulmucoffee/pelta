use super::told::{self, Did, Job, Mate, Records, Stage, Step, Told};
use super::topics::Topics;
use super::whole::{wholes, Piece};
use crate::core::agent;
use crate::core::git;
use crate::core::open;
use crate::core::person::Tongue;
use crate::core::pulls::{Fate, Pull, Pulls, Waiting};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const TASKS: i64 = 93 * DAY;
const YEAR: i64 = 366 * DAY;
const WAITS: i64 = 7 * DAY;
const REST: i64 = 2 * HOUR;
const SAME: f64 = 0.6;
const LOG: usize = 200;
/// How long it is told step by step what was done. Nobody looks closer than at a day after that.
const STEPS: i64 = 14 * DAY;
/// How many commits back it is looked for what work was begun from.
const FAR: usize = 100;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Open,
    Merged,
    Direct,
    Dropped,
    Reverted,
}

#[derive(Debug, Clone)]
pub struct Shown {
    pub agent: Option<String>,
    pub agents: Vec<String>,
    pub model: String,
    pub person: Option<String>,
    pub title: String,
    /// The same in the other language, where an agent said both.
    pub name: String,
    pub topic: String,
    /// The task on whose end this one was begun.
    pub from: Option<usize>,
    /// The work that was over and came into this one while it went on, and when.
    pub takes: Vec<(i64, usize)>,
    /// The first step of the task that this is a step of.
    pub whole: Option<usize>,
    pub state: State,
    pub is_working: Option<bool>,
    pub parts: Vec<(i64, i64)>,
    pub why: String,
    pub job: Option<String>,
    /// Open work with the same number is one task, whoever is at it.
    pub same: usize,
    pub pull: Option<Pull>,
    pub failures: Vec<(i64, Vec<String>)>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub at: i64,
    pub task: usize,
    pub agent: Option<&'static str>,
    /// Whoever wrote it, who may be another than the one whose task it is.
    pub person: Option<String>,
    pub title: String,
    pub state: State,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub at: i64,
    pub task: usize,
    pub name: String,
}

/// Work of which no agent said what part of the project it is about.
#[derive(Debug, Clone, PartialEq)]
pub struct Untold {
    /// Its last commit, or its title where only its pull request is known here.
    pub known_by: String,
    pub title: String,
    /// What it was sorted under before, if that is to be looked at once more.
    pub topic: String,
}

/// What is written on the page, and may be in another language or too long for it. The newest first.
#[derive(Debug, Clone, Default)]
pub struct Unsaid {
    pub titles: Vec<String>,
    /// What was committed in the last day of work.
    pub commits: Vec<String>,
    pub topics: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Work {
    pub tasks: Vec<Shown>,
    /// The newest first.
    pub untold: Vec<Untold>,
    pub unsaid: Unsaid,
    /// By what was written: a short name for it, in the language of whoever looks.
    pub names: HashMap<String, String>,
    pub log: Vec<Entry>,
    pub releases: Vec<Release>,
    pub hours: Vec<(i64, Option<String>, usize)>,
    pub weeks: Vec<(i64, String, usize)>,
    pub last: i64,
}

#[derive(Debug)]
struct Commit {
    parents: Vec<String>,
    tree: String,
    written: i64,
    committed: i64,
    who: Who,
    author: String,
    agent: Option<&'static str>,
    subject: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    Me,
    /// Whose agent it was shows only where a person merged it.
    Agent,
    Other,
}

struct Me {
    name: String,
    email: String,
}

impl Me {
    /// The same person signs with other emails elsewhere: a hosting site commits with one it made up.
    fn is(&self, name: &str, email: &str) -> bool {
        (self.name.is_empty() && self.email.is_empty())
            || (!self.email.is_empty() && self.email.eq_ignore_ascii_case(email))
            || (!self.name.is_empty() && self.name.eq_ignore_ascii_case(name))
    }
}

#[derive(Default, Clone)]
struct Task {
    title: String,
    name: String,
    topic: String,
    state: State,
    agent: Option<String>,
    agents: Vec<String>,
    model: String,
    author: Option<String>,
    person: Option<String>,
    at: Vec<i64>,
    landed: Option<String>,
    tip: Option<String>,
    /// The commit it was begun on, while it has none of its own.
    begun_on: String,
    /// Its topic is to be asked about once more.
    is_sorted_anew: bool,
    /// What was merged into its branch, and when.
    took: Vec<(i64, String)>,
    ended: Option<String>,
    commits: Vec<String>,
    /// What others wrote on the same branch.
    beside: Vec<String>,
    files: BTreeSet<String>,
    /// The conversations and branches it was done in.
    done_in: BTreeSet<String>,
    goal: String,
    is_working: Option<bool>,
    why: String,
    job: Option<String>,
    branch: String,
    is_for: [String; 2],
    same: usize,
    pull: Option<Pull>,
    failures: Vec<(i64, Vec<String>)>,
    steps: Vec<Step>,
}

impl Task {
    fn take_in(&mut self, branch: Task) {
        self.at.extend(branch.at);
        self.at.sort_unstable();
        self.agent = self.agent.take().or(branch.agent);
        self.commits.extend(branch.commits);
        self.took.extend(branch.took);
        self.files.extend(branch.files);
        self.done_in.extend(branch.done_in);
    }
}

type Commits = HashMap<String, Commit>;

/// What git says, kept so that hearing more from an agent does not mean asking git again.
pub struct History {
    tasks: Vec<Task>,
    commits: Commits,
    branches: Branches,
    year: Work,
    since: i64,
}

fn author(commits: &Commits, own: &[&str], brought: &Commit) -> Option<String> {
    let wrote = own.iter().map(|id| &commits[*id]);
    let wrote: Vec<&Commit> = wrote.filter(|commit| commit.parents.len() < 2).collect();
    if wrote.iter().any(|commit| commit.who == Who::Me) {
        return None;
    }
    let other = wrote.into_iter().rfind(|commit| commit.who == Who::Other);
    other
        .or(Some(brought).filter(|commit| commit.who == Who::Other))
        .map(|commit| commit.author.clone())
}

impl History {
    pub fn read(folder: &Path, refs: &str, is_shared: bool, now: i64) -> Option<History> {
        let (name, email) = git::signature(folder);
        let me = Me { name, email };
        let mut commits = parse(&git::commits(folder, now - YEAR)?, &me);
        let since = now - TASKS;
        let branches = Branches::parse(refs);
        let changes = git::changes(folder, since).unwrap_or_default();
        let left = Leftovers::new(&changes);
        let mut tasks = tasks(&commits, &branches, &left, since, || {
            git::merges(folder, since).unwrap_or_default()
        });
        tasks.retain(|task| is_shared || task.author.is_none());
        let conversations = conversations(folder, since);
        for task in &mut tasks {
            let own = task.commits.iter().chain(&task.landed);
            let files = own.clone().filter_map(|id| left.of.get(id.as_str()));
            let files = files.flatten().map(|(file, _)| file.to_string());
            task.files = files.collect();
            let done_in = own.filter_map(|id| conversations.get(id));
            task.done_in = done_in.flatten().cloned().collect();
        }
        take_back(&mut tasks);
        let year = over_the_year(&commits);
        let used: HashSet<&String> = tasks
            .iter()
            .flat_map(|task| task.commits.iter().chain(&task.beside))
            .collect();
        commits.retain(|id, commit| commit.committed >= since || used.contains(id));
        (year.last > 0).then_some(History {
            tasks,
            commits,
            branches,
            year,
            since,
        })
    }

    pub fn waiting(&self, now: i64) -> Vec<(&str, &str)> {
        let mut tips: Vec<(i64, &str)> = self
            .tasks
            .iter()
            .filter(|task| task.state == State::Open)
            .filter_map(|task| Some((*task.at.last()?, task.tip.as_deref()?)))
            .filter(|(at, _)| now - at < WAITS)
            .collect();
        tips.sort_unstable_by(|a, b| b.cmp(a));
        tips.into_iter()
            .filter_map(|(_, tip)| Some((self.branches.at(tip)?, tip)))
            .collect()
    }

    /// The branches of my pull requests, and those teammates say they are on, that were not fetched.
    pub fn elsewhere<'a>(&'a self, told: &'a Told, now: i64) -> impl Iterator<Item = &'a str> {
        let jobs = told.mates.iter().flat_map(|mate| &mate.records.work);
        let jobs = jobs.filter(|job| job.is_under_way());
        let jobs = jobs.map(|job| (job.branch.as_str(), job.at));
        let pulls = told.pulls.iter();
        let pulls = pulls.map(|pull| (pull.branch.as_str(), pull.at));
        jobs.chain(pulls)
            .filter(move |(_, at)| now - at < WAITS)
            .map(|(branch, _)| branch)
            .filter(|branch| self.branches.is_of_its_own(branch))
            .filter(|branch| !self.branches.shared.contains_key(*branch))
    }

    /// The newest commit of each teammate that others have too.
    pub fn signed(&self, told: &Told) -> Vec<(String, String)> {
        let mut tasks = self.tasks.clone();
        name(&mut tasks, &told.mates);
        let wrote = |task: &Task| {
            let author = task.author.as_ref()?;
            let mut own = task.commits.iter().rev();
            own.find(|id| self.commits[*id].author == *author).cloned()
        };
        let is_shared = |task: &&Task| match &task.tip {
            Some(tip) => self.branches.at(tip).is_some(),
            None => true,
        };
        let mut newest: BTreeMap<String, (i64, String)> = BTreeMap::new();
        for task in tasks.iter().filter(is_shared) {
            let found = task.person.clone().zip(task.at.last()).zip(wrote(task));
            if let Some(((person, at), commit)) = found {
                let last = newest.entry(person).or_default();
                *last = std::mem::take(last).max((*at, commit));
            }
        }
        let newest = newest.into_iter();
        newest.map(|(who, (_, commit))| (who, commit)).collect()
    }

    fn end(&self, tasks: &mut Vec<Task>, fate: impl Fn(&str, &str) -> Fate) {
        let mut landed = Vec::new();
        tasks.retain_mut(|task| {
            let Some(tip) = task.tip.clone().filter(|_| task.state == State::Open) else {
                return true;
            };
            let Some(branch) = self.branches.at(&tip) else {
                return true;
            };
            let (at, number) = match fate(branch, &tip) {
                Fate::Open => return true,
                Fate::Closed { at } => (at, None),
                Fate::Merged { at, number } => (at, Some(number)),
            };
            task.state = match number {
                Some(_) => State::Merged,
                None => State::Dropped,
            };
            task.at.push(at);
            task.at.sort_unstable();
            task.ended = Some(tip);
            if let Some(number) = number {
                landed.push((number, std::mem::take(task)));
            }
            number.is_none()
        });
        for (number, task) in landed {
            let is_it = |id: &String| self.commits[id].number() == Some(number);
            let mut others = tasks.iter_mut();
            match others.find(|other| other.landed.as_ref().is_some_and(is_it)) {
                Some(other) => {
                    other.ended.clone_from(&task.ended);
                    other.take_in(task);
                }
                None => tasks.push(task),
            }
        }
    }

    pub fn with(&self, told: &Told, topics: &Topics, pulls: &Pulls, place: &str) -> Work {
        let waiting = |branch: &str, tip: &str| Waiting {
            place: place.to_string(),
            branch: branch.to_string(),
            tip: tip.to_string(),
        };
        let mut tasks = self.tasks.clone();
        self.end(&mut tasks, |branch, tip| pulls.fate(&waiting(branch, tip)));
        let mut mates = told.mates.clone();
        for job in mates.iter_mut().flat_map(|mate| &mut mate.records.work) {
            if let Some(tip) = self.branches.shared.get(&job.branch) {
                job.tip.clone_from(tip);
            }
        }
        let names = name(&mut tasks, &mates);
        tell(&mut tasks, &told.mine, None, self.since);
        for mate in &mates {
            tell(&mut tasks, &mate.records, Some(&mate.name), self.since);
        }
        for pull in &told.pulls {
            let is_here = self.branches.shared.contains_key(&pull.branch)
                || tasks.iter().any(|task| task.branch == pull.branch);
            if !is_here && pulls.pull(&waiting(&pull.branch, "")).is_some() {
                tasks.push(Task::of(pull));
            }
        }
        for task in tasks.iter_mut().filter(|task| task.state == State::Open) {
            let tip = task.tip.clone().unwrap_or_default();
            if let Some(branch) = self.branches.at(&tip) {
                task.branch = branch.to_string();
            }
            let tip = self.branches.shared.get(&task.branch);
            let tip = tip.map(String::as_str).unwrap_or_default();
            if self.branches.is_of_its_own(&task.branch) {
                task.pull = pulls.pull(&waiting(&task.branch, tip)).cloned();
            } else {
                task.branch.clear();
            }
        }
        for checked in pulls.checked(place) {
            let is_its_own = |task: &&mut Task| {
                let landed = task.landed.as_ref();
                let landed = landed.and_then(|id| self.commits[id].number());
                let number = landed.or(task.pull.as_ref().map(|pull| pull.number));
                number == Some(checked.number) || task.commits.contains(&checked.commit)
            };
            if let Some(task) = tasks.iter_mut().find(is_its_own) {
                match checked.names.is_empty() {
                    true => task.steps.push(passed(checked.at)),
                    false => task.failures.push((checked.at, checked.names.clone())),
                }
            }
        }
        let is_here = |pull: &&open::Pull| {
            let has = |id| self.commits.contains_key(id);
            let tip = self.branches.shared.get(&pull.branch);
            let fate = tip.map(|tip| pulls.fate(&waiting(&pull.branch, tip)));
            let is_its = matches!(fate, Some(Fate::Merged { number, .. }) if number == pull.number);
            has(&pull.landed) || has(&pull.tip) || is_its
        };
        for pull in told.ended.iter().filter(|pull| !pull.landed.is_empty()) {
            let is_its = |task: &&mut Task| task.landed.as_ref() == Some(&pull.landed);
            if let Some(task) = tasks.iter_mut().find(is_its) {
                task.was_worked_on(pull);
            }
        }
        let ended = told.ended.iter().filter(|pull| !is_here(pull));
        tasks.extend(ended.map(|pull| Task {
            state: match pull.landed.is_empty() {
                true => State::Dropped,
                false => State::Merged,
            },
            landed: Some(pull.landed.clone()).filter(|landed| !landed.is_empty()),
            ..Task::of(pull)
        }));
        // Whoever works there has only that in common.
        for task in &mut tasks {
            task.done_in.remove(&self.branches.main_name);
        }
        join(&mut tasks);
        for task in tasks.iter_mut().filter(|task| task.topic.is_empty()) {
            let known_by = task.landed.iter().chain(&task.commits).chain([&task.title]);
            if let Some(topic) = topics.about(known_by) {
                task.topic.clone_from(topic);
                task.is_sorted_anew = topics.are_from_before();
            }
        }
        let mut hours = self.year.hours.clone();
        for task in tasks.iter().filter(|task| task.is_only_a_pull()) {
            hours.extend(task.at.iter().map(|at| (at / HOUR, task.agent.clone(), 1)));
        }
        let work = done(tasks, &self.commits, &names, self.since);
        let ends = work.tasks.iter().filter_map(|task| task.parts.last());
        let last = ends.map(|(_, to)| *to).fold(self.year.last, i64::max);
        let releases = releases(&work, &self.commits, &self.branches, self.since);
        Work {
            hours,
            weeks: self.year.weeks.clone(),
            names: topics.names.clone(),
            last,
            releases,
            ..work
        }
    }
}

fn parse(text: &str, me: &Me) -> Commits {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(9, '\t');
            let mut next = || parts.next();
            let (id, parents, tree) = (next()?, next()?, next()?);
            let (written, committed) = (next()?.parse().ok()?, next()?.parse().ok()?);
            let (name, email, with, subject) = (next()?, next()?, next()?, next()?);
            let author = signer(email);
            Some((
                id.to_string(),
                Commit {
                    parents: parents.split(' ').map(str::to_string).collect(),
                    tree: tree.to_string(),
                    written,
                    committed,
                    who: match author {
                        Some(_) => Who::Agent,
                        None if me.is(name, email) => Who::Me,
                        None => Who::Other,
                    },
                    author: name.to_string(),
                    agent: author.or_else(|| signer(with)),
                    subject: subject.to_string(),
                },
            ))
        })
        .collect()
}

impl Task {
    fn is_only_a_pull(&self) -> bool {
        self.commits.is_empty() && self.job.is_none()
    }

    /// One of which only its pull request is known here.
    fn of(pull: &open::Pull) -> Task {
        let mut at: Vec<i64> = pull.worked.iter().map(|made| made.at).collect();
        if at.is_empty() {
            at.push(pull.began);
        }
        at.push(pull.at);
        at.sort_unstable();
        Task {
            title: pull.title.clone(),
            agent: pull.agent.clone(),
            agents: pull.agent.iter().cloned().collect(),
            at,
            branch: pull.branch.clone(),
            files: pull.files.iter().cloned().collect(),
            done_in: BTreeSet::from([pull.branch.clone()]),
            steps: steps_of(pull).collect(),
            took: took_in(pull).collect(),
            ..Task::default()
        }
    }

    /// One that came to the main branch as a single commit says nothing of how long it took.
    fn was_worked_on(&mut self, pull: &open::Pull) {
        let is_told = self.commits.len() > 1;
        let steps = steps_of(pull).filter(|step| step.did != Did::Commit || !is_told);
        let before = self.steps.len();
        self.steps.extend(steps);
        self.at
            .extend(self.steps[before..].iter().map(|step| step.at));
        self.at.sort_unstable();
        self.took.extend(took_in(pull));
        self.done_in.insert(pull.branch.clone());
    }
}

/// A commit names the conversation it was made in by an address in its message.
fn conversations(folder: &Path, since: i64) -> HashMap<String, Vec<String>> {
    let mut all: HashMap<String, Vec<String>> = HashMap::new();
    for address in agent::all()
        .iter()
        .filter_map(|agent| agent.names_conversations_by())
    {
        let messages = git::messages_with(folder, since, address).unwrap_or_default();
        for (id, message) in messages
            .split('\u{1}')
            .filter_map(|one| one.split_once('\n'))
        {
            let named = message.split(address).skip(1).map(|rest| {
                let end = rest.find(|c: char| !c.is_ascii_alphanumeric());
                rest[..end.unwrap_or(rest.len())].to_string()
            });
            all.entry(id.to_string()).or_default().extend(named);
        }
    }
    all
}

fn signer(signatures: &str) -> Option<&'static str> {
    let signatures = signatures.to_ascii_lowercase();
    agent::all()
        .iter()
        .find(|agent| {
            agent
                .signs_as()
                .is_some_and(|mail| signatures.contains(mail))
        })
        .map(|agent| agent.name())
}

#[derive(Default)]
struct Branches {
    main_name: String,
    /// Either may be ahead.
    main: Vec<String>,
    others: Vec<String>,
    shared: BTreeMap<String, String>,
    tags: Vec<(String, String, i64)>,
}

impl Branches {
    fn is_of_its_own(&self, branch: &str) -> bool {
        !branch.is_empty() && branch != self.main_name
    }

    fn at(&self, tip: &str) -> Option<&str> {
        let mut named = self.shared.iter().filter(|(_, id)| *id == tip);
        named.next().map(|(name, _)| name.as_str())
    }

    fn parse(refs: &str) -> Branches {
        let mut heads: Vec<(&str, &str)> = Vec::new();
        let mut tags = Vec::new();
        let mut named = None;
        for line in refs.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            let [id, tagged, name, points_to, at] = parts[..] else {
                continue;
            };
            if let Some(tag) = name.strip_prefix("refs/tags/") {
                let commit = if tagged.is_empty() { id } else { tagged };
                tags.push((commit.to_string(), tag.to_string(), at.parse().unwrap_or(0)));
            } else if points_to.is_empty() {
                heads.push((name, id));
            } else if name == "refs/remotes/origin/HEAD" {
                named = points_to.strip_prefix("refs/remotes/origin/");
            }
        }
        let is = |name: &str, branch: &str| {
            name.strip_prefix("refs/heads/")
                .or_else(|| name.strip_prefix("refs/remotes/origin/"))
                == Some(branch)
        };
        let main_name = named
            .into_iter()
            .chain(["main", "master"])
            .find(|branch| heads.iter().any(|(name, _)| is(name, branch)))
            .or_else(|| {
                heads
                    .first()
                    .and_then(|(name, _)| name.strip_prefix("refs/heads/"))
            })
            .unwrap_or_default();
        type Heads<'a> = Vec<&'a (&'a str, &'a str)>;
        let (main, others): (Heads, Heads) =
            heads.iter().partition(|(name, _)| is(name, main_name));
        let ids = |list: Vec<&(&str, &str)>| list.iter().map(|(_, id)| id.to_string()).collect();
        let shared = others.iter().filter_map(|(name, id)| {
            let name = name.strip_prefix("refs/remotes/origin/")?;
            Some((name.to_string(), id.to_string()))
        });
        Branches {
            shared: shared.collect(),
            main_name: main_name.to_string(),
            main: ids(main),
            others: ids(others),
            tags,
        }
    }
}

fn reached<'a>(commits: &'a Commits, from: &'a str, seen: &mut HashSet<&'a str>) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut next = vec![from];
    while let Some(id) = next.pop() {
        let Some(commit) = commits.get(id) else {
            continue;
        };
        if seen.insert(id) {
            found.push(id);
            next.extend(commit.parents.iter().map(String::as_str));
        }
    }
    found
}

fn trunk<'a>(commits: &'a Commits, tips: &'a [String]) -> Vec<&'a str> {
    let mut seen = HashSet::new();
    let mut walked = Vec::new();
    for tip in tips {
        let mut id = tip.as_str();
        while let Some(commit) = commits.get(id).filter(|_| seen.insert(id)) {
            walked.push(id);
            id = commit.parents.first().map(String::as_str).unwrap_or("");
        }
    }
    walked.sort_by_key(|id| commits[*id].committed);
    walked
}

fn tasks(
    commits: &Commits,
    branches: &Branches,
    left: &Leftovers,
    since: i64,
    merges: impl FnOnce() -> String,
) -> Vec<Task> {
    let trunk = trunk(commits, &branches.main);
    let recent = trunk.partition_point(|id| commits[*id].committed < since);
    let mut seen = HashSet::new();
    for id in trunk[..recent].iter().rev() {
        reached(commits, id, &mut seen);
    }

    let mut tasks = Vec::new();
    let mut merged_as: Option<HashMap<String, String>> = None;
    let mut merges = Some(merges);
    for id in &trunk[recent..] {
        let commit = &commits[*id];
        let own = reached(commits, id, &mut seen);
        let is_merge = commit.parents.len() > 1;
        let author = author(commits, &own, commit);
        let title = if is_merge {
            let bodies = merged_as.get_or_insert_with(|| {
                titles(&merges.take().map(|read| read()).unwrap_or_default())
            });
            bodies.get(*id).cloned()
        } else {
            None
        };
        let is_landing = is_merge || pull_request(&commit.subject).is_some();
        let state = if is_landing {
            State::Merged
        } else {
            State::Direct
        };
        if let Some(mut task) = task(commits, &own, state, title, author) {
            task.landed = Some(id.to_string());
            tasks.push(task);
        }
    }

    let mut tips: Vec<&str> = branches.others.iter().map(String::as_str).collect();
    tips.retain(|tip| commits.get(*tip).is_some_and(|c| c.committed >= since));
    tips.sort_by_key(|tip| std::cmp::Reverse(commits[*tip].committed));
    let open: Vec<Vec<&str>> = tips
        .into_iter()
        .map(|tip| reached(commits, tip, &mut seen))
        .filter(|own| !own.is_empty())
        .collect();
    for own in open {
        let author = author(commits, &own, &commits[own[0]]);
        let Some(mut branch) = task(commits, &own, State::Open, None, author) else {
            continue;
        };
        branch.tip = Some(own[0].to_string());
        let landed = tasks
            .iter_mut()
            .filter(|task| task.landed.is_some())
            // Of work begun on other work that had not landed yet, the last is its own.
            .rfind(|task| is_landing_of(commits, task, &own, left));
        match landed {
            Some(task) => task.take_in(branch),
            None => tasks.push(branch),
        }
    }
    tasks
}

fn task(
    commits: &Commits,
    own: &[&str],
    state: State,
    title: Option<String>,
    author: Option<String>,
) -> Option<Task> {
    let is_theirs = |commit: &Commit| match &author {
        Some(author) => commit.who != Who::Me && commit.author == *author,
        None => commit.who == Who::Me,
    };
    let mut mine: Vec<&str> = own
        .iter()
        .copied()
        .filter(|id| commits[*id].who == Who::Agent || is_theirs(&commits[*id]))
        .collect();
    mine.sort_by_key(|id| (commits[*id].committed, commits[*id].written));
    let first = *mine.first()?;
    let wrote: Vec<&Commit> = mine
        .iter()
        .map(|id| &commits[*id])
        .filter(|commit| commit.parents.len() < 2)
        .collect();
    // A merge of someone else's branch brings nothing of mine.
    if wrote.is_empty() && own.len() > 1 {
        return None;
    }
    let mut at: Vec<i64> = mine
        .iter()
        .flat_map(|id| [commits[*id].written, commits[*id].committed])
        .collect();
    at.sort_unstable();
    at.dedup();
    Some(Task {
        title: title
            .or_else(|| wrote.last().map(|commit| clean(&commit.subject)))
            .unwrap_or_else(|| clean(&commits[first].subject)),
        state,
        agent: most(wrote.iter().map(|commit| commit.agent)).map(str::to_string),
        agents: {
            let agents: BTreeSet<&str> = wrote.iter().filter_map(|commit| commit.agent).collect();
            agents.into_iter().map(str::to_string).collect()
        },
        at,
        commits: mine.iter().map(|id| id.to_string()).collect(),
        took: {
            let merges = mine.iter().map(|id| &commits[*id]);
            let took = merges.filter_map(|merge| Some((merge.committed, merge.parents.get(1)?)));
            took.map(|(at, tip)| (at, tip.clone())).collect()
        },
        beside: own
            .iter()
            .filter(|id| {
                let commit = &commits[**id];
                commit.who == Who::Other && !is_theirs(commit) && commit.parents.len() < 2
            })
            .map(|id| id.to_string())
            .collect(),
        author,
        ..Task::default()
    })
}

/// What the commits of the last days left in each file, to tell a branch that was squashed into
/// one commit from one that is still open: both end with the same files.
struct Leftovers<'a> {
    of: HashMap<&'a str, Vec<(&'a str, &'a str)>>,
}

impl<'a> Leftovers<'a> {
    fn new(changes: &'a str) -> Self {
        let mut of: HashMap<&str, Vec<_>> = HashMap::new();
        let mut current = "";
        for line in changes.lines() {
            if let Some(id) = line.strip_prefix('\u{1}') {
                current = id;
            } else if let Some((what, path)) = line.split_once('\t') {
                if let Some(blob) = what.split(' ').nth(3) {
                    of.entry(current).or_default().push((path, blob));
                }
            }
        }
        Leftovers { of }
    }
}

fn is_landing_of(commits: &Commits, task: &Task, own: &[&str], left: &Leftovers) -> bool {
    let Some(landing) = task.landed.as_deref() else {
        return false;
    };
    let commit = &commits[landing];
    if commit.parents.len() > 1 {
        return false;
    }
    let first = own.iter().map(|id| commits[*id].committed).min();
    if first.is_none_or(|first| commit.committed < first) {
        return false;
    }
    let subject = clean(&commit.subject);
    if own
        .iter()
        .any(|id| commits[*id].tree == commit.tree || clean(&commits[*id].subject) == subject)
    {
        return true;
    }
    let Some(landed) = left.of.get(landing) else {
        return false;
    };
    let mut newest: Vec<&str> = own.to_vec();
    newest.sort_by_key(|id| commits[*id].committed);
    let files: HashMap<&str, &str> = newest
        .iter()
        .filter_map(|id| left.of.get(id))
        .flatten()
        .copied()
        .collect();
    let same = landed
        .iter()
        .filter(|(path, blob)| files.get(path) == Some(blob))
        .count();
    same as f64 >= landed.len() as f64 * SAME
}

/// A hosting site puts the pull request's title there.
fn titles(bodies: &str) -> HashMap<String, String> {
    bodies
        .split('\u{1}')
        .filter_map(|merge| {
            let mut lines = merge.lines();
            let id = lines.next()?;
            let title = lines.find(|line| !line.trim().is_empty())?;
            Some((id.to_string(), clean(title)))
        })
        .collect()
}

impl Commit {
    fn number(&self) -> Option<u64> {
        let subject = &self.subject;
        let number = match pull_request(subject) {
            Some(at) => subject[at + 3..].strip_suffix(')')?,
            None => subject
                .strip_prefix("Merge pull request #")?
                .split(' ')
                .next()?,
        };
        number.parse().ok()
    }
}

fn pull_request(subject: &str) -> Option<usize> {
    let at = subject.rfind(" (#")?;
    let number = subject[at + 3..].strip_suffix(')')?;
    (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(at)
}

fn clean(subject: &str) -> String {
    // A repository can begin with a merge from elsewhere. Then only the branch says what it was.
    if let Some(branch) = subject
        .strip_prefix("Merge pull request #")
        .and_then(|rest| rest.split_once(" from "))
        .and_then(|(_, from)| from.rsplit('/').next())
    {
        return branch.to_string();
    }
    let subject = pull_request(subject)
        .map(|at| &subject[..at])
        .unwrap_or(subject)
        .trim();
    let Some((kind, rest)) = subject.split_once(": ") else {
        return subject.to_string();
    };
    let word = kind.trim_end_matches('!');
    let word = word
        .split_once('(')
        .filter(|(_, scope)| scope.ends_with(')'))
        .map(|(word, _)| word)
        .unwrap_or(word);
    if !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase()) && !rest.trim().is_empty() {
        rest.trim().to_string()
    } else {
        subject.to_string()
    }
}

fn most(agents: impl Iterator<Item = Option<&'static str>>) -> Option<&'static str> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    agents
        .flatten()
        .for_each(|agent| *counts.entry(agent).or_default() += 1);
    counts.into_iter().max_by_key(|(_, n)| *n).map(|(a, _)| a)
}

fn done(
    mut tasks: Vec<Task>,
    commits: &Commits,
    names: &HashMap<String, &str>,
    since: i64,
) -> Work {
    tasks.retain(|task| task.at.last().is_some_and(|last| *last >= since));
    tasks.sort_by_key(|task| task.at[0]);

    let mut work = Work::default();
    let last_at = tasks.iter().filter_map(|task| task.at.last()).max();
    let last_at = last_at.copied().unwrap_or_default();
    let begun_from = begun_from(&tasks, commits);
    let taken = taken(&tasks, commits);
    let pieces = tasks.iter().map(|task| Piece {
        person: task.person.as_deref(),
        title: &task.title,
        goal: &task.goal,
        topic: &task.topic,
        done_in: task.done_in.iter().map(String::as_str).collect(),
        files: task.files.iter().map(String::as_str).collect(),
        began: task.at[0],
        ended: match task.state {
            State::Open => i64::MAX,
            _ => task.at.last().copied().unwrap_or_default(),
        },
    });
    let wholes = wholes(&pieces.collect::<Vec<_>>());
    for task in tasks.iter().rev() {
        let last = task.landed.as_ref().or(task.commits.last());
        let is_known_by_its_pull = task.pull.is_some() || task.is_only_a_pull();
        let last = last.or(is_known_by_its_pull.then_some(&task.title));
        if let Some(known_by) = last.filter(|_| task.topic.is_empty() || task.is_sorted_anew) {
            work.untold.push(Untold {
                known_by: known_by.clone(),
                title: task.title.clone(),
                topic: task.topic.clone(),
            });
        }
        if last.is_some() && task.name.is_empty() {
            work.unsaid.titles.push(task.title.clone());
        }
        work.unsaid.topics.push(task.topic.clone());
    }
    let mut said = Vec::new();
    for (index, task) in tasks.iter().enumerate() {
        let own = task.commits.iter().map(|id| (id, task.person.clone()));
        let beside = task.beside.iter().filter_map(|id| {
            let who = names.get(&commits[id].author)?;
            Some((id, Some(who.to_string())))
        });
        for (id, person) in own.chain(beside) {
            let commit = &commits[id];
            let is_told = match &task.landed {
                Some(landed) if commits[landed].parents.len() < 2 => id == landed,
                _ => commit.parents.len() < 2 || task.commits.len() == 1,
            };
            if commit.committed < since || !is_told {
                continue;
            }
            work.log.push(Entry {
                at: commit.committed,
                task: index,
                agent: commit.agent,
                person,
                title: clean(&commit.subject),
                state: task.state,
            });
        }
        let made = task
            .commits
            .iter()
            .filter(|id| commits[*id].parents.len() < 2);
        let made = made.map(|id| committed(commits[id].committed, &commits[id].subject));
        let mut steps: Vec<Step> = task.steps.iter().cloned().chain(made).collect();
        steps.retain(|step| step.at >= last_at - STEPS);
        steps.sort_by_key(|step| step.at);
        let new = steps.iter().filter(|step| step.at >= last_at - DAY);
        let new = new.filter(|step| step.did == Did::Commit && step.what[0] != task.title);
        said.extend(new.map(|step| (step.at, step.what[0].clone())));
        work.tasks.push(Shown {
            agent: task.agent.clone(),
            agents: task.agents.clone(),
            model: task.model.clone(),
            person: task.person.clone(),
            title: task.title.clone(),
            name: task.name.clone(),
            topic: task.topic.clone(),
            from: begun_from[index],
            takes: taken[index].clone(),
            whole: wholes[index],
            state: task.state,
            is_working: task.is_working,
            parts: parts(&task.at),
            why: task.why.clone(),
            job: task.job.clone(),
            same: task.same,
            pull: task.pull.clone(),
            failures: task.failures.clone(),
            steps,
        });
    }
    said.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    work.unsaid.commits = said.into_iter().map(|(_, title)| title).collect();
    work.log.sort_by_key(|entry| std::cmp::Reverse(entry.at));
    work.log.truncate(LOG);
    work
}

/// A branch begins at a commit of the main branch, and with that on the work that brought it there.
/// One that was moved onto newer commits later is on the last work that was over when it began.
fn begun_from(tasks: &[Task], commits: &Commits) -> Vec<Option<usize>> {
    let mut of_commit: HashMap<&str, usize> = HashMap::new();
    for (at, task) in tasks.iter().enumerate() {
        let own = task.commits.iter().chain(&task.landed);
        of_commit.extend(own.map(|id| (id.as_str(), at)));
    }
    let parent = |id: &str| commits.get(id)?.parents.first().map(String::as_str);
    let landed_before = |at: usize, task: &Task| {
        // Of two that took the same moment, only the later one is on the other.
        let landed = tasks.iter().enumerate().take(at);
        let landed = landed.filter(|(_, other)| other.landed.is_some());
        let before = landed.filter(|(_, other)| other.at.last() <= task.at.first());
        before
            .max_by_key(|(_, other)| other.at.last())
            .map(|(at, _)| at)
    };
    let from = |(at, task): (usize, &Task)| {
        if task.is_only_a_pull() {
            return landed_before(at, task);
        }
        let first = task.commits.iter().min_by_key(|id| commits[*id].committed);
        let base = match first {
            Some(first) => parent(first),
            None => Some(task.begun_on.as_str()),
        };
        std::iter::successors(base, |id| parent(id))
            .take(FAR)
            .filter_map(|id| of_commit.get(id).copied())
            .find(|other| *other != at && tasks[*other].at.last() <= task.at.first())
    };
    tasks.iter().enumerate().map(from).collect()
}

/// Merging the main branch into another brings all that landed since it was last there. That is told
/// by when it landed, for a branch that is over elsewhere is not fetched with all its commits.
fn taken(tasks: &[Task], commits: &Commits) -> Vec<Vec<(i64, usize)>> {
    let landed = tasks.iter().enumerate().filter_map(|(at, task)| {
        let id = task.landed.as_ref()?;
        // Its last check may have passed only after it landed.
        let here = commits.get(id).map(|landing| landing.committed);
        Some((at, id, here.or(task.at.last().copied())?))
    });
    let landed: Vec<(usize, &String, i64)> = landed.collect();
    let of_each = tasks.iter().enumerate().map(|(own, task)| {
        let mut took: Vec<&(i64, String)> = task.took.iter().collect();
        took.sort_unstable();
        let mut since = task.at[0];
        let brought = took.into_iter().flat_map(|(at, tip)| {
            let until = landed.iter().find(|(_, id, _)| *id == tip);
            let until = until.map_or(since, |(_, _, over)| *over);
            let is_new = |over: i64| since < over && over <= until;
            let new = landed
                .iter()
                .filter(|(other, _, over)| *other != own && is_new(*over));
            let new: Vec<(i64, usize)> = new.map(|(other, _, _)| (*at, *other)).collect();
            since = since.max(until);
            new
        });
        brought.collect()
    });
    of_each.collect()
}

fn take_back(tasks: &mut Vec<Task>) {
    let undone: Vec<(usize, String)> = tasks
        .iter()
        .enumerate()
        .filter(|(_, task)| task.state != State::Open)
        .filter_map(|(at, task)| {
            let title = task.title.strip_prefix("Revert \"")?.strip_suffix('"')?;
            Some((at, clean(title)))
        })
        .collect();
    let mut gone = Vec::new();
    for (at, title) in undone {
        let before = tasks[at].at[0];
        let found = tasks
            .iter_mut()
            .filter(|task| task.title == title && task.at[0] <= before)
            .max_by_key(|task| task.at[0]);
        if let Some(task) = found {
            task.state = State::Reverted;
            gone.push(at);
        }
    }
    let mut at = 0;
    tasks.retain(|_| {
        at += 1;
        !gone.contains(&(at - 1))
    });
}

/// Someone who signs with another name is known by the commits their own records name, or else by
/// the branch they say they are on. Both are guesses, so a name that is someone's is not given to
/// another by a branch.
fn name<'a>(tasks: &mut Vec<Task>, mates: &'a [Mate]) -> HashMap<String, &'a str> {
    let own = mates.iter().map(|mate| (mate.name.clone(), &*mate.name));
    let mut names: HashMap<String, &str> = own.collect();
    for mate in mates {
        for job in &mate.records.work {
            let is_theirs =
                |task: &&Task| task.state == State::Open && task.commits.contains(&job.tip);
            if let Some(author) = tasks
                .iter()
                .find(is_theirs)
                .and_then(|task| task.author.clone())
            {
                names.entry(author).or_insert(&mate.name);
            }
        }
    }
    tasks.retain_mut(|task| match &task.author {
        None => true,
        Some(author) => {
            task.person = names.get(author).map(|name| name.to_string());
            task.person.is_some()
        }
    });
    names
}

fn tell(tasks: &mut Vec<Task>, told: &Records, person: Option<&str>, since: i64) {
    let mut jobs: Vec<&Job> = told.work.iter().filter(|job| told::is_begun(job)).collect();
    // Of several on one branch the page can name one: the latest that is not over.
    jobs.sort_by_key(|job| (job.is_under_way(), job.at));
    let mut of_commit: HashMap<String, usize> = HashMap::new();
    let theirs = |(_, task): &(usize, &Task)| task.person.as_deref() == person;
    for (at, task) in tasks.iter().enumerate().filter(theirs) {
        of_commit.extend(task.commits.iter().map(|id| (id.clone(), at)));
    }
    for job in jobs {
        // Before its first commit, the last one of its branch is still that of other work.
        let is_open = |at: &&usize| tasks[**at].state == State::Open;
        let landed = of_commit.get(&job.landed);
        let has_ended = |at: &&usize| {
            let is_left = job.uncommitted == 0 && job.state != Stage::Working;
            is_left && tasks[**at].ended.as_ref() == Some(&job.tip)
        };
        let known = landed.or_else(|| {
            let of_tip = of_commit.get(&job.tip);
            of_tip.filter(|at| is_open(at) || has_ended(at))
        });
        match known.copied() {
            Some(at) => {
                let task = &mut tasks[at];
                let is_own = task.state == State::Open || task.landed.is_none();
                if is_own && !job.goal.is_empty() {
                    task.title.clone_from(&job.goal);
                } else if Tongue::written_in(&job.goal) != Tongue::written_in(&task.title) {
                    task.name.clone_from(&job.goal);
                }
                if task.state == State::Open {
                    match job.state {
                        Stage::Done => task.state = State::Merged,
                        Stage::Dropped => task.state = State::Dropped,
                        _ => {}
                    }
                    task.at.extend([job.began, job.at]);
                    task.at.sort_unstable();
                }
                say(task, job, told);
            }
            None if job.at < since => {}
            None if job.state == Stage::Dropped
                || (job.is_under_way() && !job.files.is_empty()) =>
            {
                let mut task = Task {
                    title: told::title(job),
                    state: match job.state {
                        Stage::Dropped => State::Dropped,
                        _ => State::Open,
                    },
                    person: person.map(str::to_string),
                    at: vec![job.began, job.at],
                    begun_on: job.tip.clone(),
                    ..Task::default()
                };
                say(&mut task, job, told);
                tasks.push(task);
            }
            None => {}
        }
    }
}

fn passed(at: i64) -> Step {
    Step {
        at,
        did: Did::Pass,
        what: Vec::new(),
    }
}

fn committed(at: i64, subject: &str) -> Step {
    Step {
        at,
        did: Did::Commit,
        what: vec![clean(subject)],
    }
}

fn steps_of(pull: &open::Pull) -> impl Iterator<Item = Step> + '_ {
    let made = pull.worked.iter().filter(|made| made.took.is_empty());
    let made = made.map(|made| committed(made.at, &made.title));
    made.chain((pull.passed_at > 0).then(|| passed(pull.passed_at)))
}

fn took_in(pull: &open::Pull) -> impl Iterator<Item = (i64, String)> + '_ {
    let merges = pull.worked.iter().filter(|made| !made.took.is_empty());
    merges.map(|made| (made.at, made.took.clone()))
}

/// Open work is one task when it is for the same issue or request, when one of the two said that it
/// is, or on the same branch. Titles say too little: two people name the same work differently, and
/// other work alike.
fn join(tasks: &mut [Task]) {
    let mut known: HashMap<String, usize> = HashMap::new();
    for at in 0..tasks.len() {
        tasks[at].same = at;
        if tasks[at].state != State::Open {
            continue;
        }
        let task = &tasks[at];
        let issue = task.pull.as_ref().map_or(0, |pull| pull.issue);
        let [known_as, is_for] = task.is_for.clone();
        let names = [
            known_as,
            is_for,
            match issue {
                0 => String::new(),
                issue => format!("#{issue}"),
            },
            match task.branch.as_str() {
                "" => String::new(),
                branch => format!("on {branch}"),
            },
        ];
        for name in names.into_iter().filter(|name| !name.is_empty()) {
            let (one, other) = (tasks[at].same, *known.entry(name).or_insert(at));
            let (one, other) = (one, tasks[other].same);
            for task in &mut tasks[..=at] {
                if task.same == one || task.same == other {
                    task.same = one.min(other);
                }
            }
        }
    }
}

fn say(task: &mut Task, job: &Job, told: &Records) {
    task.steps
        .extend(told.steps.get(&job.id).into_iter().flatten().cloned());
    if task.agent.is_none() && !job.agent.is_empty() {
        task.agent = Some(job.agent.clone());
    }
    if task.agent.as_ref() == Some(&job.agent) {
        task.model.clone_from(&job.model);
    }
    if !job.topic.is_empty() {
        task.topic.clone_from(&job.topic);
    }
    task.is_working = Some(job.state == Stage::Working);
    if !job.agent.is_empty() && !task.agents.contains(&job.agent) {
        task.agents.push(job.agent.clone());
    }
    task.branch.clone_from(&job.branch);
    if let Some(is_for) = told.is_for.get(&job.id) {
        task.is_for.clone_from(is_for);
    }
    task.why = told.why(job).to_string();
    task.job = Some(job.id.clone());
    task.goal.clone_from(&job.goal);
    task.files.extend(job.touched.keys().cloned());
    task.done_in
        .extend([&job.session, &job.branch].map(String::clone));
    task.done_in.remove("");
}

fn parts(at: &[i64]) -> Vec<(i64, i64)> {
    let mut parts: Vec<(i64, i64)> = Vec::new();
    for at in at {
        match parts.last_mut() {
            Some(part) if at - part.1 <= REST => part.1 = *at,
            _ => parts.push((*at, *at)),
        }
    }
    parts
}

fn releases(work: &Work, commits: &Commits, branches: &Branches, since: i64) -> Vec<Release> {
    let mut found: Vec<Release> = branches
        .tags
        .iter()
        .filter(|(_, _, at)| *at >= since)
        .filter_map(|(id, name, at)| {
            let when = commits.get(id)?.committed;
            let task = (0..work.tasks.len())
                .filter(|task| work.tasks[*task].state != State::Open)
                .filter(|task| work.tasks[*task].parts[0].0 <= when)
                .max_by_key(|task| {
                    let parts = &work.tasks[*task].parts;
                    parts
                        .iter()
                        .map(|(from, to)| if *to <= when { *to } else { when.min(*from) })
                        .max()
                })?;
            Some(Release {
                at: *at,
                task,
                name: name.clone(),
            })
        })
        .collect();
    found.sort_by_key(|release| release.at);
    found
}

fn over_the_year(commits: &Commits) -> Work {
    let mut work = Work::default();
    let mut hours: BTreeMap<(i64, Option<&'static str>), usize> = BTreeMap::new();
    let mut weeks: BTreeMap<i64, (i64, &str, usize)> = BTreeMap::new();
    for commit in commits.values().filter(|commit| commit.who != Who::Other) {
        work.last = work.last.max(commit.committed);
        *hours
            .entry((commit.committed / HOUR, commit.agent))
            .or_default() += 1;
        if commit.parents.len() < 2 {
            let week = weeks.entry(commit.committed / (7 * DAY)).or_default();
            week.2 += 1;
            if commit.committed > week.0 {
                (week.0, week.1) = (commit.committed, &commit.subject);
            }
        }
    }
    work.hours = hours
        .into_iter()
        .map(|((hour, agent), n)| (hour, agent.map(str::to_string), n))
        .collect();
    work.weeks = weeks
        .into_values()
        .rev()
        .map(|(at, title, n)| (at, clean(title), n))
        .collect();
    work
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::work::{Kind, Note};
    use std::path::PathBuf;
    use std::process::Command;

    const NOW: i64 = 1_800_000_000;
    const CLAUDE: &str = "Claude <noreply@anthropic.com>";
    const CODEX: &str = "Codex <noreply@openai.com>";

    struct Repo(PathBuf);

    impl Repo {
        fn new(name: &str) -> Repo {
            let folder = std::env::temp_dir().join(format!("work-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let repo = Repo(folder);
            repo.git(0, &["init", "-qb", "main"]);
            repo.commit(100 * DAY / MINUTE, "Start", None);
            repo
        }

        fn git(&self, ago: i64, args: &[&str]) {
            let date = format!("{} +0000", NOW - ago * MINUTE);
            let output = Command::new("git")
                .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com"])
                .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
                .args(args)
                .env("GIT_AUTHOR_DATE", &date)
                .env("GIT_COMMITTER_DATE", &date)
                .current_dir(&self.0)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        fn commit(&self, ago: i64, subject: &str, with: Option<&str>) {
            // `folder/What was done` is a commit in that folder.
            let (folder, subject) = subject.split_once('/').unwrap_or((".", subject));
            std::fs::create_dir_all(self.0.join(folder)).unwrap();
            std::fs::write(self.0.join(folder).join(format!("{ago}")), subject).unwrap();
            self.git(ago, &["add", "."]);
            let with = with.map(|agent| format!("Co-Authored-By: {agent}"));
            let mut args = vec!["commit", "-qm", subject];
            if let Some(with) = &with {
                args.extend(["-m", with]);
            }
            self.git(ago, &args);
        }

        fn commit_as(&self, who: &str, ago: i64, subject: &str) {
            let (folder, subject) = subject.split_once('/').unwrap();
            std::fs::create_dir_all(self.0.join(folder)).unwrap();
            std::fs::write(self.0.join(folder).join(who), subject).unwrap();
            self.git(ago, &["add", "."]);
            let name = format!("user.name={who}");
            let args = ["-c", &name, "-c", "user.email=x@example.com"];
            self.git(ago, &[&args[..], &["commit", "-qm", subject]].concat());
        }

        fn branch(&self, name: &str, title: &str, with: &str, ago: &[i64]) {
            self.git(0, &["checkout", "-qb", name, "main"]);
            for ago in ago {
                self.commit(*ago, title, Some(with));
            }
            self.git(0, &["checkout", "-q", "main"]);
        }

        fn merge(&self, name: &str, title: &str, ago: i64) {
            let subject = format!("Merge pull request #1 from ada/{name}");
            self.git(
                ago,
                &["merge", "-q", "--no-ff", name, "-m", &subject, "-m", title],
            );
        }

        fn read(&self) -> Work {
            self.read_with(Told::default())
        }

        fn read_with(&self, told: Told) -> Work {
            self.git(0, &["config", "user.name", "Ada"]);
            self.git(0, &["config", "user.email", "ada@example.com"]);
            let refs = git::refs(&self.0).unwrap();
            let is_shared = !told.mates.is_empty();
            History::read(&self.0, &refs, is_shared, NOW).unwrap().with(
                &told,
                &Topics::default(),
                &Pulls::default(),
                "",
            )
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn drawn(work: &Work) -> Vec<String> {
        let ago = |at: i64| (NOW - at) / MINUTE;
        work.tasks
            .iter()
            .map(|task| {
                let parts: Vec<_> = task
                    .parts
                    .iter()
                    .map(|(from, to)| format!("{}-{}", ago(*from), ago(*to)))
                    .collect();
                format!(
                    "{}, {:?}, {}, {}",
                    task.title,
                    task.state,
                    task.agent.as_deref().unwrap_or("nobody"),
                    parts.join(" "),
                )
            })
            .collect()
    }

    #[test]
    fn a_task_goes_on_from_the_one_that_its_branch_began_on() {
        let repo = Repo::new("from");
        repo.branch("a", "Prices", CLAUDE, &[90, 80]);
        repo.merge("a", "Prices", 70);
        repo.branch("b", "Refunds", CODEX, &[60]);
        repo.branch("c", "Coupons", CLAUDE, &[50]);
        let work = repo.read();
        let from = |title: &str| {
            let task = work.tasks.iter().find(|task| task.title == title)?;
            Some(work.tasks[task.from?].title.as_str())
        };
        assert_eq!(from("Prices"), None);
        assert_eq!(
            (from("Refunds"), from("Coupons")),
            (Some("Prices"), Some("Prices"))
        );
    }

    #[test]
    fn what_landed_goes_into_the_work_that_merged_the_main_branch_after_it() {
        let repo = Repo::new("taken");
        repo.branch("a", "Prices", CLAUDE, &[95]);
        repo.merge("a", "Prices", 90);
        repo.branch("long", "Refunds", CODEX, &[80]);
        repo.branch("b", "Coupons", CLAUDE, &[70]);
        repo.merge("b", "Coupons", 60);
        repo.git(0, &["checkout", "-q", "long"]);
        repo.git(50, &["merge", "-q", "main", "-m", "Merge main"]);
        repo.git(0, &["checkout", "-q", "main"]);
        repo.merge("long", "Refunds", 40);
        let work = repo.read();
        let takes = work.tasks.iter().map(|task| {
            let took = task.takes.iter();
            let took = took.map(|(at, n)| ((NOW - at) / MINUTE, work.tasks[*n].title.as_str()));
            (task.title.as_str(), took.collect::<Vec<_>>())
        });
        assert_eq!(
            takes.collect::<Vec<_>>(),
            [
                ("Prices", vec![]),
                ("Refunds", vec![(50, "Coupons")]),
                ("Coupons", vec![])
            ]
        );
    }

    #[test]
    fn what_was_sorted_before_it_was_looked_over_is_asked_about_once_more() {
        let repo = Repo::new("sorted");
        repo.branch("a", "Prices", CLAUDE, &[90]);
        repo.read();
        let refs = git::refs(&repo.0).unwrap();
        let history = History::read(&repo.0, &refs, false, NOW).unwrap();
        let tip = history.tasks[0].commits[0].clone();
        let mut kept = serde_json::json!({"asked": 1, "of": {tip: "Shop"}});
        let mut asked = || {
            let topics = serde_json::from_value(kept.clone()).unwrap();
            kept["is_looked_over"] = true.into();
            let work = history.with(&Told::default(), &topics, &Pulls::default(), "");
            assert_eq!(work.tasks[0].topic, "Shop");
            work.untold.len()
        };
        assert_eq!((asked(), asked()), (1, 0));
    }

    #[test]
    fn every_task_keeps_its_name() {
        let repo = Repo::new("follow");
        repo.branch("cart", "cart/Empty the cart", CLAUDE, &[900, 850]);
        repo.merge("cart", "Empty the cart", 840);
        repo.branch("total", "cart/Show the total", CLAUDE, &[800, 760]);
        repo.merge("total", "Show the total", 750);
        repo.branch("coupon", "coupons/Take a coupon", CODEX, &[600, 550, 300]);
        repo.branch("code", "coupons/Read a code", CODEX, &[200]);
        let work = repo.read();
        assert_eq!(
            drawn(&work),
            [
                "Empty the cart, Merged, claude, 900-840",
                "Show the total, Merged, claude, 800-750",
                "Take a coupon, Open, codex, 600-550 300-300",
                "Read a code, Open, codex, 200-200",
            ]
        );
        assert_eq!(work.log[0].title, "Read a code");
        assert_eq!(work.log.len(), 8);
    }

    #[test]
    fn work_that_landed_ends_there_when_other_work_went_on_from_its_branch() {
        let repo = Repo::new("stacked");
        repo.branch("first", "Prices", CLAUDE, &[90]);
        repo.git(0, &["checkout", "-qb", "second", "first"]);
        repo.commit(60, "Coupons", Some(CLAUDE));
        repo.git(0, &["checkout", "-q", "main"]);
        for (ago, branch, title) in [(80, "first", "Prices (#1)"), (50, "second", "Coupons (#2)")] {
            repo.git(0, &["merge", "-q", "--squash", branch]);
            repo.git(ago, &["commit", "-qm", title]);
        }
        let work = repo.read();
        let ends = work.tasks.iter().map(|task| {
            let (_, end) = task.parts.last().unwrap();
            (task.title.as_str(), (NOW - end) / MINUTE)
        });
        assert_eq!(ends.collect::<Vec<_>>(), [("Coupons", 50), ("Prices", 80)]);
    }

    #[test]
    fn a_squashed_branch_is_the_commit_it_became() {
        let repo = Repo::new("squash");
        repo.branch("search", "Search pages", CLAUDE, &[400, 350]);
        repo.git(0, &["merge", "-q", "--squash", "search"]);
        repo.git(
            340,
            &["commit", "-qm", "feat(site): Search every page (#12)"],
        );
        let work = repo.read();
        assert_eq!(drawn(&work), ["Search every page, Merged, claude, 400-340"]);
        assert_eq!(work.log.len(), 1);
    }

    #[test]
    fn work_that_was_undone_did_not_succeed() {
        let repo = Repo::new("undone");
        repo.commit(300, "Round the total (#3)", Some(CLAUDE));
        repo.commit(200, "Revert \"Round the total (#3)\" (#4)", Some(CLAUDE));
        assert_eq!(
            drawn(&repo.read()),
            ["Round the total, Reverted, claude, 300-300"]
        );
    }

    #[test]
    fn what_the_agent_said_names_the_work_and_adds_what_no_commit_shows() {
        let repo = Repo::new("told");
        repo.branch("fix", "wip", CLAUDE, &[90, 80]);
        let refs = git::refs(&repo.0).unwrap();
        let tip = |branch: &str| {
            let mut lines = refs.lines();
            let line = lines.find(|line| line.contains(branch)).unwrap();
            line.split('\t').next().unwrap()
        };
        let (tip, main) = (tip("refs/heads/fix"), tip("refs/heads/main"));
        let job = |goal: &str, topic: &str, state, ago: (i64, i64)| Job {
            agent: "codex".to_string(),
            goal: goal.to_string(),
            topic: topic.to_string(),
            state,
            began: NOW - ago.0 * MINUTE,
            at: NOW - ago.1 * MINUTE,
            files: [("cart/a.rs".to_string(), NOW)].into(),
            touched: [("cart/a.rs".to_string(), NOW)].into(),
            ..Job::default()
        };
        let told = [
            Job {
                tip: tip.to_string(),
                ..job("Round refunds down", "payments", Stage::Yours, (100, 70))
            },
            job("Sort the log", "log", Stage::Working, (60, 1)),
            Job {
                id: "retry".to_string(),
                ..job("Retry at once", "payments", Stage::Dropped, (50, 40))
            },
            Job {
                tip: main.to_string(),
                ..job("", "", Stage::Yours, (30, 20))
            },
            job("Write the guide", "docs", Stage::Waiting, (0, 0)),
            Job {
                touched: Default::default(),
                ..job("Never begun", "docs", Stage::Dropped, (10, 10))
            },
        ];
        let mine = Records {
            work: told.into(),
            notes: vec![Note {
                kind: Kind::DeadEnd,
                work: "retry".to_string(),
                line: "The provider refuses it".to_string(),
                ..Note::default()
            }],
            ..Records::default()
        };
        let work = repo.read_with(Told {
            mine,
            ..Told::default()
        });
        assert_eq!(
            drawn(&work),
            [
                "Round refunds down, Open, claude, 100-70",
                "Sort the log, Open, codex, 60-1",
                "Retry at once, Dropped, codex, 50-40",
                "a.rs, Open, codex, 30-20",
            ]
        );
        assert_eq!(work.tasks[1].is_working, Some(true));
        assert_eq!(work.tasks[2].why, "The provider refuses it");
    }

    #[test]
    fn open_work_for_one_issue_or_on_one_branch_is_one_task_and_a_like_name_is_not_enough() {
        let task = |title: &str, is_for: &str, issue: u64, branch: &str| Task {
            title: title.to_string(),
            is_for: [format!("me {title}"), is_for.to_string()],
            branch: branch.to_string(),
            pull: (issue != 0).then(|| Pull {
                issue,
                ..Pull::default()
            }),
            state: State::Open,
            ..Task::default()
        };
        let mut tasks = [
            task("Round down", "#12", 0, ""),
            task("Test the total", "", 0, "round"),
            task("Round it down", "", 0, "other"),
            task("Refunds", "", 12, "round"),
            task("Lower the refund", "me Refunds", 0, ""),
        ];
        join(&mut tasks);
        assert_eq!(tasks.map(|task| task.same), [0, 0, 2, 0, 0]);
    }

    #[test]
    fn work_on_the_main_branch_is_drawn_and_the_work_of_others_is_not() {
        let repo = Repo::new("direct");
        repo.commit(200, "Write the guide", Some(CODEX));
        repo.git(
            150,
            &[
                "-c",
                "user.name=Bo",
                "-c",
                "user.email=bo@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "Change the colours",
            ],
        );
        repo.git(100, &["tag", "-a", "v1", "-m", "v1"]);
        let work = repo.read();
        assert_eq!(drawn(&work), ["Write the guide, Direct, codex, 200-200"]);
        assert_eq!(work.releases[0].name, "v1");
        assert_eq!(work.releases[0].task, 0);
        assert_eq!(work.last, NOW - 200 * MINUTE);
    }

    #[test]
    fn the_work_of_a_teammate_is_theirs_and_that_of_a_stranger_is_not_shown() {
        let repo = Repo::new("mates");
        for (who, name, title) in [
            ("Minseo", "receipt", "pay/Send receipts"),
            ("Eve", "logo", "pay/Change the logo"),
        ] {
            repo.git(0, &["checkout", "-qb", name, "main"]);
            repo.commit_as(who, 90, title);
            repo.git(0, &["checkout", "-q", "main"]);
        }
        let mate = Mate {
            name: "Minseo".to_string(),
            records: Records {
                work: vec![Job {
                    agent: "codex".to_string(),
                    goal: "Colour the calendar".to_string(),
                    topic: "calendar".to_string(),
                    began: NOW - 50 * MINUTE,
                    at: NOW - 10 * MINUTE,
                    files: [("a.rs".to_string(), NOW)].into(),
                    was_seen: true,
                    ..Job::default()
                }],
                ..Records::default()
            },
        };
        let work = repo.read_with(Told {
            mates: vec![mate],
            ..Told::default()
        });
        let shown: Vec<_> = work
            .tasks
            .iter()
            .map(|task| (task.title.as_str(), task.person.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Send receipts", Some("Minseo")),
                ("Colour the calendar", Some("Minseo"))
            ]
        );
    }

    #[test]
    fn what_a_teammate_wrote_on_my_branch_is_theirs() {
        let repo = Repo::new("beside");
        repo.branch("refund", "pay/Refund it", CLAUDE, &[90]);
        repo.git(0, &["checkout", "-q", "refund"]);
        repo.commit_as("Minseo", 60, "pay/Round it");
        repo.commit_as("Eve", 30, "pay/Break it");
        repo.git(0, &["checkout", "-q", "main"]);
        let mate = Mate {
            name: "Minseo".to_string(),
            records: Records::default(),
        };
        let work = repo.read_with(Told {
            mates: vec![mate],
            ..Told::default()
        });
        let log = work.log.iter();
        let log: Vec<_> = log
            .map(|entry| (entry.title.as_str(), entry.person.as_deref()))
            .collect();
        assert_eq!(log, [("Round it", Some("Minseo")), ("Refund it", None)]);
        assert_eq!(work.tasks.len(), 1);
    }

    #[test]
    fn a_teammate_who_signs_with_another_name_is_known_by_their_branch() {
        let repo = Repo::new("branches");
        for (who, branch) in [("minseo-k", "receipt"), ("Jihun", "logo")] {
            repo.git(0, &["checkout", "-qb", branch, "main"]);
            repo.commit_as(who, 90, "pay/Change it");
            let its = format!("refs/remotes/origin/{branch}");
            repo.git(0, &["update-ref", &its, "HEAD"]);
            repo.git(0, &["checkout", "-q", "main"]);
        }
        let on = |branch: &str, goal: &str| Job {
            goal: goal.to_string(),
            branch: branch.to_string(),
            began: NOW - 95 * MINUTE,
            at: NOW - 80 * MINUTE,
            files: [("pay".to_string(), NOW)].into(),
            was_seen: true,
            ..Job::default()
        };
        let mate = |name: &str, work: Vec<Job>| Mate {
            name: name.to_string(),
            records: Records {
                work,
                ..Records::default()
            },
        };
        let work = repo.read_with(Told {
            mates: vec![
                mate("Jihun", vec![]),
                mate(
                    "Minseo",
                    vec![on("receipt", "Send receipts"), on("logo", "Mine")],
                ),
            ],
            ..Told::default()
        });
        let whose = |title: &str| {
            let task = work.tasks.iter().find(|task| task.title == title);
            task.and_then(|task| task.person.clone())
        };
        assert_eq!(whose("Send receipts").as_deref(), Some("Minseo"));
        assert_eq!(whose("Change it").as_deref(), Some("Jihun"));
    }

    #[test]
    fn a_title_is_what_a_person_would_call_the_work() {
        for (subject, title) in [
            ("Add a door (#12)", "Add a door"),
            ("fix(api)!: Close the door (#3)", "Close the door"),
            ("Door: open and close", "Door: open and close"),
            ("Merge pull request #1 from ada/work/new-door", "new-door"),
        ] {
            assert_eq!(clean(subject), title);
        }
    }
}
