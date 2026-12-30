//! A shell line read far enough to tell which programs it starts. Nothing here runs anything.

/// Words that run the program named after them instead of being it.
const RUNS_ANOTHER: &[&str] = &[
    "sudo", "env", "exec", "command", "nohup", "time", "timeout", "nice", "npx", "bunx", "if",
    "elif", "while", "until", "then", "do", "else", "{", "!",
];

/// The commands a line starts, each as its words with the quotes taken off: split wherever a
/// shell would start another program. What a shell works out before it runs, such as `$name`,
/// stays as written.
pub fn commands(line: &str) -> Vec<Vec<String>> {
    let mut commands = Vec::new();
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' => {
                let inside = word.get_or_insert_with(String::new);
                while let Some(quoted) = chars.next() {
                    match quoted {
                        end if end == c => break,
                        '\\' if c == '"' => inside.extend(chars.next()),
                        other => inside.push(other),
                    }
                }
            }
            '\\' => match chars.next() {
                Some('\n') | None => {}
                Some(kept) => word.get_or_insert_with(String::new).push(kept),
            },
            ';' | '|' | '&' | '(' | ')' | '`' | '\n' => {
                words.extend(word.take());
                if !words.is_empty() {
                    commands.push(std::mem::take(&mut words));
                }
            }
            c if c.is_whitespace() => words.extend(word.take()),
            c => word.get_or_insert_with(String::new).push(c),
        }
    }
    words.extend(word);
    if !words.is_empty() {
        commands.push(words);
    }
    commands
}

/// The program one command starts, by the name it is installed under, and its arguments: past
/// the settings written in front of it and the programs that only run another.
pub fn program(words: &[String]) -> Option<(&str, &[String])> {
    let mut rest = words;
    loop {
        let (first, after) = rest.split_first()?;
        if sets_a_name(first) {
            rest = after;
        } else if RUNS_ANOTHER.contains(&first.as_str()) {
            let its_own = after
                .iter()
                .take_while(|word| word.starts_with(|c: char| c == '-' || c.is_ascii_digit()))
                .count();
            rest = &after[its_own..];
        } else {
            return Some((installed_name(first), after));
        }
    }
}

fn sets_a_name(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// `/usr/local/bin/codex`, `codex.exe` and `@openai/codex@latest` are all `codex`.
fn installed_name(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let name = name.split('@').next().unwrap_or(name);
    name.strip_suffix(".exe").unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn programs(line: &str) -> Vec<(String, Vec<String>)> {
        commands(line)
            .iter()
            .filter_map(|words| program(words))
            .map(|(name, args)| (name.to_string(), args.to_vec()))
            .collect()
    }

    #[test]
    fn a_line_is_split_where_a_shell_starts_another_program() {
        let found = programs("cd app && codex exec \"review; then stop\" 2>&1 | tail -5");
        let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["cd", "codex", "1", "tail"]);
        assert_eq!(found[1].1, ["exec", "review; then stop", "2>"]);
    }

    #[test]
    fn the_program_is_found_behind_what_only_runs_it() {
        for line in [
            "codex exec hi",
            "/opt/bin/codex exec hi",
            "OPENAI_KEY=x LANG=C codex exec hi",
            "timeout -k 5 300 codex exec hi",
            "env -i HOME=/tmp nohup codex exec hi",
            "npx -y @openai/codex@latest exec hi",
            "if true; then codex exec hi; fi",
            "until codex exec hi; do sleep 1; done",
            "sudo -n nice -n 5 codex exec hi",
            "echo $(codex exec hi)",
        ] {
            assert!(
                programs(line)
                    .iter()
                    .any(|(name, args)| name == "codex" && args[0] == "exec"),
                "{line}"
            );
        }
    }

    #[test]
    fn a_name_inside_other_words_is_not_a_program() {
        for line in [
            "echo 'run codex exec for this'",
            "cat codex.md",
            "ls ~/.codex/sessions",
            "grep -r \"codex exec\" docs",
        ] {
            assert!(
                programs(line).iter().all(|(name, _)| name != "codex"),
                "{line}"
            );
        }
    }

    #[test]
    fn a_line_split_over_two_is_one_command() {
        assert_eq!(
            programs("claude -p \\\n  'say ok'"),
            [("claude".to_string(), vec!["-p".into(), "say ok".into()])]
        );
    }
}
