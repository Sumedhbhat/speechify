use super::Edits;
use regex::Regex;
use std::sync::LazyLock;

static FILLER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(^|[\s,])(?:u+m+|u+h+m*|e+r+m+|er|a+h+|h+m+|m+h+m+|mm+)\b[,.]?").unwrap());

const STUTTERS: &[&str] = &[
    "the", "a", "an", "i", "to", "and", "we", "is", "it", "of", "in", "so", "but", "my", "you", "that's", "it's",
    "i'm", "for", "on", "with", "this", "he", "she", "they", "if", "can",
];

pub fn remove(text: &str, edits: &mut Edits) -> String {
    let mut count = 0;
    let stripped = FILLER.replace_all(text, |matches: &regex::Captures| {
        count += 1;
        matches[1].to_string()
    });
    let mut words: Vec<&str> = Vec::new();
    for word in stripped.split(' ') {
        let repeated = words.last().is_some_and(|last: &&str| {
            last.eq_ignore_ascii_case(word) && STUTTERS.contains(&word.to_lowercase().as_str())
        });
        if repeated {
            count += 1;
        } else {
            words.push(word);
        }
    }
    edits.fillers += count;
    super::tidy::tidy(&words.join(" "))
}
