pub fn commands(line: &str) -> Option<Vec<&str>> {
    if line.contains("<<") {
        return None;
    }
    let commands = piped(line)?.into_iter().map(|(command, _)| command);
    Some(commands.collect())
}

/// Each command of a line, and whether it reads what the one before it printed.
pub fn piped(line: &str) -> Option<Vec<(&str, bool)>> {
    let mut commands = Vec::new();
    let mut begin = 0;
    let mut is_fed = false;
    let mut quote = None;
    let mut chars = line.char_indices();
    while let Some((at, c)) = chars.next() {
        match (quote, c) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (None | Some('"'), '\\') => {
                chars.next();
            }
            (None, '\'' | '"') => quote = Some(c),
            (None, '#') if at == begin || line[..at].ends_with(char::is_whitespace) => {
                while chars.clone().next().is_some_and(|(_, c)| c != '\n') {
                    chars.next();
                }
            }
            (None, '&' | '|') if ["&&", "||"].iter().any(|two| line[at..].starts_with(two)) => {
                commands.push((&line[begin..at], is_fed));
                chars.next();
                (begin, is_fed) = (at + 2, false);
            }
            (None, ';' | '\n' | '|') => {
                commands.push((&line[begin..at], is_fed));
                (begin, is_fed) = (at + 1, c == '|');
            }
            _ => {}
        }
    }
    commands.push((&line[begin..], is_fed));
    commands.retain(|(command, _)| !command.trim().is_empty());
    quote.is_none().then_some(commands)
}

/// The line without what `<<` hands to a program: none of that is run.
pub fn without_documents(line: &str) -> String {
    let mut lines = line.lines();
    let mut kept = Vec::new();
    while let Some(line) = lines.next() {
        kept.push(line);
        for end in line.split("<<").skip(1).filter_map(end_of_document) {
            let mut after = lines.clone();
            if after.any(|line| line.trim() == end) {
                lines = after;
            }
        }
    }
    kept.join("\n")
}

fn end_of_document(after: &str) -> Option<&str> {
    let word = after.trim_start_matches(['-', ' ', '\'', '"', '\\']);
    word.split(|c: char| c.is_whitespace() || "'\";|&<>()".contains(c))
        .next()
        .filter(|end| !end.is_empty())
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
