//! What stays in the repository itself: a few lines that tell any agent, with Pelta or without,
//! how work is shared here, and one file of notes for whoever works here next.

use super::{cannot, checkout::Checkout, done, Outcome};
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
        let path = folder.join(name);
        let before = std::fs::read_to_string(&path).unwrap_or_default();
        if before.contains(MARK) {
            continue;
        }
        let gap = match before.as_str() {
            "" => "",
            text if text.ends_with("\n\n") => "",
            text if text.ends_with('\n') => "\n",
            _ => "\n\n",
        };
        if let Err(error) = std::fs::write(&path, format!("{before}{gap}{LINES}")) {
            return cannot(
                &format!("cannot write {}: {error}", path.display()),
                "pelta sync notes",
            );
        }
        wrote.push(name);
    }
    if !exist(folder) {
        if let Err(error) = std::fs::write(folder.join(NOTES), EMPTY_NOTES) {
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

/// The files the agents of this repository read as they start.
fn instructions(folder: &Path) -> Vec<&'static str> {
    let place = |name: &str| -> Option<PathBuf> { folder.join(name).canonicalize().ok() };
    let shared = place(EVERY_AGENT);
    let mut names = vec![EVERY_AGENT];
    names.extend(CLAUDES_OWN.into_iter().filter(|name| {
        let is_another = place(name).is_some_and(|path| Some(path) != shared);
        is_another
            && std::fs::read_to_string(folder.join(name))
                .is_ok_and(|text| !text.contains(&format!("@{EVERY_AGENT}")))
    }));
    names
}
