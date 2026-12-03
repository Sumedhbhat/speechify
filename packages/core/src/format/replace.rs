//! Whole-phrase replacements: dictionary corrections and snippets.

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replacement {
    pub from: String,
    pub to: String,
}

impl Replacement {
    pub fn new(from: &str, to: &str) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
        }
    }
}

/// Replaces each phrase where it stands as whole words, ignoring case.
/// Longer phrases win, and a recogniser's stray commas inside a phrase
/// ("my email, address") do not stop a match. Returns the indexes that fired.
pub fn apply_replacements(text: &str, replacements: &[Replacement]) -> (String, Vec<usize>) {
    let mut order: Vec<usize> = (0..replacements.len())
        .filter(|i| !replacements[*i].from.trim().is_empty())
        .collect();
    order.sort_by_key(|i| std::cmp::Reverse(replacements[*i].from.chars().count()));
    if order.is_empty() {
        return (text.to_string(), vec![]);
    }
    let mut candidates = Vec::new();
    for index in order {
        let words: Vec<String> = replacements[index].from.split_whitespace().map(regex::escape).collect();
        let matcher = Regex::new(&format!("(?i){}", words.join(r"[,.]?\s+"))).expect("escaped phrases always compile");
        for found in matcher.find_iter(text) {
            let before = text[..found.start()].chars().next_back();
            let rest = &text[found.end()..];
            let whole = !before.is_some_and(|c| c.is_alphanumeric())
                && !rest.chars().next().is_some_and(|c| c.is_alphanumeric())
                // "can't" and "don't" must not match "can" and "do"; "Asha's" may.
                && !rest.to_lowercase().starts_with("n't")
                && !contraction(rest)
                && before != Some('\'');
            if whole {
                candidates.push((found, index));
            }
        }
    }
    // Stable sorting preserves longest-rule priority at the same position.
    candidates.sort_by_key(|(found, _)| found.start());
    let mut out = String::with_capacity(text.len());
    let mut fired = Vec::new();
    let mut last = 0;
    for (found, index) in candidates {
        if found.start() < last {
            continue;
        }
        out.push_str(&text[last..found.start()]);
        out.push_str(&replacements[index].to);
        last = found.end();
        if !fired.contains(&index) {
            fired.push(index);
        }
    }
    out.push_str(&text[last..]);
    fired.sort_unstable();
    (out, fired)
}

/// An apostrophe continuing the word, other than a possessive.
fn contraction(rest: &str) -> bool {
    let mut chars = rest.chars();
    let (quote, letter, after) = (chars.next(), chars.next(), chars.next());
    quote == Some('\'')
        && letter.is_some_and(char::is_alphabetic)
        && !(letter == Some('s') && !after.is_some_and(char::is_alphanumeric))
}

#[cfg(test)]
#[path = "../../tests/unit/format/replace.rs"]
mod tests;
