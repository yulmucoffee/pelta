use super::repositories;
use super::work::{Shown, SHORT};
use crate::core::{cannot, done, Outcome};
use std::collections::BTreeMap;
use std::path::Path;

/// As many as an agent reads at once.
const MOST: usize = 60;

fn is_without(task: &&Shown) -> bool {
    task.topic.is_empty() && !task.commit.is_empty()
}

fn last(task: &Shown) -> i64 {
    task.parts.last().map_or(0, |(_, to)| *to)
}

/// What the lines of the screen are called here, and the work that is on none of them.
pub fn list(folder: &Path) -> Outcome {
    let Some(tasks) = repositories::tasks_in(folder) else {
        return cannot(
            "there is no work in this folder",
            "cd into the project it is about",
        );
    };
    let mut topics: BTreeMap<&str, usize> = BTreeMap::new();
    for task in &tasks {
        *topics.entry(&task.topic).or_default() += 1;
    }
    topics.remove("");
    let mut said: Vec<String> = match topics.is_empty() {
        true => vec!["no topics here yet".to_string()],
        false => topics
            .iter()
            .map(|(topic, n)| format!("{topic}: {n}"))
            .collect(),
    };
    let mut without: Vec<&Shown> = tasks.iter().filter(is_without).collect();
    without.sort_by_key(|task| std::cmp::Reverse(last(task)));
    let older = without.len().saturating_sub(MOST);
    without.truncate(MOST);
    if !without.is_empty() {
        said.push("work without one:".to_string());
        said.extend(
            without
                .iter()
                .map(|task| format!("  {} {}", &task.commit[..SHORT], task.title)),
        );
        if older > 0 {
            said.push(format!("  and {older} from before these"));
        }
    }
    said.push("`pelta topics \"<topic>\" <topic or commit>...` puts them under one. About five broad ones do for a whole project".to_string());
    done(said.join("\n"))
}
