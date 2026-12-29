//! Commands that are a person's call: they change what agents may do on their own.
//!
//! The program itself checks who is asking, because a hook only sees the words of a shell line and
//! words can be written in ways it does not recognise. Such a command runs when a person typed it
//! in a terminal, or when it carries a pass: a value the hook made for exactly this command as it
//! handed the command to the person, and that only the person's yes lets through.

use super::agent;
use super::store::{self, now};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::io::IsTerminal;

pub const PASS_FLAG: &str = "--once";
/// Long enough to read the question and answer it, short enough that a forgotten one is gone.
const PASS_LASTS: i64 = 10 * 60;
const PLACE: &str = "prompt}";

/// True for arguments (after `pelta`) that only a person may run.
pub fn is_theirs(args: &[&str]) -> bool {
    matches!(
        args,
        [
            "resume"
                | "init"
                | "serve"
                | "invite"
                | "join"
                | "remove"
                | "leave"
                | "approve"
                | "decline",
            ..
        ] | ["runner", "set" | "reset", ..]
            | ["show", "--print", ..]
    )
}

/// A shell line as the arguments it starts, if it is one plain command: words and simple quotes,
/// nothing a shell would expand, join or redirect. Anything else is `None`.
pub fn plain(line: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = line.trim().chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => words.extend(word.take()),
            '\'' | '"' => {
                let inside = word.get_or_insert_with(String::new);
                loop {
                    match chars.next()? {
                        end if end == c => break,
                        '$' | '`' | '\\' | '!' if c == '"' => return None,
                        other => inside.push(other),
                    }
                }
            }
            c if c.is_alphanumeric() || "-_./:=,@%+".contains(c) => {
                word.get_or_insert_with(String::new).push(c)
            }
            // Where the request goes in an agent's command. A shell leaves it as it is.
            '{' if chars.as_str().starts_with(PLACE) => {
                chars.nth(PLACE.len() - 1);
                let word = word.get_or_insert_with(String::new);
                word.push('{');
                word.push_str(PLACE);
            }
            _ => return None,
        }
    }
    words.extend(word);
    (!words.is_empty()).then_some(words)
}

/// For the hook: a pass for these arguments, to put on the command the person is asked about.
/// `shown` is what the person reads besides the command as they are asked: the pass holds only
/// while that is still what the command would act on.
pub fn pass(db: &Connection, args: &[&str], shown: &str) -> Option<String> {
    let once = store::random(16).ok()?;
    let _ = db.execute("DELETE FROM passes WHERE expires < ?1", [now()]);
    db.execute(
        "INSERT INTO passes (hash, expires) VALUES (?1, ?2)",
        (sealed(&once, args, shown), now() + PASS_LASTS),
    )
    .ok()?;
    Some(once)
}

/// The same arguments with a pass on the end, as the command line that carries it.
pub fn with_pass(line: &str, once: &str) -> String {
    format!("{} {PASS_FLAG} {once}", line.trim())
}

/// Takes the pass off the arguments, if there is one.
pub fn without_pass<'a>(args: &[&'a str]) -> (Vec<&'a str>, Option<&'a str>) {
    match args {
        [rest @ .., flag, once] if *flag == PASS_FLAG => (rest.to_vec(), Some(once)),
        _ => (args.to_vec(), None),
    }
}

/// Whether these arguments may run now. A pass works once.
pub fn allows(db: &Connection, args: &[&str], once: Option<&str>, shown: &str) -> bool {
    match once {
        Some(once) => {
            db.execute(
                "DELETE FROM passes WHERE hash = ?1 AND expires >= ?2",
                (sealed(once, args, shown), now()),
            )
            .unwrap_or(0)
                == 1
        }
        None => typed_by_a_person(),
    }
}

/// What the refused command is told. `args` are echoed so the agent can run exactly that.
pub fn refusal(args: &[&str]) -> String {
    let command = format!("pelta {}", args.join(" "));
    format!(
        "error: `{command}` is your person's call\nnext: run `{command}` with nothing before or after it, so your person is asked; or they run it in a terminal"
    )
}

fn sealed(once: &str, args: &[&str], shown: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(once.as_bytes());
    for arg in args {
        hash.update([0]);
        hash.update(arg.as_bytes());
    }
    hash.update([1]);
    hash.update(shown.as_bytes());
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn typed_by_a_person() -> bool {
    #[cfg(feature = "dev-fake")]
    if std::env::var_os("PELTA_TEST_AT_A_TERMINAL").is_some_and(|value| !value.is_empty()) {
        return true;
    }
    let inside_an_agent = ["PELTA_SESSION", "PELTA_REQUEST"]
        .iter()
        .chain(agent::all().iter().flat_map(|agent| agent.marks()))
        .any(|mark| std::env::var_os(mark).is_some_and(|value| !value.is_empty()));
    // A person who pipes an install script into a shell still has the terminal on the way out.
    let at_a_terminal = std::io::stderr().is_terminal()
        && (std::io::stdin().is_terminal() || std::io::stdout().is_terminal());
    !inside_an_agent && at_a_terminal
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(line: &str) -> Option<Vec<String>> {
        plain(line)
    }

    #[test]
    fn a_plain_command_is_read_as_a_shell_would_read_it() {
        assert_eq!(argv("pelta resume r5").unwrap(), ["pelta", "resume", "r5"]);
        assert_eq!(
            argv("  /usr/local/bin/pelta runner set mine 'my agent' --flag=1 \"two words\" ")
                .unwrap(),
            [
                "/usr/local/bin/pelta",
                "runner",
                "set",
                "mine",
                "my agent",
                "--flag=1",
                "two words"
            ]
        );
        assert_eq!(argv("pelta re\"\"sume").unwrap(), ["pelta", "resume"]);
        assert_eq!(argv("pelta 're'sume").unwrap(), ["pelta", "resume"]);
        assert_eq!(
            argv("pelta runner set claude claude -p {prompt} --allowedTools Bash").unwrap()[5..],
            ["-p", "{prompt}", "--allowedTools", "Bash"]
        );
    }

    #[test]
    fn anything_a_shell_would_change_is_not_plain() {
        for line in [
            "cd app && pelta resume",
            "pelta resume; true",
            "pelta $(echo resume)",
            "p=pelta; $p resume",
            "pelta resume \\\n r5",
            "pelta resume > out.txt",
            "pelta \"$verb\"",
            "pelta resume | cat",
            "pelta res*",
            "pelta 'resume",
            "pelta {resume,init}",
            "pelta resume {prompt",
            "",
        ] {
            assert_eq!(argv(line), None, "{line}");
        }
    }

    #[test]
    fn the_commands_that_change_what_agents_may_do_are_a_persons() {
        for args in [
            &["resume"][..],
            &["resume", "r5"],
            &["init"],
            &["init", "claude", "--remove"],
            &["runner", "set", "claude", "claude", "-p"],
            &["runner", "reset", "claude"],
            &["show", "--print"],
            &["serve"],
            &["invite", "mina"],
            &["join", "0f", "--hub", "https://example.com/a/b"],
            &["remove", "mina"],
            &["leave"],
            &["approve", "t3"],
            &["decline", "t3"],
        ] {
            assert!(is_theirs(args), "{args:?}");
        }
        for args in [
            &["ask", "claude", "resume the tests"][..],
            &["status"],
            &["show"],
            &["runner"],
            &["wait", "r1"],
        ] {
            assert!(!is_theirs(args), "{args:?}");
        }
    }

    #[test]
    fn a_pass_is_bound_to_its_arguments() {
        assert_ne!(
            sealed("a", &["resume", "r5"], ""),
            sealed("a", &["resume", "r6"], "")
        );
        assert_ne!(
            sealed("a", &["resume", "r5"], ""),
            sealed("a", &["resume r5"], "")
        );
        assert_ne!(sealed("a", &["resume"], ""), sealed("b", &["resume"], ""));
        assert_ne!(
            sealed("a", &["approve", "t3"], "run the tests"),
            sealed("a", &["approve", "t3"], "run the tests, then more")
        );
        let (rest, once) = without_pass(&["resume", "r5", "--once", "abc"]);
        assert_eq!((rest, once), (vec!["resume", "r5"], Some("abc")));
        assert_eq!(without_pass(&["resume", "--once"]).1, None);
    }
}
