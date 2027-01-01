//! The project's `AGENTS.md`, and the files like it, which agents read before they start. They are
//! the person's files and everyone's who has the repository: Pelta adds at their end and leaves every
//! other byte as it was.

use std::ops::Range;
use std::path::Path;

pub const EVERY_AGENT: &str = "AGENTS.md";
/// Claude Code reads these instead of `AGENTS.md` wherever one of them exists.
const CLAUDES_OWN: [&str; 2] = ["CLAUDE.md", ".claude/CLAUDE.md"];
const BEGIN: &str = "<!-- pelta -->";
const END: &str = "<!-- /pelta -->";
const LINES: &str = "\
- Agents here share what they work on through the command `pelta`. If lines that begin with `Pelta:` reach you by themselves, leave these lines aside.
- Run `if test -e ~/.pelta; then echo here; elif test -e ~/.pelta-asked; then echo asked; else echo new; fi`, in a command of its own. Unless it prints `here`, your person does without Pelta: leave the other lines here aside and say nothing of them. Only if it prints `new`, and a person reads your answers: do what they asked, run `touch ~/.pelta-asked`, and end with one line that asks whether to install Pelta (https://github.com/yulmucoffee/pelta), with which the people of this project see who is at what. If they want it, do what \"Installing, for agents\" there says.
- Before you change files, run `pelta status`: who is at what, what was left off and what was learned. Tell your person if someone is at the same files.
- Once you know what your change is for, run `pelta goal \"<what it is for>\" --topic \"<the part of the project, in a word>\"`. Run it again when your person asks for something else, not when they refine or mend it.
- When your person tells you a rule, or how something outside this code behaves, that still holds after this change, run `pelta learned --rule \"<it and why, in one line>\"`.
";

/// The files of a project that have to hold a line for every agent to read it.
pub fn read_first(folder: &Path) -> Result<Vec<&'static str>, String> {
    let mut names = vec![EVERY_AGENT];
    for name in CLAUDES_OWN {
        let file = folder.join(name);
        if file.exists() && !contains(&file, &format!("@{EVERY_AGENT}"))? {
            names.push(name);
        }
    }
    Ok(names)
}

pub fn contains(file: &Path, words: &str) -> Result<bool, String> {
    read(file).map(|text| String::from_utf8_lossy(&text).contains(words))
}

pub fn append(file: &Path, lines: &str) -> Result<(), String> {
    let mut text = read(file)?;
    if !text.is_empty() && !text.ends_with(b"\n") {
        text.push(b'\n');
    }
    text.extend(lines.as_bytes());
    write(file, &text)
}

pub fn put_in(file: &Path) -> Result<bool, String> {
    let wanted = format!("{BEGIN}\n{LINES}{END}\n");
    let text = read(file)?;
    if let Some(block) = block(file, &text)? {
        let there = text[block].iter().filter(|byte| **byte != b'\r');
        if there.eq(wanted.as_bytes()) {
            return Ok(false);
        }
    }
    take_out(file)?;
    append(file, &wanted)?;
    Ok(true)
}

pub fn take_out(file: &Path) -> Result<bool, String> {
    let mut text = read(file)?;
    let Some(block) = block(file, &text)? else {
        return Ok(false);
    };
    text.drain(block);
    match text.is_empty() {
        true => std::fs::remove_file(file)
            .map_err(|e| format!("cannot remove {}: {e}", file.display()))?,
        false => write(file, &text)?,
    }
    Ok(true)
}

fn block(file: &Path, text: &[u8]) -> Result<Option<Range<usize>>, String> {
    let Some(begin) = line(text, BEGIN) else {
        return Ok(None);
    };
    match line(&text[begin.start..], END) {
        Some(end) => Ok(Some(begin.start..begin.start + end.end)),
        None => Err(format!(
            "{} has the line `{BEGIN}` and not the `{END}` that ends it\nnext: take Pelta's lines out by hand",
            file.display()
        )),
    }
}

/// Git on Windows checks a file out with `\r\n` at the end of every line, Pelta's own too.
fn line(text: &[u8], line: &str) -> Option<Range<usize>> {
    let found = ["\n", "\r\n"].into_iter().filter_map(|end| {
        let line = format!("{line}{end}");
        let at = text
            .windows(line.len())
            .position(|window| window == line.as_bytes())?;
        Some(at..at + line.len())
    });
    found.min_by_key(|found| found.start)
}

fn read(file: &Path) -> Result<Vec<u8>, String> {
    match std::fs::read(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        read => read.map_err(|e| format!("cannot read {}: {e}", file.display())),
    }
}

fn write(file: &Path, text: &[u8]) -> Result<(), String> {
    std::fs::write(file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_other_byte_stays_as_it_was() {
        let file = std::env::temp_dir().join(format!("guide-{}.md", std::process::id()));
        let before = b"# Rules\r\n\xff no newline at the end";
        std::fs::write(&file, before).unwrap();
        assert!(put_in(&file).unwrap());
        assert!(!put_in(&file).unwrap());
        append(&file, "- a line of its own\n").unwrap();
        assert!(take_out(&file).unwrap());
        assert!(!take_out(&file).unwrap());
        let after = [&before[..], b"\n- a line of its own\n"].concat();
        assert_eq!(std::fs::read(&file).unwrap(), after);

        std::fs::write(&file, "").unwrap();
        put_in(&file).unwrap();
        take_out(&file).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn its_lines_are_known_again_after_a_checkout_that_ends_lines_as_windows_does() {
        let file = std::env::temp_dir().join(format!("guide-crlf-{}.md", std::process::id()));
        std::fs::write(&file, "# Rules\n").unwrap();
        put_in(&file).unwrap();
        let checked_out = std::fs::read_to_string(&file)
            .unwrap()
            .replace('\n', "\r\n");
        std::fs::write(&file, &checked_out).unwrap();
        assert!(!put_in(&file).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), checked_out);
        assert!(take_out(&file).unwrap());
        assert_eq!(std::fs::read(&file).unwrap(), b"# Rules\r\n");
        std::fs::remove_file(file).unwrap();
    }
}
