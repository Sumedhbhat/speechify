use super::TextStage;
use super::words::{Word, map_lines};

const MEANT_TWICE: [&str; 9] = ["had", "that", "very", "really", "no", "bye", "ha", "so", "many"];

pub struct Repeats;

impl TextStage for Repeats {
    fn apply(&self, text: &str) -> String {
        map_lines(text, collapse)
    }
}

fn collapse(tokens: &[&str]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::with_capacity(tokens.len());
    for token in tokens {
        match kept.last_mut() {
            Some(previous) if stutters(previous, token) => *previous = merged(previous, token),
            _ => kept.push((*token).to_string()),
        }
    }
    kept
}

fn merged(previous: &str, token: &str) -> String {
    let (first, second) = (Word::split(previous), Word::split(token));
    format!("{}{}{}", first.leading, second.core, second.trailing)
}

fn stutters(previous: &str, token: &str) -> bool {
    let (first, second) = (Word::split(previous), Word::split(token));
    let repeated = first.core.to_lowercase();
    first.trailing.is_empty()
        && second.leading.is_empty()
        && second
            .trailing
            .chars()
            .all(|c| matches!(c, ',' | ';' | ':' | '.' | '!' | '?'))
        && first.is_plain_word()
        && repeated == second.core.to_lowercase()
        && !MEANT_TWICE.contains(&repeated.as_str())
}
