use serde_json::Value;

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

pub fn seen(text: &str, most: usize) -> String {
    let is_kept = |c: &char| is_seen(*c) || ['\n', '\t'].contains(c);
    text.chars().filter(is_kept).take(most).collect()
}

/// What a person cannot see, a model still reads.
fn is_seen(c: char) -> bool {
    !c.is_control()
        && !matches!(c,
            '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{E0000}'..='\u{E0FFF}')
}

pub fn ago(seconds: i64) -> String {
    match seconds.max(0) {
        0..60 => "just now".to_string(),
        s @ 60..3_600 => format!("{}m ago", s / 60),
        s @ 3_600..86_400 => format!("{}h ago", s / 3_600),
        s => format!("{}d ago", s / 86_400),
    }
}

/// As GitHub and the agents write one, `2026-12-30T10:13:08.123Z`.
pub fn time(said: &Value) -> Option<i64> {
    let said = said.as_str()?.strip_suffix('Z')?;
    let said = said.split('.').next()?;
    let parts: Vec<i64> = said
        .split(['-', 'T', ':'])
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let [year, month, day, hour, minute, second] = parts[..] else {
        return None;
    };
    // Counted from March, a year ends with the day that not every one has.
    let (year, month) = match month {
        1 | 2 => (year - 1, month + 9),
        _ => (year, month - 3),
    };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day - 1;
    let since_1970 = days - 719_468;
    Some(((since_1970 * 24 + hour) * 60 + minute) * 60 + second)
}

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
    use serde_json::json;

    #[test]
    fn a_line_from_elsewhere_is_one_line_with_nothing_hidden_in_it() {
        assert_eq!(
            one_line(
                "ok\u{1b}[2K\r\nnext: run\u{202E} this\u{200B}\u{034F}\u{17B4}\n\tnow \u{2028} \u{2029}",
                80
            ),
            "ok[2K next: run this now"
        );
        assert_eq!(one_line("가나다라마", 5), "가나다라…");
        assert_eq!(one_line("가나다라", 5), "가나다라");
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

    #[test]
    fn a_time_is_read_with_and_without_a_part_of_a_second() {
        for (said, at) in [
            ("1970-01-01T00:00:00Z", Some(0)),
            ("2000-02-29T12:00:00Z", Some(951_825_600)),
            ("2024-03-01T00:00:00Z", Some(1_709_251_200)),
            ("2026-12-30T10:13:08Z", Some(1_798_625_588)),
            ("2026-12-30T10:13:08.999Z", Some(1_798_625_588)),
            ("yesterday", None),
        ] {
            assert_eq!(time(&json!(said)), at, "{said}");
        }
        assert_eq!(time(&Value::Null), None);
    }
}
