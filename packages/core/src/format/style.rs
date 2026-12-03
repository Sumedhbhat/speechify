//! Tone per destination: formal, casual, very casual, excited.

use crate::settings::Style;

/// Casual drops the closing full stop only on messages this short.
const CASUAL_SENTENCES: usize = 10;

fn sentences(text: &str) -> usize {
    text.split_inclusive(['.', '!', '?'])
        .filter(|part| part.chars().any(char::is_alphanumeric))
        .count()
}

fn is_list(text: &str) -> bool {
    text.lines()
        .any(|line| line.starts_with("- ") || line.split_once(". ").is_some_and(|(n, _)| n.parse::<u32>().is_ok()))
}

fn drop_final_stop(text: &str) -> String {
    match text.strip_suffix('.') {
        Some(rest) if !rest.ends_with('.') => rest.to_string(),
        _ => text.to_string(),
    }
}

/// Lowercases sentence starts, keeping "I", acronyms and mixed-case names.
fn lowercase_starts(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    for word in text.split_inclusive([' ', '\n']) {
        let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
        let plain = bare.len() > 1
            && bare.chars().next().is_some_and(char::is_uppercase)
            && bare.chars().skip(1).all(|c| c.is_lowercase() || c == '\'')
            && !bare.starts_with("I'");
        if start && plain {
            let at = word.find(char::is_alphabetic).unwrap();
            out.push_str(&word[..at]);
            let first = word[at..].chars().next().unwrap();
            out.extend(first.to_lowercase());
            out.push_str(&word[at + first.len_utf8()..]);
        } else {
            out.push_str(word);
        }
        let end = word.trim_end();
        start = end.ends_with(['.', '!', '?']) || word.ends_with('\n') || (start && bare.is_empty());
    }
    out
}

pub fn apply_style(text: &str, style: Style) -> String {
    let list = is_list(text);
    let ends_plain = text.chars().last().is_some_and(char::is_alphanumeric);
    match style {
        // A sentence gets its full stop; fragments, lists and one-word replies do not.
        Style::Formal if ends_plain && !list && text.split_whitespace().count() >= 3 => {
            format!("{text}.")
        }
        Style::Formal => text.to_string(),
        Style::Casual if sentences(text) <= CASUAL_SENTENCES && !list => drop_final_stop(text),
        Style::Casual => text.to_string(),
        Style::VeryCasual if list => text.to_string(),
        Style::VeryCasual => lowercase_starts(&drop_final_stop(text)),
        Style::Excited if list => text.to_string(),
        Style::Excited if ends_plain => format!("{text}!"),
        Style::Excited => match text.strip_suffix('.') {
            Some(rest) if !rest.ends_with('.') => format!("{rest}!"),
            _ => text.to_string(),
        },
    }
}

#[cfg(test)]
#[path = "../../tests/unit/format/style.rs"]
mod tests;
