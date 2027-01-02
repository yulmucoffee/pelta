//! Takes out of a line what should not be kept or passed on with it. This catches the usual forms
//! and the project's own `.env` files, not every secret a sentence can hold.

use super::journal::What;
use super::text::one_line;
use super::work::{GOAL, LAST_WORDS, LINE, TOPIC};
use std::path::Path;

const HIDDEN: &str = "[hidden]";
const KEY_PREFIXES: &[&str] = &[
    "sk-",
    "sk_",
    "pk_",
    "rk_",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xox",
    "AKIA",
    "ASIA",
    "AIza",
    "eyJ",
    "npm_",
    "hf_",
    "whsec_",
    "-----BEGIN",
];
const NAMES_A_SECRET: &[&str] = &[
    "password",
    "passwd",
    "passphrase",
    "pwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "api-key",
    "credential",
    "authorization",
    "비밀번호",
    "암호",
    "토큰",
];
/// These name one only as a whole part of a name with a value right behind it.
const MAY_NAME_A_SECRET: &[&str] = &["key", "auth", "pass"];
/// These only sound like one of the names above.
const NO_SECRET: &[&str] = &["암호화", "토큰화", "tokeniz"];
/// After one of these, `-p` is a password. Elsewhere it is a port, a package or a folder.
const SIGNS_IN: &[&str] = &["login", "sshpass", "-u", "--user", "--username"];
const LONGEST_ENV: u64 = 64 * 1024;
/// A shorter value is likely to be an everyday word.
const SHORTEST_VALUE: usize = 8;
/// A shorter value of letters alone is likely to be one too: `production`, `postgres`.
const SHORTEST_OF_LETTERS: usize = 16;

#[derive(Default)]
pub struct Secrets {
    values: Vec<String>,
}

impl Secrets {
    pub fn of(folder: &Path) -> Secrets {
        let mut values: Vec<String> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| is_env(&entry.file_name().to_string_lossy()))
            .filter(|entry| {
                entry
                    .metadata()
                    .is_ok_and(|meta| meta.is_file() && meta.len() <= LONGEST_ENV)
            })
            .filter_map(|entry| std::fs::read(entry.path()).ok())
            .flat_map(|text| values_in(&String::from_utf8_lossy(&text)))
            .collect();
        // The longest first: one may be a part of another.
        values.sort_by_key(|value| std::cmp::Reverse(value.len()));
        Secrets { values }
    }

    pub fn hide(&self, text: &str) -> String {
        self.take_out(text, without_folders)
    }

    /// For what stays on this computer, where it may matter in which folder something is.
    pub fn hide_here(&self, text: &str) -> String {
        self.take_out(text, |word| word)
    }

    fn take_out(&self, text: &str, and_more: fn(&str) -> &str) -> String {
        let text = self
            .values
            .iter()
            .fold(text.to_string(), |text, value| text.replace(value, HIDDEN));
        let mut before = Before::Nothing;
        let mut is_signing_in = false;
        text.split_whitespace()
            .map(|word| {
                let (shown, now) = match before {
                    Before::Value => one(word, &before),
                    _ => flag(word, is_signing_in).unwrap_or_else(|| one(word, &before)),
                };
                before = now;
                is_signing_in |= SIGNS_IN.contains(&word);
                and_more(shown)
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn is_env(name: &str) -> bool {
    let is_a_sample = ["example", "sample", "template"]
        .iter()
        .any(|kind| name.ends_with(kind));
    (name == ".env" || name.starts_with(".env.")) && !is_a_sample
}

fn values_in(env: &str) -> Vec<String> {
    env.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .flat_map(|(name, value)| {
            let value = without_its_dress(value);
            let is_secret = names_one(name) || may_name_one(name) || looks_secret(value);
            [
                is_secret.then_some(value).or_else(|| random_part(value)),
                password_in(value),
            ]
        })
        .flatten()
        .filter(|value| {
            let length = value.chars().count();
            let is_a_word = value.chars().all(char::is_alphabetic) && length < SHORTEST_OF_LETTERS;
            length >= SHORTEST_VALUE && !is_a_word
        })
        .map(str::to_string)
        .collect()
}

fn without_its_dress(value: &str) -> &str {
    let value = value.trim();
    for quote in ['"', '\''] {
        if let Some((inside, _)) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.split_once(quote))
        {
            return inside;
        }
    }
    value.split(" #").next().unwrap_or_default().trim_end()
}

fn random_part(value: &str) -> Option<&str> {
    value
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| {
            part.len() >= SHORTEST_VALUE
                && part.bytes().any(|b| b.is_ascii_digit())
                && part.bytes().any(|b| b.is_ascii_alphabetic())
        })
        .then_some(value)
}

fn password_in(address: &str) -> Option<&str> {
    let (_, rest) = address.split_once("://")?;
    let (sign_in, _) = rest.split('/').next()?.rsplit_once('@')?;
    sign_in.split_once(':').map(|(_, password)| password)
}

#[derive(PartialEq)]
enum Before {
    Nothing,
    Name,
    Value,
    MaybeValue,
}

fn flag(word: &str, is_signing_in: bool) -> Option<(&str, Before)> {
    if is_signing_in && !word.starts_with("--") {
        match word.strip_prefix("-p") {
            Some("") => return Some((word, Before::Value)),
            Some(_) => return Some((HIDDEN, Before::Nothing)),
            None => {}
        }
    }
    let takes_a_secret = word.starts_with('-')
        && !word.contains(['=', ':'])
        && (names_one(word) || may_name_one(word));
    takes_a_secret.then_some((word, Before::Value))
}

fn one<'a>(word: &'a str, before: &Before) -> (&'a str, Before) {
    let bare = bare(word);
    let lower = bare.to_lowercase();
    match before {
        Before::Name if ["=", ":", "=>", ":="].contains(&word) => return (word, Before::Value),
        Before::Name if ["is", "was"].contains(&lower.as_str()) => {
            return (word, Before::MaybeValue)
        }
        Before::Value if lower == "bearer" || lower == "basic" => return (word, Before::Value),
        Before::Value => return (HIDDEN, Before::Nothing),
        Before::MaybeValue if is_no_word(bare) => return (HIDDEN, Before::Nothing),
        _ => {}
    }
    if lower == "bearer" {
        return (word, Before::MaybeValue);
    }
    for part in bare.split([',', ';', '&', '?']) {
        let Some((name, value)) = part.split_once(['=', ':']) else {
            continue;
        };
        let quotes = ['"', '\'', '`', '{', '}', '[', ']', ' '];
        let value = value.trim_matches(quotes);
        let has_a_secret_name = names_one(name) || (!value.is_empty() && may_name_one(name));
        if has_a_secret_name && value.is_empty() {
            return (word, Before::Value);
        }
        if has_a_secret_name || looks_secret(value) {
            return (HIDDEN, Before::Nothing);
        }
    }
    if looks_secret(bare) {
        return (HIDDEN, Before::Nothing);
    }
    let next = match names_one(bare) {
        true if ["은", "는", "이", "가"]
            .iter()
            .any(|end| bare.ends_with(end)) =>
        {
            Before::MaybeValue
        }
        true => Before::Name,
        false => Before::Nothing,
    };
    (word, next)
}

fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| "\"'`()[]{}<>,.;".contains(c))
}

fn names_one(name: &str) -> bool {
    let name = NO_SECRET
        .iter()
        .fold(name.to_lowercase(), |name, word| name.replace(word, ""));
    NAMES_A_SECRET.iter().any(|secret| name.contains(secret))
}

fn may_name_one(name: &str) -> bool {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|part| MAY_NAME_A_SECRET.contains(&part))
}

fn is_no_word(text: &str) -> bool {
    text.bytes()
        .any(|b| b.is_ascii_digit() || b"!@#$%^&*_+=/".contains(&b))
}

fn looks_secret(word: &str) -> bool {
    let is_key = word.len() >= 12 && KEY_PREFIXES.iter().any(|prefix| word.starts_with(prefix));
    let is_random = word.len() >= 20
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=_-".contains(&b))
        && word.split(['-', '_', '/']).any(|part| {
            part.len() >= 16
                && part.bytes().any(|b| b.is_ascii_digit())
                && part.bytes().any(|b| b.is_ascii_alphabetic())
        });
    let is_address = word.split_once('@').is_some_and(|(before, after)| {
        let is_a_package = !before.contains(':') && is_a_version(after);
        !before.is_empty() && after.contains('.') && !is_a_package
    });
    let has_a_sign_in = word.split_once("://").is_some_and(|(_, rest)| {
        rest.split('/')
            .next()
            .is_some_and(|host| host.contains('@'))
    });
    is_key || is_random || is_address || has_a_sign_in
}

/// `react@18.2.0` names a package, not someone's address. A host by its numbers has four of them.
fn is_a_version(word: &str) -> bool {
    let numbers = word.trim_start_matches(['v', '^', '~']);
    let parts: Vec<&str> = numbers.split('.').collect();
    let is_a_number = |part: &&str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    (2..=3).contains(&parts.len()) && parts.iter().all(is_a_number)
}

fn without_folders(word: &str) -> &str {
    let bare = bare(word);
    let is_whole = bare.starts_with('/') || bare.starts_with("~/") || bare.get(1..3) == Some(":\\");
    if !is_whole {
        return word;
    }
    bare.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(word)
}

/// What is about to be written down, without the secrets of the project it is about, and only then
/// cut to its length: a part of a secret is not known for one.
pub fn clean(what: What, folder: &Path) -> What {
    let secrets = Secrets::of(folder);
    let hide = |text: String| secrets.hide(&text);
    let brief = |text: String, most: usize| one_line(&secrets.hide(&text), most);
    match what {
        What::Ran {
            command,
            passed,
            error,
        } => What::Ran {
            command: hide(command),
            passed,
            error: hide(error),
        },
        What::Ended(words) => What::Ended(brief(words, LAST_WORDS)),
        What::Goal {
            goal,
            topic,
            blocked,
            is_across,
            with,
        } => What::Goal {
            goal: brief(goal, GOAL),
            topic: brief(topic, TOPIC),
            blocked: blocked.map(|why| brief(why, GOAL)),
            is_across,
            with,
        },
        What::Learned { id, kind, line } => What::Learned {
            id,
            kind,
            line: brief(line, LINE),
        },
        What::Kept {
            id,
            goal,
            after,
            to,
            person,
            hands_over,
            priority,
        } => What::Kept {
            id,
            goal: brief(goal, if to.is_empty() { GOAL } else { LINE }),
            after,
            to,
            person,
            hands_over,
            priority,
        },
        What::Answered { id, answer, by } => What::Answered {
            id,
            by,
            answer: brief(answer, LINE),
        },
        What::Told
        | What::Compacted
        | What::Prompted
        | What::Touching(_)
        | What::Found(_)
        | What::Unlearned(_)
        | What::Taken(_)
        | What::Picked { .. }
        | What::Brought { .. }
        | What::Moved(_)
        | What::Joined(_)
        | What::Parted(_)
        | What::Sorted(_)
        | What::Linked { .. }
        | What::Crossed(_) => what,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_looks_secret_or_private_does_not_leave() {
        for (said, left) in [
            (
                "Use sk-ant-api03-abcdef for billing",
                "Use [hidden] for billing",
            ),
            (
                "seed --password hunter2 now",
                "seed --password [hidden] now",
            ),
            (
                "docker login -u kim -p hunter2 reg",
                "docker login -u kim -p [hidden] reg",
            ),
            (
                "mysql -u root -phunter2 shop",
                "mysql -u root [hidden] shop",
            ),
            ("cargo test -p pelta", "cargo test -p pelta"),
            ("set PASSWORD=hunter2 first", "set [hidden] first"),
            ("비밀번호: 1234 로 로그인", "비밀번호: [hidden] 로 로그인"),
            ("비밀번호는 qwer1234 입니다", "비밀번호는 [hidden] 입니다"),
            ("mail kim@example.com about it", "mail [hidden] about it"),
            ("log in as deploy@10.0.0.5", "log in as [hidden]"),
            ("log in as kim:hunter2@10.1", "log in as [hidden]"),
            ("log in with P@5.5word", "log in with [hidden]"),
            (
                "rotate 9f86d081884c7d659a2feaa0c55ad015 now",
                "rotate [hidden] now",
            ),
            (
                "fix /Users/kim/work/client/pay.ts and src/cart.ts",
                "fix pay.ts and src/cart.ts",
            ),
            ("AWS_SECRET_ACCESS_KEY=abc", "[hidden]"),
            ("SECRET_KEY=abc", "[hidden]"),
            ("STRIPE_KEY=abc", "[hidden]"),
            ("use x=sk_live_abcdefgh", "use [hidden]"),
            ("DATABASE_URL=postgres://app:pw@localhost/x", "[hidden]"),
            (r#"send {"a":1,"password":"abc"}"#, "send [hidden]"),
            ("'token':'abc'", "[hidden]"),
            ("PASSWORD = abc now", "PASSWORD = [hidden] now"),
            (
                "Authorization: Bearer abc",
                "Authorization: Bearer [hidden]",
            ),
            ("the password is hunter2", "the password is [hidden]"),
        ] {
            assert_eq!(Secrets::default().hide(said), left);
        }
        assert_eq!(
            Secrets::default().hide_here("read /Users/kim/plan.md with sk-ant-api03-abcdef"),
            "read /Users/kim/plan.md with [hidden]"
        );
    }

    #[test]
    fn everyday_words_stay() {
        for kept in [
            "결제 금액 고치기",
            "Make the token refresh survive a restart",
            "The password is wrong after a reset",
            "비밀번호는 여덟 자 이상으로",
            "Move internationalization-2-helpers to a crate",
            "Fix 10:30 rounding in v1.2.3",
            "crates/pelta/src/core/overlap.rs reads twice",
            "Key bindings: add one for search",
            "암호화: 새 방식",
            "Tokenizer: split on commas",
            "Upgrade react@18.2.0 and golang.org/x/tools@v0.20.0",
        ] {
            assert_eq!(Secrets::default().hide(kept), kept);
        }
    }

    #[test]
    fn a_value_from_the_projects_own_env_file_is_known() {
        let root = std::env::temp_dir().join(format!("env-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join(".env.local"),
            "# A=commented out\nDB_PASSWORD=\"correct horse\"\nPORT=3000\nNODE_ENV=production\n\
             API=http://localhost:3000\nMODEL=large-4o-mini\nPOSTGRES_PASSWORD=postgres\n\
             PIN=a8f3k2m9 # for tests\nDB=postgres://app:tr0ub4dor@db/x\n",
        )
        .unwrap();
        std::fs::write(root.join(".env.example"), "DB=your password\n").unwrap();
        let secrets = Secrets::of(&root);
        assert_eq!(
            secrets.hide("It says correct horse on port 3000, not your password"),
            "It says [hidden] on port 3000, not your password"
        );
        assert_eq!(
            secrets.hide("a8f3k2m9 and tr0ub4dor fail"),
            "[hidden] and [hidden] fail"
        );
        for kept in [
            "Fix the production build",
            "Open http://localhost:3000 with large-4o-mini",
            "Upgrade postgres",
            "return int(amount) // 10 * 10",
        ] {
            assert_eq!(secrets.hide(kept), kept);
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
