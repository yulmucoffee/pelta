//! Small text helpers. Everything an agent reads from Pelta is short on purpose.

/// Text from somewhere else as one line, without the characters that could hide part of it or
/// redraw a terminal, and no longer than this many characters.
pub fn one_line(text: &str, most: usize) -> String {
    let mut line = String::new();
    let mut chars = 0;
    for word in text.split_whitespace() {
        let word: String = word.chars().filter(|c| is_seen(*c)).collect();
        if word.is_empty() {
            continue;
        }
        if chars > 0 {
            line.push(' ');
            chars += 1;
        }
        for c in word.chars() {
            if chars + 1 >= most {
                line.push('…');
                return line;
            }
            line.push(c);
            chars += 1;
        }
    }
    line
}

fn is_seen(c: char) -> bool {
    !c.is_control()
        && !matches!(c,
            '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
            | '\u{E0000}'..='\u{E007F}')
}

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
    "github_pat_",
    "glpat-",
    "xox",
    "AKIA",
    "ASIA",
    "AIza",
    "eyJ",
    "npm_",
    "hf_",
];
const NAMES_A_SECRET: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "api-key",
    "비밀번호",
    "암호",
    "토큰",
];

/// The same words without those that look like a secret or an address of a person, and with
/// whole paths cut to the file they name.
pub fn without_secrets(text: &str) -> String {
    let mut follows_a_name = false;
    text.split_whitespace()
        .map(|word| {
            let is_value = std::mem::take(&mut follows_a_name);
            let bare = word.trim_matches(|c: char| "\"'`()[]{}<>,.;".contains(c));
            let lower = bare.to_lowercase();
            if let Some((name, value)) = lower.split_once(['=', ':']) {
                if NAMES_A_SECRET.iter().any(|secret| name.ends_with(secret)) {
                    follows_a_name = value.is_empty();
                    return if value.is_empty() { word } else { HIDDEN };
                }
            }
            if is_value || looks_secret(bare) {
                HIDDEN
            } else {
                without_folders(word, bare)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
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
    let is_address = word
        .split_once('@')
        .is_some_and(|(before, after)| !before.is_empty() && after.contains('.'));
    is_key || is_random || is_address
}

fn without_folders<'a>(word: &'a str, bare: &'a str) -> &'a str {
    let is_whole = bare.starts_with('/') || bare.starts_with("~/") || bare.get(1..3) == Some(":\\");
    if !is_whole {
        return word;
    }
    bare.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(bare)
}

/// How long ago, in one short word or two.
pub fn ago(seconds: i64) -> String {
    match seconds.max(0) {
        0..60 => "just now".to_string(),
        s @ 60..3_600 => format!("{}m ago", s / 60),
        s @ 3_600..86_400 => format!("{}h ago", s / 3_600),
        s => format!("{}d ago", s / 86_400),
    }
}

/// The first few of a list, and how many more there are.
pub fn some_of(items: &[String], most: usize, uncounted: usize) -> String {
    let shown = items[..items.len().min(most)].join(", ");
    match items.len().saturating_sub(most) + uncounted {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// FNV-1a, 64 bit. Used to name things, not for security.
pub fn short_name(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_from_elsewhere_is_one_line_with_nothing_hidden_in_it() {
        assert_eq!(
            one_line(
                "ok\u{1b}[2K\r\nnext: run\u{202E} this\u{200B}\n\tnow \u{2028} \u{2029}",
                80
            ),
            "ok[2K next: run this now"
        );
        assert_eq!(one_line("가나다라마", 5), "가나다라…");
        assert_eq!(one_line("가나다라", 5), "가나다라");
    }

    #[test]
    fn what_looks_secret_or_private_does_not_leave() {
        for (said, left) in [
            (
                "Use sk-ant-api03-abcdef for billing",
                "Use [hidden] for billing",
            ),
            ("set PASSWORD=hunter2 first", "set [hidden] first"),
            ("비밀번호: 1234 로 로그인", "비밀번호: [hidden] 로 로그인"),
            ("mail kim@example.com about it", "mail [hidden] about it"),
            (
                "rotate 9f86d081884c7d659a2feaa0c55ad015 now",
                "rotate [hidden] now",
            ),
            (
                "fix /Users/kim/work/client/pay.ts and src/cart.ts",
                "fix pay.ts and src/cart.ts",
            ),
        ] {
            assert_eq!(without_secrets(said), left);
        }
        for kept in [
            "결제 금액 고치기",
            "Make the token refresh survive a restart",
            "Move internationalization-2-helpers to a crate",
            "Fix 10:30 rounding in v1.2.3",
            "crates/pelta/src/core/overlap.rs reads twice",
        ] {
            assert_eq!(without_secrets(kept), kept);
        }
    }

    #[test]
    fn a_long_list_says_how_much_is_left_out() {
        let items = ["a", "b", "c"].map(String::from);
        assert_eq!(some_of(&items, 2, 0), "a, b and 1 more");
        assert_eq!(some_of(&items, 3, 0), "a, b, c");
        assert_eq!(some_of(&items, 3, 4), "a, b, c and 4 more");
    }

    #[test]
    fn a_time_is_said_in_its_largest_part() {
        let said = [-3, 59, 300, 7_300, 200_000].map(ago);
        assert_eq!(said, ["just now", "just now", "5m ago", "2h ago", "2d ago"]);
    }
}
