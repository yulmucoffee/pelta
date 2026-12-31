use super::hidden::Hidden;
use super::told::{self, Stage, Told, Written};
use super::topics::Topics;
use super::work::{History, Untold, Work};
use crate::core::checkout::Checkout;
use crate::core::courier::on_github;
use crate::core::desk::{self, Desk};
use crate::core::faces::{Faces, Person};
use crate::core::issues::Issues;
use crate::core::ledger::TURN;
use crate::core::nearby::below;
use crate::core::person::Tongue;
use crate::core::pulls::{Pulls, Waiting};
use crate::core::{git, tend};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const MOST: usize = 64;
const AT_ONCE: usize = 8;
pub struct Repository<'a> {
    pub key: String,
    project: &'a Path,
    pub folder: &'a Path,
    pub name: &'a str,
    pub work: &'a Work,
    pub told: &'a Told,
    pub place: &'a str,
    pub is_being_sorted: bool,
}

struct Read {
    refs: String,
    name: String,
    origin: Option<String>,
    on_github: Option<String>,
    history: Option<History>,
    desk: Option<Desk>,
    written: Written,
    told: Told,
    topics: Topics,
    work: Work,
}

/// What was read stays until a branch moves or an agent tells more, so looking again costs one git
/// call for each repository, and hearing whether there is more costs none.
#[derive(Default)]
pub struct Repositories {
    found: Vec<(PathBuf, PathBuf)>,
    read: HashMap<PathBuf, Read>,
    pulls: Pulls,
    pub faces: Faces,
    sorting: Option<PathBuf>,
}

pub struct Unsorted {
    project: PathBuf,
    desk: Desk,
    untold: Vec<Untold>,
    unnamed: Vec<String>,
    tongue: Tongue,
}

pub struct Sorted {
    project: PathBuf,
    topics: Topics,
}

impl Unsorted {
    pub fn sort(self) -> Sorted {
        Sorted {
            topics: Topics::sort(&self.desk, &self.untold, &self.unnamed, self.tongue),
            project: self.project,
        }
    }
}

impl Repositories {
    pub fn learn(&mut self, pulls: Pulls, faces: Faces) {
        self.pulls = pulls;
        self.faces = faces;
        for read in self.read.values_mut() {
            read.tell(&self.pulls);
        }
    }

    /// GitHub is asked about nothing that is kept off the page.
    fn asked_about<'a>(
        &'a self,
        hidden: &'a Hidden,
    ) -> impl Iterator<Item = (&'a Path, &'a Read, &'a str, &'a History)> {
        self.found.iter().filter_map(|(project, folder)| {
            let read = self.read.get(project)?;
            let (place, history) = read.asked_about()?;
            let is_hidden = hidden.has(&key(read.origin.as_deref(), project));
            (!is_hidden).then_some((folder.as_path(), read, place, history))
        })
    }

    pub fn to_ask(&self, hidden: &Hidden, now: i64) -> (Pulls, Vec<Waiting>) {
        let of_each = self.asked_about(hidden).map(|(_, read, place, history)| {
            let elsewhere = history
                .elsewhere(&read.told, now)
                .map(|branch| (branch, ""));
            let waiting = history.waiting(now).into_iter().chain(elsewhere);
            waiting.map(move |(branch, tip)| Waiting {
                place: place.to_string(),
                branch: branch.to_string(),
                tip: tip.to_string(),
            })
        });
        let mut waiting: Vec<Waiting> = of_each.flatten().collect();
        waiting.sort();
        waiting.dedup();
        (self.pulls.clone(), self.pulls.due(waiting))
    }

    /// The next project with work that is about no part of it yet, or has no name in the page's language.
    pub fn next_to_sort(&mut self, hidden: &Hidden, tongue: Tongue) -> Option<Unsorted> {
        let shown = self.shown();
        let mut shown: Vec<_> = shown.iter().filter(|one| !hidden.has(&one.key)).collect();
        shown.sort_by_key(|one| std::cmp::Reverse(one.work.last));
        let unsorted = shown.into_iter().find_map(|one| {
            let read = &self.read[one.project];
            let unnamed = read.topics.unnamed(&one.work.unnamed, tongue);
            let is_due = read.topics.is_due(&one.work.untold, &unnamed);
            let desk = Desk::around(one.folder).filter(|_| is_due)?;
            Some(Unsorted {
                project: one.project.to_path_buf(),
                desk,
                untold: one.work.untold.clone(),
                unnamed,
                tongue,
            })
        })?;
        self.sorting = Some(unsorted.project.clone());
        Some(unsorted)
    }

    pub fn sorted(&mut self, one: Sorted) {
        self.sorting = None;
        if let Some(read) = self.read.get_mut(&one.project) {
            read.topics = one.topics;
            read.tell(&self.pulls);
        }
    }

    pub fn places(&self, hidden: &Hidden) -> Vec<(Desk, String)> {
        self.asked_about(hidden)
            .filter_map(|(folder, _, place, _)| Some((Desk::around(folder)?, place.to_string())))
            .collect()
    }

    pub fn unseen(&self, hidden: &Hidden) -> Vec<Person> {
        let mut people = Vec::new();
        let is_shared = |read: &Read| !read.told.mates.is_empty();
        let asked = self.asked_about(hidden);
        for (_, read, place, history) in asked.filter(|(_, read, ..)| is_shared(read)) {
            // Without a commit that carries the name, whose picture it is would be a guess.
            let mut signed: HashMap<String, String> =
                history.signed(&read.told).into_iter().collect();
            let mut person = |name: &str| Person {
                place: place.to_string(),
                name: name.to_string(),
                commit: signed.remove(name).unwrap_or_default(),
            };
            people.push(person(""));
            let mut mates: Vec<_> = read.told.mates.iter().collect();
            mates.sort_by_key(|mate| {
                std::cmp::Reverse(mate.records.work.iter().map(|job| job.at).max())
            });
            let mates = mates.into_iter().map(|mate| person(&mate.name));
            people.extend(mates.filter(|one| !one.commit.is_empty()));
        }
        self.faces.due(people)
    }

    pub fn look(&mut self, folders: &[PathBuf], now: i64) {
        self.found = find(folders);
        let found = &self.found;
        self.read
            .retain(|project, _| found.iter().any(|(other, _)| other == project));

        for some in self.found.chunks(AT_ONCE) {
            let (read, pulls) = (&self.read, &self.pulls);
            let fresh: Vec<(PathBuf, Read)> = std::thread::scope(|scope| {
                let looking: Vec<_> = some
                    .iter()
                    .map(|(project, folder)| {
                        scope.spawn(move || {
                            let refs = git::refs(folder)?;
                            let is_as_read =
                                |read: &Read| read.refs == refs && !read.has_run_out(now);
                            if read.get(project).is_some_and(is_as_read) {
                                return None;
                            }
                            Some((project.clone(), read_one(folder, refs, pulls, now)))
                        })
                    })
                    .collect();
                looking
                    .into_iter()
                    .filter_map(|one| one.join().ok().flatten())
                    .collect()
            });
            self.read.extend(fresh);
        }
    }

    pub fn hear(&mut self) -> bool {
        self.found.iter().fold(false, |is_more, (project, folder)| {
            let read = self.read.get_mut(project);
            read.is_some_and(|read| read.hear(folder, &self.pulls)) || is_more
        })
    }

    pub fn shown(&self) -> Vec<Repository<'_>> {
        let mut newest: HashMap<&str, i64> = HashMap::new();
        for read in self.read.values().filter(|read| read.history.is_some()) {
            if let Some(origin) = &read.origin {
                let last = newest.entry(origin).or_default();
                *last = read.work.last.max(*last);
            }
        }
        let mut shown = HashSet::new();
        self.found
            .iter()
            .filter_map(|(project, folder)| {
                let read = self.read.get(project)?;
                read.history.as_ref()?;
                if let Some(origin) = &read.origin {
                    if newest.get(origin.as_str()) != Some(&read.work.last) || !shown.insert(origin)
                    {
                        return None;
                    }
                }
                Some(Repository {
                    key: key(read.origin.as_deref(), project),
                    project,
                    is_being_sorted: self.sorting.as_ref() == Some(project),
                    folder,
                    name: &read.name,
                    work: &read.work,
                    told: &read.told,
                    place: read.on_github.as_deref().unwrap_or_default(),
                })
            })
            .collect()
    }
}

fn find(folders: &[PathBuf]) -> Vec<(PathBuf, PathBuf)> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for at in folders.iter().flat_map(|folder| below(folder)) {
        if let Some(project) = Checkout::around(&at).map(|checkout| checkout.shared) {
            if seen.insert(project.clone()) {
                found.push((project, at));
            }
        }
    }
    found.truncate(MOST);
    found
}

/// What a project is known by, so that every clone of it is the same one.
fn key(origin: Option<&str>, project: &Path) -> String {
    match origin {
        Some(origin) => origin.to_lowercase(),
        None => project.to_string_lossy().into_owned(),
    }
}

fn name(origin: Option<&str>, folder: &Path) -> String {
    let name = origin.and_then(|origin| origin.rsplit('/').next());
    let of_folder = || Some(folder.file_name()?.to_string_lossy().into_owned());
    name.map(str::to_string)
        .or_else(of_folder)
        .unwrap_or_default()
}

/// The key and the name of every project there is, without reading what was done in it.
pub fn known() -> Vec<(String, String)> {
    let mut known: Vec<(String, String)> = Vec::new();
    for (project, folder) in find(&desk::folders()) {
        let origin = git::origin(&folder).as_deref().and_then(place);
        let key = key(origin.as_deref(), &project);
        if !known.iter().any(|(other, _)| *other == key) {
            known.push((key, name(origin.as_deref(), &folder)));
        }
    }
    known
}

impl Read {
    fn hear(&mut self, folder: &Path, pulls: &Pulls) -> bool {
        if self.desk.is_none() {
            self.desk = told::desk(folder);
        }
        let Some(desk) = &self.desk else {
            return false;
        };
        let written = told::written(desk);
        if written == self.written {
            return false;
        }
        self.written = written;
        let told = Told::of(desk);
        if told == self.told {
            return false;
        }
        if told.mates.is_empty() != self.told.mates.is_empty() {
            // The commits of others were left out until now, so the next look reads them again.
            self.refs.clear();
        }
        self.told = told;
        self.tell(pulls);
        true
    }

    fn has_run_out(&self, now: i64) -> bool {
        let mut mine = self.told.mine.work.iter();
        mine.any(|job| job.state == Stage::Working && now - job.at >= TURN)
    }

    fn tell(&mut self, pulls: &Pulls) {
        if let Some(history) = &self.history {
            let place = self.on_github.as_deref().unwrap_or_default();
            self.work = history.with(&self.told, &self.topics, pulls, place);
        }
    }

    fn asked_about(&self) -> Option<(&str, &History)> {
        let desk = self.desk.as_ref();
        let is_unwanted = desk.is_some_and(|desk| Issues::of(desk).wanted == Some(false));
        let history = self.history.as_ref().filter(|_| !is_unwanted)?;
        Some((self.on_github.as_deref()?, history))
    }
}

fn read_one(folder: &Path, refs: String, pulls: &Pulls, now: i64) -> Read {
    let address = git::origin(folder);
    let origin = address.as_deref().and_then(place);
    let name = name(origin.as_deref(), folder);
    let desk = told::desk(folder);
    if let Some(desk) = &desk {
        // A branch moved or a turn ran out, with no agent there to notice.
        tend::look(desk);
    }
    let told = desk.as_ref().map(Told::of).unwrap_or_default();
    let mut read = Read {
        history: History::read(folder, &refs, !told.mates.is_empty(), now),
        on_github: address.as_deref().and_then(on_github),
        origin: origin.map(|origin| origin.to_lowercase()),
        written: desk.as_ref().map(told::written).unwrap_or_default(),
        told,
        topics: Desk::around(folder)
            .map(|desk| Topics::of(&desk))
            .unwrap_or_default(),
        work: Work::default(),
        desk,
        name,
        refs,
    };
    read.tell(pulls);
    read
}

fn place(origin: &str) -> Option<String> {
    let origin = origin.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = origin.rsplit(['/', ':']).filter(|part| !part.is_empty());
    let (name, owner) = (parts.next()?, parts.next()?);
    Some(format!("{owner}/{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_of_one_repository_are_the_same_place() {
        for origin in [
            "https://github.com/me/shop.git",
            "https://user@github.com/me/shop/",
            "git@github.com:me/shop.git",
            "ssh://git@github.com/me/shop",
        ] {
            assert_eq!(place(origin).as_deref(), Some("me/shop"), "{origin}");
        }
    }
}
