//! A shell line read as the one plain command it is, if it is one. Nothing here runs anything.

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
