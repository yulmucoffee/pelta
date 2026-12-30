//! What stays in the repository itself: a few lines that tell any agent, with Pelta or without,
//! how work is shared here, and one file of notes for whoever works here next.

use super::{cannot, checkout::Checkout, done, Outcome};
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

pub const NOTES: &str = "PELTA.md";
const EVERY_AGENT: &str = "AGENTS.md";
/// Claude Code reads these instead of `AGENTS.md` wherever one of them exists.
const CLAUDES_OWN: [&str; 2] = ["CLAUDE.md", ".claude/CLAUDE.md"];
const MARK: &str = "`pelta sync ";

const LINES: &str = "\
## Working together

- `pelta status` shows who is changing what here right now. Look before a larger change. ([What Pelta is](https://github.com/yulmucoffee/pelta))
- When you begin a change, run `pelta sync \"<what it is for, in a few words>\"`. Everyone who can read this repository sees it.
- Decisions and lessons are in [PELTA.md](PELTA.md). Look there when one may bear on your work, and add a line when you learn something the code does not say.
";

const EMPTY_NOTES: &str = "\
# Shared notes

What people and their agents decided and learned here, for whoever works here next. One line each:
the date, what, and why. Leave out what the code or its history already says, and every secret.
Correct a line that is no longer true.

## Decided

## Learned
";

pub fn exist(folder: &Path) -> bool {
    folder.join(NOTES).is_file()
}

/// Adds to the ends of files and changes nothing that is already in them.
pub fn add(checkout: &Checkout) -> Outcome {
    let folder = &checkout.folder;
    let mut wrote = Vec::new();
    for name in instructions(folder) {
        match append(folder, name) {
            Ok(true) => wrote.push(name),
            Ok(false) => {}
            Err(error) => {
                return cannot(
                    &format!("cannot add to {name}: {error}"),
                    "tell your person, and leave the file as it is",
                )
            }
        }
    }
    if !exist(folder) {
        let made = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(NOTES))
            .and_then(|mut file| file.write_all(EMPTY_NOTES.as_bytes()));
        if let Err(error) = made {
            return cannot(
                &format!("cannot write {NOTES}: {error}"),
                "pelta sync notes",
            );
        }
        wrote.push(NOTES);
    }
    if wrote.is_empty() {
        return done(format!("{NOTES} and the lines about it are already here"));
    }
    done(format!(
        "wrote: {}\nnext: show your person the change, and commit it when they agree",
        wrote.join(", ")
    ))
}

/// Whether anything was added. The file is only ever opened to write at its end.
fn append(folder: &Path, name: &str) -> std::io::Result<bool> {
    let path = folder.join(name);
    let before = match std::fs::read(&path) {
        Ok(before) => before,
        Err(error) if error.kind() == ErrorKind::NotFound && path.symlink_metadata().is_err() => {
            Vec::new()
        }
        Err(error) => return Err(error),
    };
    if String::from_utf8_lossy(&before).contains(MARK) {
        return Ok(false);
    }
    if path.exists() && !path.canonicalize()?.starts_with(folder.canonicalize()?) {
        return Err(std::io::Error::other("it is a link out of this repository"));
    }
    let gap = match before.as_slice() {
        [] => "",
        text if text.ends_with(b"\n\n") => "",
        text if text.ends_with(b"\n") => "\n",
        _ => "\n\n",
    };
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?
        .write_all(format!("{gap}{LINES}").as_bytes())?;
    Ok(true)
}

/// The files the agents of this repository read as they start.
fn instructions(folder: &Path) -> Vec<&'static str> {
    let place = |name: &str| -> Option<PathBuf> { folder.join(name).canonicalize().ok() };
    let shared = place(EVERY_AGENT);
    let mut names = vec![EVERY_AGENT];
    names.extend(CLAUDES_OWN.into_iter().filter(|name| {
        let is_another = place(name).is_some_and(|path| Some(path) != shared);
        is_another
            && std::fs::read(folder.join(name)).is_ok_and(|text| {
                !String::from_utf8_lossy(&text).contains(&format!("@{EVERY_AGENT}"))
            })
    }));
    names
}
