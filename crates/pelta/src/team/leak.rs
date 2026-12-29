//! What leaves this computer for a teammate's is looked through first for anything shaped like
//! a secret. A net for accidents and no more than that: whatever a run could read, it could
//! also write in a shape nobody knows. The wall is what the run is able to read.

use std::path::Path;

pub const REMOVED: &str = "[left out by Pelta: looks like a secret]";

/// Starts of tokens that well-known services hand out, and how long the rest is at least.
const TOKENS: [(&str, usize); 24] = [
    ("sk-ant-", 20),
    ("sk-proj-", 20),
    ("sk_live_", 16),
    ("sk_test_", 16),
    ("rk_live_", 16),
    ("ghp_", 30),
    ("gho_", 30),
    ("ghu_", 30),
    ("ghs_", 30),
    ("ghr_", 30),
    ("github_pat_", 30),
    ("glpat-", 16),
    ("xoxb-", 20),
    ("xoxp-", 20),
    ("xoxa-", 20),
    ("xapp-", 20),
    ("AKIA", 16),
    ("ASIA", 16),
    ("AIza", 30),
    ("npm_", 30),
    ("pypi-", 30),
    ("hf_", 30),
    ("dop_v1_", 30),
    ("eyJ", 60),
];

/// Words that say the value beside them is one.
const NAMES: [&str; 9] = [
    "secret",
    "token",
    "password",
    "passwd",
    "api_key",
    "apikey",
    "private_key",
    "access_key",
    "credential",
];

fn is_of_a_token(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-_.+/=".contains(c)
}

/// The text without anything shaped like a secret, and how many things were taken out.
pub fn without_secrets(text: &str) -> (String, usize) {
    let mut found = 0;
    let mut kept = Vec::new();
    let mut inside_a_key = false;
    for line in text.lines() {
        if line.contains("-----BEGIN") && line.contains("PRIVATE KEY") {
            inside_a_key = !line.contains("-----END");
            found += 1;
            kept.push(REMOVED.to_string());
        } else if inside_a_key {
            inside_a_key = !line.contains("-----END");
        } else {
            kept.push(line_without_secrets(line, &mut found));
        }
    }
    (kept.join("\n"), found)
}

fn line_without_secrets(line: &str, found: &mut usize) -> String {
    let mut line = line.to_string();
    for (start, least) in TOKENS {
        let mut from = 0;
        while let Some(at) = line[from..].find(start).map(|at| at + from) {
            let after = at + start.len();
            let rest: usize = line[after..]
                .chars()
                .take_while(|c| is_of_a_token(*c))
                .map(char::len_utf8)
                .sum();
            let begins_a_word = line[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !is_of_a_token(c));
            if begins_a_word && rest >= least {
                line.replace_range(at..after + rest, REMOVED);
                *found += 1;
                from = at + REMOVED.len();
            } else {
                from = after;
            }
        }
    }
    line = without_a_password_in_an_address(&line, found);
    without_a_named_value(&line, found)
}

/// `scheme://user:password@host` keeps everything but the password.
fn without_a_password_in_an_address(line: &str, found: &mut usize) -> String {
    let mut line = line.to_string();
    let mut from = 0;
    while let Some(at) = line[from..].find("://").map(|at| at + from + 3) {
        let end = line[at..]
            .find(|c: char| c.is_whitespace() || c == '/' || c == '"' || c == '\'')
            .map_or(line.len(), |end| at + end);
        let password = line[at..end]
            .rfind('@')
            .and_then(|host| line[at..at + host].find(':').map(|colon| (colon, host)))
            .filter(|(colon, host)| host > &(colon + 1));
        match password {
            Some((colon, host)) => {
                line.replace_range(at + colon + 1..at + host, REMOVED);
                *found += 1;
                from = at + colon + 1 + REMOVED.len();
            }
            None => from = end,
        }
    }
    line
}

/// `NAME=value` and `name: value`, where the name says the value is a secret.
fn without_a_named_value(line: &str, found: &mut usize) -> String {
    let Some(sign) = line.find(['=', ':']) else {
        return line.to_string();
    };
    let name: String = line[..sign]
        .chars()
        .rev()
        .skip_while(|c| c.is_whitespace() || *c == '"' || *c == '\'')
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect::<String>()
        .chars()
        .rev()
        .collect::<String>()
        .to_ascii_lowercase()
        .replace('-', "_");
    let value = line[sign + 1..].trim();
    let bare = value.trim_matches(['"', '\'', ',', ';']);
    let says_so = NAMES.iter().any(|word| name.contains(word));
    let is_a_value =
        bare.len() >= 8 && !bare.contains(char::is_whitespace) && !bare.contains(REMOVED);
    if says_so && is_a_value {
        *found += 1;
        format!("{}{} {REMOVED}", &line[..sign], &line[sign..=sign])
    } else {
        line.to_string()
    }
}

/// The text with this computer's folders named the way anybody could name them: the room a run
/// worked in as `.`, the home folder as `~`. A home folder's name is often its owner's.
pub fn without_my_folders(text: &str, room: &Path, home: &Path) -> String {
    let mut text = text.to_string();
    for (folder, short) in [(room, "."), (home, "~")] {
        let mut names = vec![folder.to_string_lossy().into_owned()];
        if let Ok(real) = std::fs::canonicalize(folder) {
            names.push(real.to_string_lossy().into_owned());
        }
        names.sort_by_key(|name| std::cmp::Reverse(name.len()));
        for name in names.iter().filter(|name| name.len() > 1) {
            text = text.replace(name.as_str(), short);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_shaped_like_a_secret_is_left_out() {
        for (text, left) in [
            (
                "push failed with ghp_abcdefghijklmnopqrstuvwxyz0123456789 in the log",
                format!("push failed with {REMOVED} in the log"),
            ),
            (
                "key sk-ant-api03-abcdefghijklmnopqrstuvwx and AKIAABCDEFGHIJKLMNOP.",
                format!("key {REMOVED} and {REMOVED}"),
            ),
            (
                "fetching https://deploy:hunter2hunter2@git.example.com/a/b.git",
                format!("fetching https://deploy:{REMOVED}@git.example.com/a/b.git"),
            ),
            ("DATABASE_PASSWORD=correct-horse-battery", format!("DATABASE_PASSWORD= {REMOVED}")),
            ("  \"api_key\": \"0123456789abcdef\",", format!("  \"api_key\": {REMOVED}")),
            (
                "before\n-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk\n-----END OPENSSH PRIVATE KEY-----\nafter",
                format!("before\n{REMOVED}\nafter"),
            ),
        ] {
            let (kept, found) = without_secrets(text);
            assert_eq!(kept, left, "{text}");
            assert!(found > 0, "{text}");
        }
    }

    #[test]
    fn what_a_test_run_usually_prints_stays() {
        for text in [
            "test result: FAILED. 3 passed; 1 failed",
            "assertion `left == right` failed\n  left: 4\n right: 5",
            "at src/total.rs:12:5, token: unexpected `}`",
            "see https://example.com/docs/errors#E0308 for more",
            "commit 1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b is checked out",
            "password: too short",
            "the token was rejected: expired",
        ] {
            assert_eq!(without_secrets(text), (text.to_string(), 0), "{text}");
        }
    }

    #[test]
    fn this_computers_folders_are_named_as_anybody_would_name_them() {
        let said = "FAILED /Users/dana/.pelta/work/ab12/tree/src/a.rs, see /Users/dana/notes.txt";
        assert_eq!(
            without_my_folders(
                said,
                Path::new("/Users/dana/.pelta/work/ab12/tree"),
                Path::new("/Users/dana")
            ),
            "FAILED ./src/a.rs, see ~/notes.txt"
        );
    }
}
