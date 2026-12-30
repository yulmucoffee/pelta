//! What a shell line would run, as far as that can be read without a shell. Nothing here runs
//! anything.

/// The commands of a line, cut where one ends and the next begins. `None` for a line that goes on
/// in another way, such as text for a command to read.
pub fn commands(line: &str) -> Option<Vec<&str>> {
    if line.contains("<<") {
        return None;
    }
    let mut commands = Vec::new();
    let mut begin = 0;
    let mut quote = None;
    let mut chars = line.char_indices();
    while let Some((at, c)) = chars.next() {
        match (quote, c) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (None | Some('"'), '\\') => {
                chars.next();
            }
            (None, '\'' | '"') => quote = Some(c),
            (None, ';' | '\n' | '|') => {
                commands.push(&line[begin..at]);
                begin = at + 1;
            }
            (None, '&') if line[at..].starts_with("&&") => {
                commands.push(&line[begin..at]);
                chars.next();
                begin = at + 2;
            }
            _ => {}
        }
    }
    commands.push(&line[begin..]);
    commands.retain(|command| !command.trim().is_empty());
    quote.is_none().then_some(commands)
}

/// The words of a line made only of words and simple quotes, with nothing a shell would expand,
/// join or redirect. Anything else is `None`.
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
            _ => return None,
        }
    }
    words.extend(word);
    (!words.is_empty()).then_some(words)
}

/// A word as it is written in a command.
pub fn quoted(word: &str) -> String {
    let is_plain = |b: u8| b.is_ascii_alphanumeric() || b"-_./@+".contains(&b);
    match !word.starts_with('-') && word.bytes().all(is_plain) {
        true => word.to_string(),
        false => format!("'{}'", word.replace('\'', "'\\''")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_command_is_read_as_a_shell_would_read_it() {
        assert_eq!(
            plain("  /usr/local/bin/pelta sync \"결제 금액 고치기\" --blocked='the key' ").unwrap(),
            [
                "/usr/local/bin/pelta",
                "sync",
                "결제 금액 고치기",
                "--blocked=the key"
            ]
        );
        assert_eq!(plain("pelta sy\"\"nc").unwrap(), ["pelta", "sync"]);
    }

    #[test]
    fn a_line_is_cut_only_where_a_shell_would() {
        assert_eq!(
            commands("cd app && pelta goal \"a; b && c\" 2>&1; echo 'x | y' | cat\n").unwrap(),
            [
                "cd app ",
                " pelta goal \"a; b && c\" 2>&1",
                " echo 'x | y' ",
                " cat"
            ]
        );
        assert_eq!(commands("echo \"a \\\" ; b\"").unwrap().len(), 1);
        assert_eq!(commands("cat <<END\npelta goal x\nEND"), None);
        assert_eq!(commands("echo 'pelta"), None);
    }

    #[test]
    fn anything_a_shell_would_change_is_not_plain() {
        for line in [
            "cd app && pelta status",
            "pelta status; true",
            "pelta $(echo status)",
            "pelta status \\\n all",
            "pelta status > out.txt",
            "pelta sync \"$goal\"",
            "pelta status | cat",
            "pelta sta*",
            "pelta 'status",
            "",
        ] {
            assert_eq!(plain(line), None, "{line}");
        }
    }
}
