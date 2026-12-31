use super::repositories;
use super::work::SHORT;
use crate::core::{cannot, done, Outcome};
use std::collections::BTreeMap;
use std::path::Path;

/// What the lines of the screen are called here, and the work that is on none of them.
pub fn list(folder: &Path) -> Outcome {
    let Some(tasks) = repositories::tasks_in(folder) else {
        return cannot(
            "there is no work in this folder",
            "cd into the project it is about",
        );
    };
    let mut topics: BTreeMap<&str, usize> = BTreeMap::new();
    let mine = tasks.iter().filter(|task| task.person.is_none());
    for task in mine.clone() {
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
    let without: Vec<String> = mine
        .filter(|task| task.topic.is_empty() && !task.commit.is_empty())
        .map(|task| format!("  {} {}", &task.commit[..SHORT], task.title))
        .collect();
    if !without.is_empty() {
        said.push("work without one:".to_string());
        said.extend(without);
    }
    said.push("`pelta topics \"<topic>\" <topic or commit>...` puts them under one. About five broad ones do for a whole project".to_string());
    done(said.join("\n"))
}
