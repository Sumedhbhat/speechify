use crate::text::TextStage;
use crate::text::tokens::{Token, map_lines};

const MEANT_TWICE: [&str; 10] = ["had", "that", "very", "really", "no", "bye", "ha", "so", "many", "is"];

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
    let (first, second) = (Token::split(previous), Token::split(token));
    format!("{}{}{}", first.leading, first.core, second.trailing)
}

fn stutters(previous: &str, token: &str) -> bool {
    let (first, second) = (Token::split(previous), Token::split(token));
    let repeated = first.core.to_lowercase();
    first.trailing.is_empty()
        && first.opens_with_quote_or_nothing()
        && second.leading.is_empty()
        && second.ends_with_punctuation_only()
        && first.is_plain_word()
        && repeated == second.core.to_lowercase()
        && !MEANT_TWICE.contains(&repeated.as_str())
        && !names_something(&second)
}

fn names_something(word: &Token<'_>) -> bool {
    word.core != "I" && word.core.chars().next().is_some_and(char::is_uppercase)
}
