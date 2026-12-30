//! What the commits of a repository say about the work done in it, as lines. One line is one goal.
//!
//! A task ends when it reaches the main branch. Tasks that overlap, or follow each other without a
//! real pause, were one stretch of work toward one thing, so they make one line, named after the
//! latest of them. A branch that was put away for a day and taken up again is a goal of its own.

use crate::core::agent;
use crate::core::git;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// Lines go back a week. A little more is read, for what the first day started from.
const LINES: i64 = 8 * DAY;
const YEAR: i64 = 366 * DAY;
/// A longer pause between two commits is a rest, and work begun after one is another goal.
const REST: i64 = 2 * HOUR;
/// A branch left alone for longer than this was put away.
const PUT_AWAY: i64 = DAY;
/// Work that starts this soon after the commit it was cut from left there at once.
const AT_ONCE: i64 = 4 * HOUR;
/// How much of what a commit left behind has to be a branch's own for it to be that branch, landed.
const SAME: f64 = 0.6;
const LOG: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// On a branch that has not reached the main one.
    Open,
    Merged,
    /// Committed to the main branch directly, so nothing says when the goal was reached.
    Direct,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub agent: Option<&'static str>,
    pub title: String,
    pub state: State,
    /// When there was work, oldest first. Between two of them there was a rest.
    pub parts: Vec<(i64, i64)>,
    /// The line this work was started on, and when it left it.
    pub from: Option<(usize, i64)>,
    pub tasks: usize,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub at: i64,
    pub line: usize,
    pub agent: Option<&'static str>,
    pub title: String,
    pub state: State,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub at: i64,
    pub line: usize,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct Work {
    pub lines: Vec<Line>,
    pub log: Vec<Entry>,
    pub releases: Vec<Release>,
    /// Commits by hour and agent over the last year.
    pub hours: Vec<(i64, Option<&'static str>, usize)>,
    /// The last task of each week over the last year, and how many there were.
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
    agent: Option<&'static str>,
    subject: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    Me,
    /// Signed by an agent alone. Whose agent it was shows only where a person merged it.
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

struct Task {
    title: String,
    state: State,
    agent: Option<&'static str>,
    /// Commit times, oldest first.
    at: Vec<i64>,
    /// The commit its branch was cut from.
    base: Option<String>,
    /// The commit that brought it to the main branch.
    landed: Option<String>,
    log: Vec<(i64, Option<&'static str>, String)>,
}

type Commits = HashMap<String, Commit>;

/// `None` where git has nothing to say, such as a repository without a commit.
pub fn read(folder: &Path, refs: &str, now: i64) -> Option<Work> {
    let (name, email) = git::signature(folder);
    let me = Me { name, email };
    let commits = parse(&git::commits(folder, now - YEAR)?, &me);
    if commits.is_empty() {
        return None;
    }
    let branches = Branches::parse(refs);
    let tasks = tasks(
        &commits,
        &branches,
        now - LINES,
        || git::merges(folder, now - LINES).unwrap_or_default(),
        || git::changes(folder, now - LINES).unwrap_or_default(),
    );
    let mut work = lines(tasks, &commits, now - LINES);
    work.releases = releases(&work, &commits, &branches, now - LINES);
    over_the_year(&mut work, &commits);
    (work.last > 0).then_some(work)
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
                    agent: author.or_else(|| signer(with)),
                    subject: subject.to_string(),
                },
            ))
        })
        .collect()
}

fn signer(signatures: &str) -> Option<&'static str> {
    let signatures = signatures.to_ascii_lowercase();
    agent::all()
        .iter()
        .find(|agent| signatures.contains(agent.signs_as()))
        .map(|agent| agent.name())
}

#[derive(Default)]
struct Branches {
    /// The main branch, here and where it was cloned from. Either may be ahead.
    main: Vec<String>,
    others: Vec<String>,
    /// Commit, name and time.
    tags: Vec<(String, String, i64)>,
}

impl Branches {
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
        let main = named
            .into_iter()
            .chain(["main", "master"])
            .find(|branch| heads.iter().any(|(name, _)| is(name, branch)))
            .or_else(|| {
                heads
                    .first()
                    .and_then(|(name, _)| name.strip_prefix("refs/heads/"))
            })
            .unwrap_or_default();
        let (main, others): (Vec<_>, Vec<_>) = heads.iter().partition(|(name, _)| is(name, main));
        let ids = |list: Vec<&(&str, &str)>| list.iter().map(|(_, id)| id.to_string()).collect();
        Branches {
            main: ids(main),
            others: ids(others),
            tags,
        }
    }
}

/// Every commit reached from `from` that is not in `seen` yet, which it joins.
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

/// The main branch as a person walks it: each commit's first parent, oldest first.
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
    since: i64,
    merges: impl FnOnce() -> String,
    changes: impl FnOnce() -> String,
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
        if commit.who == Who::Other {
            continue;
        }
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
        if let Some(mut task) = task(commits, &own, state, title) {
            task.landed = Some(id.to_string());
            if !is_merge {
                task.log = vec![(commit.committed, task.agent, clean(&commit.subject))];
            }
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
    if open.is_empty() {
        return tasks;
    }
    let text = changes();
    let left = Leftovers::new(&text);
    for own in open {
        let Some(branch) = task(commits, &own, State::Open, None) else {
            continue;
        };
        let landed = tasks
            .iter_mut()
            .filter(|task| task.landed.is_some())
            .find(|task| is_landing_of(commits, task, &own, &left));
        match landed {
            Some(task) => {
                task.at.extend(branch.at);
                task.at.sort_unstable();
                task.base = branch.base;
                task.agent = task.agent.or(branch.agent);
            }
            None => tasks.push(branch),
        }
    }
    tasks
}

/// One task from the commits that are its own. `None` when none of them is mine or an agent's.
fn task(commits: &Commits, own: &[&str], state: State, title: Option<String>) -> Option<Task> {
    let mut mine: Vec<&str> = own
        .iter()
        .copied()
        .filter(|id| commits[*id].who != Who::Other)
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
    let oldest = wrote
        .first()
        .map(|commit| commit.parents.first())
        .unwrap_or_else(|| commits[first].parents.first());
    Some(Task {
        title: title
            .or_else(|| wrote.last().map(|commit| clean(&commit.subject)))
            .unwrap_or_else(|| clean(&commits[first].subject)),
        state,
        agent: most(wrote.iter().map(|commit| commit.agent)),
        at,
        base: oldest.cloned().filter(|id| !id.is_empty()),
        landed: None,
        log: wrote
            .iter()
            .map(|commit| (commit.committed, commit.agent, clean(&commit.subject)))
            .collect(),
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
    // A merge says itself which commits it brought.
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

/// The first line of each merge's message. A hosting site puts the pull request's title there.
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

/// The number a hosting site adds to the subject of a squashed pull request, and where it starts.
fn pull_request(subject: &str) -> Option<usize> {
    let at = subject.rfind(" (#")?;
    let number = subject[at + 3..].strip_suffix(')')?;
    (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(at)
}

/// What a person would call a commit: without the marks that sites and habits put around it.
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

fn lines(mut tasks: Vec<Task>, commits: &Commits, since: i64) -> Work {
    tasks.retain(|task| task.at.last().is_some_and(|last| *last >= since));
    tasks.sort_by_key(|task| task.at[0]);
    let was_put_away = |task: &Task| task.at.windows(2).any(|pair| pair[1] - pair[0] > PUT_AWAY);

    let mut groups: Vec<Vec<Task>> = Vec::new();
    let mut stretch: Option<(usize, i64)> = None;
    for task in tasks {
        let (first, last) = (task.at[0], task.at[task.at.len() - 1]);
        if was_put_away(&task) {
            groups.push(vec![task]);
            continue;
        }
        stretch = Some(match stretch {
            Some((group, end)) if first - end <= REST => {
                groups[group].push(task);
                (group, end.max(last))
            }
            _ => {
                groups.push(vec![task]);
                (groups.len() - 1, last)
            }
        });
    }

    let mut landed_on: HashMap<&str, usize> = HashMap::new();
    for (line, group) in groups.iter().enumerate() {
        for task in group {
            if let Some(id) = &task.landed {
                landed_on.insert(id, line);
            }
        }
    }
    let ends: Vec<i64> = groups
        .iter()
        .map(|group| group.iter().filter_map(|t| t.at.last()).max().copied())
        .map(Option::unwrap_or_default)
        .collect();
    let mut work = Work::default();
    for (line, group) in groups.iter().enumerate() {
        let mut at: Vec<i64> = group.iter().flat_map(|task| &task.at).copied().collect();
        at.sort_unstable();
        let latest = group
            .iter()
            .max_by_key(|task| task.at.last())
            .expect("a group is made with a task in it");
        let from = group[0].base.as_deref().and_then(|base| {
            let source = *landed_on.get(base)?;
            let cut = commits.get(base)?.committed;
            left_at(
                source != line,
                cut,
                at[0],
                ends[source],
                latest_state(&groups[source]),
            )
            .map(|at| (source, at))
        });
        work.lines.push(Line {
            agent: most(group.iter().map(|task| task.agent)),
            title: latest.title.clone(),
            state: latest.state,
            parts: parts(&at),
            from,
            tasks: group.len(),
        });
        for task in group {
            // What was finished goes by the name of the whole. Its steps matter only until then.
            let whole = (task.state == State::Merged).then_some(&task.title);
            for (at, agent, title) in &task.log {
                if *at >= since {
                    work.log.push(Entry {
                        at: *at,
                        line,
                        agent: *agent,
                        title: whole.unwrap_or(title).clone(),
                        state: task.state,
                    });
                }
            }
        }
    }
    work.log.sort_by_key(|entry| std::cmp::Reverse(entry.at));
    work.log.truncate(LOG);
    work
}

fn latest_state(group: &[Task]) -> State {
    group
        .iter()
        .max_by_key(|task| task.at.last())
        .map(|task| task.state)
        .unwrap_or(State::Open)
}

/// When a line left the one it was cut from. A goal that came long after a finished one starts on its own.
fn left_at(is_other: bool, cut: i64, first: i64, source_end: i64, source: State) -> Option<i64> {
    if !is_other || cut > first {
        return None;
    }
    if first - cut <= AT_ONCE {
        return Some(cut);
    }
    let still_there = source != State::Merged || source_end >= first;
    (still_there && first - source_end <= PUT_AWAY).then_some(first)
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
            // On the line of the goal that was the last to go into it.
            let when = commits.get(id)?.committed;
            let line = (0..work.lines.len())
                .filter(|line| work.lines[*line].parts[0].0 <= when)
                .max_by_key(|line| {
                    let parts = &work.lines[*line].parts;
                    parts
                        .iter()
                        .map(|(from, to)| if *to <= when { *to } else { when.min(*from) })
                        .max()
                })?;
            Some(Release {
                at: *at,
                line,
                name: name.clone(),
            })
        })
        .collect();
    found.sort_by_key(|release| release.at);
    found
}

fn over_the_year(work: &mut Work, commits: &Commits) {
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
        .map(|((hour, agent), n)| (hour, agent, n))
        .collect();
    work.weeks = weeks
        .into_values()
        .rev()
        .map(|(at, title, n)| (at, clean(title), n))
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    const NOW: i64 = 1_800_000_000;
    const CLAUDE: &str = "Claude <noreply@anthropic.com>";
    const CODEX: &str = "Codex <noreply@openai.com>";

    /// A repository whose commits are written at a chosen number of minutes before `NOW`.
    struct Repo(PathBuf);

    impl Repo {
        fn new(name: &str) -> Repo {
            let folder = std::env::temp_dir().join(format!("work-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let repo = Repo(folder);
            repo.git(0, &["init", "-qb", "main"]);
            repo.commit(20 * DAY / MINUTE, "Start", None);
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
            std::fs::write(self.0.join(format!("{ago}")), subject).unwrap();
            self.git(ago, &["add", "."]);
            let with = with.map(|agent| format!("Co-Authored-By: {agent}"));
            let mut args = vec!["commit", "-qm", subject];
            if let Some(with) = &with {
                args.extend(["-m", with]);
            }
            self.git(ago, &args);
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
            self.git(0, &["config", "user.name", "Ada"]);
            self.git(0, &["config", "user.email", "ada@example.com"]);
            read(&self.0, &git::refs(&self.0).unwrap(), NOW).unwrap()
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Each line as `title, state, tasks, agent, parts in minutes before now, from`.
    fn drawn(work: &Work) -> Vec<String> {
        let ago = |at: i64| (NOW - at) / MINUTE;
        work.lines
            .iter()
            .map(|line| {
                let parts: Vec<_> = line
                    .parts
                    .iter()
                    .map(|(from, to)| format!("{}-{}", ago(*from), ago(*to)))
                    .collect();
                format!(
                    "{}, {:?}, {}, {}, {}{}",
                    line.title,
                    line.state,
                    line.tasks,
                    line.agent.unwrap_or("nobody"),
                    parts.join(" "),
                    line.from
                        .map(|(source, at)| format!(", from {source} at {}", ago(at)))
                        .unwrap_or_default()
                )
            })
            .collect()
    }

    #[test]
    fn tasks_that_follow_each_other_are_one_line_and_a_rest_begins_another() {
        let repo = Repo::new("follow");
        repo.branch("cart", "Empty the cart", CLAUDE, &[900, 850]);
        repo.merge("cart", "Empty the cart", 840);
        repo.branch("total", "Show the total", CLAUDE, &[800, 760]);
        repo.merge("total", "Show the total", 750);
        repo.branch("coupon", "Take a coupon", CODEX, &[600, 550, 300]);
        let work = repo.read();
        assert_eq!(
            drawn(&work),
            [
                "Show the total, Merged, 2, claude, 900-750",
                "Take a coupon, Open, 1, codex, 600-550 300-300, from 0 at 750",
            ]
        );
        let log: Vec<_> = work.log.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(log[0], "Take a coupon");
        assert_eq!(log.len(), 7);
    }

    #[test]
    fn a_branch_taken_up_again_after_a_day_keeps_its_own_line() {
        let repo = Repo::new("again");
        repo.branch("old", "Move the store", CLAUDE, &[4000, 100]);
        repo.branch("new", "Fix the door", CLAUDE, &[120, 90]);
        assert_eq!(
            drawn(&repo.read()),
            [
                "Move the store, Open, 1, claude, 4000-4000 100-100",
                "Fix the door, Open, 1, claude, 120-90",
            ]
        );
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
        assert_eq!(
            drawn(&repo.read()),
            ["Search every page, Merged, 1, claude, 400-340"]
        );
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
        assert_eq!(drawn(&work), ["Write the guide, Direct, 1, codex, 200-200"]);
        assert_eq!(work.releases[0].name, "v1");
        assert_eq!(work.releases[0].line, 0);
        assert_eq!(work.last, NOW - 200 * MINUTE);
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
