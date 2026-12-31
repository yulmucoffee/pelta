use super::{checkout::Checkout, done, failed, guide, Outcome};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

const NOTES: &str = "PELTA.md";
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
        Err(error) => failed(&error, "tell your person, and leave the file as it is"),
    }
}

fn write(folder: &Path) -> Result<Vec<&'static str>, String> {
    let mut wrote = Vec::new();
    for name in guide::read_first(folder)? {
        let file = folder.join(name);
        let has_new_lines = guide::put_in(&file)?;
        if point_to_the_notes(&file)? || has_new_lines {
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

fn point_to_the_notes(file: &Path) -> Result<bool, String> {
    if guide::contains(file, NOTES)? {
        return Ok(false);
    }
    guide::append(file, WHERE).map(|()| true)
}
