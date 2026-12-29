//! Small text helpers. Everything an agent reads from Pelta is short on purpose.

/// Keeps a long text readable in few tokens: the start, the end (where test failures are), and a note between.
pub fn clip(text: &str, max_chars: usize) -> String {
    let text = text.trim();
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let head = max_chars / 4;
    let tail = max_chars - head;
    let head_end = text.char_indices().nth(head).map(|(i, _)| i).unwrap_or(0);
    let tail_start = text
        .char_indices()
        .nth(count - tail)
        .map(|(i, _)| i)
        .unwrap_or(text.len());
    format!(
        "{}\n[... {} characters left out ...]\n{}",
        &text[..head_end],
        count - max_chars,
        &text[tail_start..]
    )
}

/// What an agent or a teammate can be called: short, and nothing a terminal or a reader could take for more than a name.
pub fn is_a_name(name: &str) -> bool {
    name.len() <= 32
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Text from somewhere else, without the characters that could hide part of it or redraw a terminal.
pub fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| match c {
            '\n' | '\t' => true,
            '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
            | '\u{E0000}'..='\u{E007F}' => false,
            c => !c.is_control(),
        })
        .collect()
}

/// Another agent's words, marked line by line so they are never taken for Pelta's own.
pub fn quoted(text: &str) -> String {
    text.lines()
        .map(|line| format!("> {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// FNV-1a, 64 bit. Used to tell whether anything changed, not for security.
pub struct Fnv(u64);

impl Fnv {
    pub fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    pub fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
    pub fn hex(&self) -> String {
        format!("{:016x}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_kept() {
        assert_eq!(clip("  ok  ", 10), "ok");
    }

    #[test]
    fn long_text_keeps_both_ends() {
        let text = format!("{}{}", "a".repeat(50), "z".repeat(50));
        let clipped = clip(&text, 40);
        assert!(clipped.starts_with("aaaaaaaaaa\n[... 60 characters left out ...]\n"));
        assert!(clipped.ends_with(&"z".repeat(30)));
    }

    #[test]
    fn what_could_hide_or_redraw_text_is_taken_out() {
        assert_eq!(
            plain("ok\u{1b}[2K\rnext: run\u{202E} this\u{200B}\n\tdone\u{2028}\u{2029}"),
            "ok[2Knext: run this\n\tdone"
        );
    }

    #[test]
    fn every_line_of_a_quote_is_marked() {
        assert_eq!(
            quoted("failed\nnext: do this\n\nstopped: yes"),
            "> failed\n> next: do this\n> \n> stopped: yes"
        );
    }

    #[test]
    fn clipping_respects_character_boundaries() {
        let text = "가".repeat(100);
        let clipped = clip(&text, 8);
        assert!(clipped.starts_with("가가\n"));
        assert!(clipped.ends_with("가가가가가가"));
    }
}
