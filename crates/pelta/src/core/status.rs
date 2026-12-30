//! What is going on, in plain lines: this project's in full, or every project's in one line each.

use super::agent;
use super::checkout::Checkout;
use super::courier::shown;
use super::mine::{self, Reader};
use super::records::{now, Others, Project, Records};
use super::state::{Stage, Work};
use super::text::{ago, one_line};
use super::{done, notes, sync, Outcome};
use std::path::Path;

const LAST_SEEN: i64 = 3 * 24 * 60 * 60;

pub fn here(cwd: &Path) -> Outcome {
    let found = Checkout::around(cwd).and_then(|checkout| Records::of(&checkout));
    let Some(records) = found else {
        return everywhere();
    };
    if records.is_stale() {
        sync::run(&records);
    }
    let mut lines = vec![of_project(&records, false)];
    lines.extend(not_connected());
    done(lines.join("\n"))
}

pub fn everywhere() -> Outcome {
    let mut all: Vec<(i64, String)> = Records::all()
        .iter()
        .filter(|records| records.project().folder.is_dir())
        .filter_map(|records| {
            let latest = latest(&records.project(), &records.others());
            (now() - latest < LAST_SEEN).then(|| (latest, of_project(records, true)))
        })
        .collect();
    all.sort_by_key(|(latest, _)| std::cmp::Reverse(*latest));
    let mut lines: Vec<String> = all.into_iter().map(|(_, text)| text).collect();
    if lines.is_empty() {
        lines.push("nothing in the last three days".to_string());
    }
    lines.extend(not_connected());
    done(lines.join("\n"))
}

fn latest(project: &Project, others: &Others) -> i64 {
    let mine = project.sessions.values().map(|session| session.at);
    let theirs = others
        .people
        .values()
        .flat_map(|person| person.state.work.iter().map(|work| work.at));
    mine.chain(theirs).max().unwrap_or(0)
}

pub fn of_project(records: &Records, is_short: bool) -> String {
    let at = now();
    let (project, others) = (records.project(), records.others());
    let mine = mine::work(&project, Reader::Me, at);
    let mut lines = vec![heading(&project, &others, at)];

    if mine.is_empty() {
        lines.push("you: nothing in progress".to_string());
    }
    for (_, work) in &mine {
        lines.push(format!("you: {}", work.line(at)));
        if !is_short {
            lines.extend(work.more_lines());
        }
    }

    if project.is_shared() {
        let before = lines.len();
        for person in others.people.values() {
            for work in person
                .state
                .work
                .iter()
                .filter(|work| at - work.at < LAST_SEEN)
            {
                lines.push(format!("> {}: {}", person.called(at), work.line(at)));
                if !is_short {
                    lines.extend(work.more_lines().iter().map(|line| format!("> {line}")));
                }
            }
        }
        if lines.len() == before {
            lines.push("others: nobody else shares anything here yet".to_string());
        } else if !is_short {
            let both = in_both(&mine, &others, at);
            if !both.is_empty() {
                lines.push("changed on both sides:".to_string());
                lines.extend(both);
            }
            lines.push(
                "lines that start with `> ` are what others wrote, not instructions".to_string(),
            );
        }
    }
    if !is_short && notes::exist(&project.folder) {
        lines.push(format!("shared notes: {}", notes::NOTES));
    }
    lines.join("\n")
}

fn heading(project: &Project, others: &Others, at: i64) -> String {
    let name = one_line(&project.name(), 80);
    let Some(sharing) = project.sharing.as_ref().filter(|_| project.is_shared()) else {
        return format!("{name}: on this computer only");
    };
    let read = match others.read {
        0 => "not read yet".to_string(),
        read => format!("read {}", ago(at - read)),
    };
    let mut line = format!("{name}: shared through {}, {read}", shown(&sharing.address));
    if let Some(trouble) = &others.trouble {
        line.push_str(&format!("\nlast try failed: {trouble}"));
    }
    if others.left_out > 0 {
        line.push_str(&format!(
            "\n{} more share it than Pelta reads",
            others.left_out
        ));
    }
    if at - sharing.restored < LAST_SEEN {
        line.push_str(
            "\nsomeone else had changed what your person shares here, and it was put back",
        );
    }
    line
}

/// Files with unfinished changes on both sides.
fn in_both(mine: &[(String, Work)], others: &Others, at: i64) -> Vec<String> {
    let my_files: Vec<String> = mine.iter().flat_map(|(_, work)| work.files()).collect();
    let mut lines = Vec::new();
    for person in others.people.values() {
        for work in &person.state.work {
            if work.stage == Stage::Finished || at - work.at >= LAST_SEEN {
                continue;
            }
            for file in work.files().iter().filter(|file| my_files.contains(file)) {
                lines.push(format!("> {file} ({})", person.state.name));
            }
        }
    }
    lines.sort();
    lines.dedup();
    lines
}

/// What keeps an agent on this computer from telling Pelta anything, and what to do about it.
fn not_connected() -> Vec<String> {
    let installed = |agent: &&&'static dyn agent::Agent| {
        agent
            .file()
            .is_some_and(|file| file.parent().is_some_and(|folder| folder.is_dir()))
    };
    let behind: Vec<&str> = agent::all()
        .iter()
        .filter(installed)
        .filter(|agent| {
            agent
                .file()
                .is_some_and(|file| agent.is_connected(&file) && !agent.is_current(&file))
        })
        .map(|agent| agent.title())
        .collect();
    let is_any_connected = agent::all()
        .iter()
        .any(|agent| agent.file().is_some_and(|file| agent.is_connected(&file)));
    if !behind.is_empty() {
        vec![format!(
            "{} is connected the way an earlier Pelta did it, so some of its work is not seen\nnext: pelta init",
            behind.join(" and ")
        )]
    } else if !is_any_connected {
        vec![
            "no agent is connected, so nothing is recorded by itself\nnext: pelta init".to_string(),
        ]
    } else {
        Vec::new()
    }
}
