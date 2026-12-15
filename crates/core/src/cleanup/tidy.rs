use super::TextStage;
use super::words::{Word, map_lines};

const ATTACHING: [char; 6] = [',', '.', '?', '!', ';', ':'];

pub struct Tidy;

impl TextStage for Tidy {
    fn apply(&self, text: &str) -> String {
        map_lines(text, tidy_line).trim().to_string()
    }
}

fn tidy_line(tokens: &[&str]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::with_capacity(tokens.len());
    for token in tokens {
        let standalone = token.chars().all(|c| ATTACHING.contains(&c));
        match kept.last_mut() {
            Some(previous) if standalone => previous.push_str(token),
            None if standalone && !token.contains(['?', '!', '.']) => {}
            _ => kept.push((*token).to_string()),
        }
    }
    if let Some(first) = kept.first_mut() {
        *first = capitalise_if_plain(first);
    }
    kept
}

fn capitalise_if_plain(token: &str) -> String {
    let word = Word::split(token);
    let plain = word.leading.is_empty()
        && word.is_plain_word()
        && word.ends_with_punctuation_only()
        && word.core.chars().all(|c| !c.is_uppercase());
    if !plain {
        return token.to_string();
    }
    let mut chars = token.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}
