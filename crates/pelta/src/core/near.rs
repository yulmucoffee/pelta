//! Which kept lines say nearly what some words say. Lines share words by chance, so a part counts
//! for more the fewer lines have it.

use std::collections::{BTreeMap, BTreeSet};

use super::work::Note;

/// A word where words are set apart. Where they are written without a gap, each two letters that
/// follow one another, and the letter a run begins with.
fn parts(text: &str) -> BTreeSet<String> {
    let mut parts = BTreeSet::new();
    let lower = text.to_lowercase();
    for run in lower.split(|c: char| !c.is_alphanumeric() && c != '_') {
        let mut rest = run;
        while !rest.is_empty() {
            let is_plain = rest.starts_with(|c: char| c.is_ascii());
            let end = rest.find(|c: char| c.is_ascii() != is_plain);
            let (piece, after) = rest.split_at(end.unwrap_or(rest.len()));
            rest = after;
            let letters: Vec<char> = piece.chars().collect();
            match is_plain || letters.len() == 1 {
                true => drop(parts.insert(piece.to_string())),
                false => {
                    parts.extend(letters.windows(2).map(|two| two.iter().collect()));
                    // Such a word changes its ending with its place in the sentence.
                    parts.insert(format!("^{}", letters[0]));
                }
            }
        }
    }
    parts
}

/// Those that share a part with the words, the nearest first.
pub fn nearest<'a>(words: &str, notes: &[&'a Note], most: usize) -> Vec<&'a Note> {
    let of_each: Vec<BTreeSet<String>> = notes.iter().map(|note| parts(&note.line)).collect();
    let mut in_how_many: BTreeMap<&str, f64> = BTreeMap::new();
    for part in of_each.iter().flatten() {
        *in_how_many.entry(part).or_default() += 1.0;
    }
    let weight = |part: &String| {
        let lines = in_how_many.get(part.as_str()).copied().unwrap_or(0.0);
        (1.0 + notes.len() as f64 / (lines + 0.5)).ln().powi(2)
    };
    let size = |parts: &BTreeSet<String>| parts.iter().map(weight).sum::<f64>().sqrt();
    let asked = parts(words);
    let mut found: Vec<(f64, &Note)> = of_each
        .iter()
        .zip(notes)
        .map(|(parts, note)| {
            let shared: f64 = parts.intersection(&asked).map(weight).sum();
            (shared / size(parts).max(f64::MIN_POSITIVE), *note)
        })
        .filter(|(nearness, _)| *nearness > 0.0)
        .collect();
    found.sort_by(|one, other| other.0.total_cmp(&one.0));
    found.into_iter().take(most).map(|(_, note)| note).collect()
}
