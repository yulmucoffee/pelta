//! The journal of a project: what happened, a line for each thing. Everyone only adds to its end,
//! so any number of agents write at once and none waits for another.

use super::joined::Beside;
use super::work::{Kind, Priority};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MOST_TO_CATCH_UP: u64 = 256 * 1024;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Line {
    pub at: i64,
    pub agent: String,
    pub session: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "is_empty")]
    pub folder: PathBuf,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub branch: String,
    /// Where its agent keeps it, if that is not known yet.
    #[serde(skip_serializing_if = "is_empty")]
    pub conversation: PathBuf,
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
    #[default]
    Told,
    Compacted,
    Prompted,
    Touching(Vec<String>),
    /// What a command changed, found beside its agent, whose turn may be over by then.
    Found(Vec<String>),
    Ran {
        command: String,
        passed: bool,
        error: String,
    },
    Ended(String),
    Goal {
        goal: String,
        topic: String,
        blocked: Option<String>,
        #[serde(default)]
        is_across: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        with: String,
    },
    Learned {
        id: String,
        kind: Kind,
        line: String,
    },
    Unlearned(String),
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
    Taken(String),
    Picked {
        id: String,
        issue: u64,
    },
    Brought {
        id: String,
        goal: String,
        topic: String,
        priority: Priority,
        from: Beside,
    },
    Moved(String),
    Joined(Vec<Beside>),
    Parted(Vec<Beside>),
    /// The parts of the project that work from before was sorted into, the largest first.
    Sorted(Vec<String>),
    Linked {
        id: String,
        issue: u64,
        place: String,
    },
    Answered {
        id: String,
        answer: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        by: String,
    },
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

/// A line someone is still writing is left for the next time.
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
