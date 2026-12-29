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
    fn clipping_respects_character_boundaries() {
        let text = "가".repeat(100);
        let clipped = clip(&text, 8);
        assert!(clipped.starts_with("가가\n"));
        assert!(clipped.ends_with("가가가가가가"));
    }
}
