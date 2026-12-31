//! The journal of a project: what happened, a line for each thing. Everyone only adds to its end,
//! so any number of agents write at once and none waits for another.

use super::joined::Beside;
use super::work::{Kind, Priority};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// More than this is read only by `tend`. A hook then goes by the latest of it.
const MOST_TO_CATCH_UP: u64 = 256 * 1024;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Line {
    pub at: i64,
    pub agent: String,
    pub session: String,
    /// The model it ran on, or nothing for one of the agent's own. `None` where that is not known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The checkout it happened in. Empty where the event names none.
    #[serde(skip_serializing_if = "is_empty")]
    pub folder: PathBuf,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub branch: String,
    /// What this session was told at that moment, so that it is told once.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub told: Vec<String>,
    pub what: What,
}

fn is_empty(path: &Path) -> bool {
    path.as_os_str().is_empty()
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(rename_all = "kebab-case")]
pub enum What {
    /// Only told something.
    #[default]
    Told,
    Prompted,
    /// About to change these files.
    Touching(Vec<String>),
    Ran {
        command: String,
        passed: bool,
        error: String,
    },
    /// The turn is over, with how the answer began.
    Ended(String),
    Goal {
        goal: String,
        topic: String,
        blocked: Option<String>,
        /// It is for work in other projects as well.
        #[serde(default)]
        is_across: bool,
    },
    Learned {
        id: String,
        kind: Kind,
        line: String,
    },
    Unlearned(String),
    /// Kept for later, or put to another agent or a teammate.
    Kept {
        id: String,
        goal: String,
        after: String,
        to: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        person: Vec<String>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        hands_over: String,
        #[serde(default, skip_serializing_if = "Priority::is_unsaid")]
        priority: Priority,
    },
    /// This session takes it on.
    Taken(String),
    /// The same of an issue that nothing here was linked to yet.
    Picked {
        id: String,
        issue: u64,
    },
    /// The same of something that was kept for later in another project.
    Brought {
        id: String,
        goal: String,
        topic: String,
        priority: Priority,
        from: Beside,
    },
    /// It was begun in another project, and is kept there now.
    Moved(String),
    /// These are one project with this.
    Joined(Vec<Beside>),
    /// These are not, whatever the work looks like.
    Parted(Vec<Beside>),
    /// The person had this issue made for it, or named it. `place` is the repository it is in.
    Linked {
        id: String,
        issue: u64,
        place: String,
    },
    Answered {
        id: String,
        answer: String,
        /// The teammate it came from, where one was asked.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        by: String,
    },
    /// Not to be done after all.
    Crossed(String),
}

pub fn add(journal: &Path, line: &Line) -> Result<(), String> {
    let mut text = serde_json::to_string(line).map_err(|e| e.to_string())?;
    text.push('\n');
    let mut to = OpenOptions::new();
    to.append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut to, 0o600);
    // One write, so that lines of two agents never mix.
    to.open(journal)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|e| format!("cannot write {}: {e}", journal.display()))
}

/// The lines after a place in it, and the place after them. A line someone is still writing is left
/// for the next time.
pub fn read(journal: &Path, from: u64, is_everything_wanted: bool) -> (Vec<Line>, u64) {
    let nothing = (Vec::new(), from);
    let Ok(mut file) = File::open(journal) else {
        return (Vec::new(), 0);
    };
    let Ok(length) = file.metadata().map(|meta| meta.len()) else {
        return nothing;
    };
    // A shorter one was begun anew.
    let mut from = if from > length { 0 } else { from };
    let is_cut = !is_everything_wanted && length - from > MOST_TO_CATCH_UP;
    if is_cut {
        from = length - MOST_TO_CATCH_UP;
    }
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(from)).is_err() || file.read_to_end(&mut bytes).is_err() {
        return nothing;
    }
    let Some(end) = bytes.iter().rposition(|b| *b == b'\n') else {
        return (Vec::new(), from);
    };
    let lines = bytes[..end]
        .split(|b| *b == b'\n')
        .skip(usize::from(is_cut))
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect();
    (lines, from + end as u64 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_write_at_once_and_every_line_is_read_once() {
        let journal = std::env::temp_dir().join(format!("journal-{}", std::process::id()));
        let _ = std::fs::remove_file(&journal);
        std::thread::scope(|scope| {
            for writer in 0..8 {
                let journal = &journal;
                scope.spawn(move || {
                    for at in 0..50 {
                        let line = Line {
                            at,
                            session: writer.to_string(),
                            what: What::Ended("x".repeat(900)),
                            ..Line::default()
                        };
                        add(journal, &line).unwrap();
                    }
                });
            }
        });
        let (lines, end) = read(&journal, 0, true);
        assert_eq!(lines.len(), 400);
        assert_eq!(read(&journal, end, true), (Vec::new(), end));

        std::fs::write(&journal, "{\"at\":1}\nnot a line\n{\"at\":2}\n{\"at\":").unwrap();
        let (lines, _) = read(&journal, end, true);
        assert_eq!(lines.iter().map(|line| line.at).collect::<Vec<_>>(), [1, 2]);
        std::fs::remove_file(journal).unwrap();
    }
}
