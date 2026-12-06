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
                && !rest.to_lowercase().starts_with("n't")
                && !contraction(rest)
                && before != Some('\'');
            if whole {
                candidates.push((found, index));
            }
        }
    }
    candidates.sort_by_key(|(found, _)| found.start());
    let mut replaced_text = String::with_capacity(text.len());
    let mut fired = Vec::new();
    let mut last = 0;
    for (found, index) in candidates {
        if found.start() < last {
            continue;
        }
        replaced_text.push_str(&text[last..found.start()]);
        replaced_text.push_str(&replacements[index].to);
        last = found.end();
        if !fired.contains(&index) {
            fired.push(index);
        }
    }
    replaced_text.push_str(&text[last..]);
    fired.sort_unstable();
    (replaced_text, fired)
}

fn contraction(rest: &str) -> bool {
    let mut chars = rest.chars();
    let (quote, letter, after) = (chars.next(), chars.next(), chars.next());
    quote == Some('\'')
        && letter.is_some_and(char::is_alphabetic)
        && !(letter == Some('s') && !after.is_some_and(char::is_alphanumeric))
}
