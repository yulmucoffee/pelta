//! What stays in the repository itself: the lines that tell any agent, with Pelta's hooks or
//! without, how work is shared here, and one file of notes for whoever works here next.

use super::{cannot, checkout::Checkout, done, guide, Outcome};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

const NOTES: &str = "PELTA.md";
const EVERY_AGENT: &str = "AGENTS.md";
/// Claude Code reads these instead of `AGENTS.md` wherever one of them exists.
const CLAUDES_OWN: [&str; 2] = ["CLAUDE.md", ".claude/CLAUDE.md"];
const WHERE: &str = "- Decisions and lessons are in [PELTA.md](PELTA.md). Look there when one may bear on your work, and add a line when you learn something the code does not say.\n";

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

pub fn add(checkout: &Checkout) -> Outcome {
    match write(&checkout.folder) {
        Ok(wrote) if wrote.is_empty() => {
            done(format!("{NOTES} and the lines about it are already here"))
        }
        Ok(wrote) => done(format!(
            "wrote: {}\nnext: show your person the change, and commit it when they agree",
            wrote.join(", ")
        )),
        Err(error) if error.contains("\nnext: ") => Outcome {
            text: format!("error: {error}"),
            code: 2,
        },
        Err(error) => cannot(&error, "tell your person, and leave the file as it is"),
    }
}

fn write(folder: &Path) -> Result<Vec<&'static str>, String> {
    let mut wrote = Vec::new();
    let every_agent = guide::file(folder, EVERY_AGENT)?;
    let mut is_changed = guide::put_in(&every_agent)?;
    is_changed |= point_to_the_notes(&every_agent)?;
    if is_changed {
        wrote.push(EVERY_AGENT);
    }
    for name in CLAUDES_OWN
        .into_iter()
        .filter(|name| folder.join(name).exists())
    {
        let file = guide::file(folder, name)?;
        let includes_it = contains(&file, &format!("@{EVERY_AGENT}"))?;
        if file != every_agent && !includes_it && point_to_the_notes(&file)? {
            wrote.push(name);
        }
    }
    if !exist(folder) {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(NOTES))
            .and_then(|mut file| file.write_all(EMPTY_NOTES.as_bytes()))
            .map_err(|e| format!("cannot write {NOTES}: {e}"))?;
        wrote.push(NOTES);
    }
    Ok(wrote)
}

/// False when the file names them already.
fn point_to_the_notes(file: &Path) -> Result<bool, String> {
    if contains(file, NOTES)? {
        return Ok(false);
    }
    guide::append(file, WHERE).map(|()| true)
}

fn contains(file: &Path, words: &str) -> Result<bool, String> {
    guide::read(file).map(|text| String::from_utf8_lossy(&text).contains(words))
}
