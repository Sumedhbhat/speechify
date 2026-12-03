//! Spoken punctuation and line-break commands.

use regex::Regex;
use std::sync::LazyLock;

static BREAKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[,.]?\s*\b(start a new paragraph|new paragraph|next paragraph|new line|next line|line break|skip a line)\b[,.]?\s*").unwrap()
});

static MARKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\b[\w']+)?([,.]?\s*)\b(full stop|comma|question mark|exclamation mark|exclamation point|semicolon|colon)\b[,.]?").unwrap()
});

/// "Remove the comma" is talking about punctuation, not dictating it.
const DETERMINERS: &[&str] = &[
    "the", "a", "an", "this", "that", "your", "my", "each", "every", "no", "extra", "missing", "of",
];

/// Noun phrases ("a new paragraph about…", "the next line") are content.
/// A following preposition also attaches content to the noun.
fn noun(previous: &str, following: &str) -> bool {
    DETERMINERS.contains(&previous) || ["of", "about", "in", "for", "from", "with", "on"].contains(&following)
}

/// The break that a spoken "new line" or "new paragraph" at the very start
/// of `text` asks for, judged as `apply` judges it in the middle of text.
pub(crate) fn leading_break(text: &str) -> Option<&'static str> {
    let text = &super::fillers::remove(text, &mut super::Edits::default());
    let caps = BREAKS.captures(text).filter(|caps| caps.get(0).unwrap().start() == 0)?;
    let command = caps.get(1).unwrap();
    let following = text[command.end()..]
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    if noun("", &following) {
        None
    } else if command.as_str().to_lowercase().contains("paragraph") {
        Some("\n\n")
    } else {
        Some("\n")
    }
}

pub fn apply(text: &str) -> String {
    let text = MARKS.replace_all(text, |caps: &regex::Captures| {
        let previous = caps.get(1).map_or("", |m| m.as_str());
        if DETERMINERS.contains(&previous.to_lowercase().as_str()) {
            return caps[0].to_string();
        }
        let mark = match caps[3].to_lowercase().as_str() {
            "full stop" => ".",
            "comma" => ",",
            "question mark" => "?",
            "semicolon" => ";",
            "colon" => ":",
            _ => "!",
        };
        format!("{previous}{mark}")
    });
    let text = BREAKS.replace_all(&text, |caps: &regex::Captures| {
        let command = caps.get(1).unwrap();
        let previous = text[..command.start()]
            .trim_end_matches(|c: char| c.is_whitespace() || c == ',')
            .split_whitespace()
            .last()
            .unwrap_or("")
            .to_lowercase();
        let following = text[command.end()..]
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if noun(&previous, &following) {
            caps[0].to_string()
        } else if command.as_str().to_lowercase().contains("paragraph") {
            "\n\n".into()
        } else {
            "\n".into()
        }
    });
    let lines: Vec<String> = text.split('\n').map(super::tidy::tidy).collect();
    lines.join("\n").trim().to_string()
}

#[cfg(test)]
#[path = "../../tests/unit/format/spoken.rs"]
mod tests;
