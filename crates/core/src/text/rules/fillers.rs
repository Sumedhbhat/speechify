use crate::text::TextStage;
use crate::text::tokens::{Token, capitalise_if_plain, ends_sentence, map_lines};

const FILLERS: [&str; 7] = ["um", "umm", "uh", "uhh", "uhm", "erm", "hmm"];

pub struct Fillers;

impl TextStage for Fillers {
    fn apply(&self, text: &str) -> String {
        map_lines(text, remove_fillers)
    }
}

fn remove_fillers(tokens: &[&str]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::with_capacity(tokens.len());
    let mut capital_owed = false;
    for token in tokens {
        let word = Token::split(token);
        if !is_filler(&word) {
            let next = if capital_owed { capitalise_if_plain(token) } else { (*token).to_string() };
            kept.push(next);
            capital_owed = false;
            continue;
        }
        capital_owed |= opens_sentence(&kept, &word);
        if let Some(previous) = kept.last_mut() {
            carry_sentence_end(previous, word.trailing);
        }
    }
    kept
}

fn opens_sentence(kept: &[String], filler: &Token<'_>) -> bool {
    let after_sentence = kept
        .last()
        .is_none_or(|previous| ends_sentence(Token::split(previous).trailing));
    after_sentence && filler.core.chars().next().is_some_and(char::is_uppercase)
}

fn is_filler(word: &Token<'_>) -> bool {
    let shouted = word.core.chars().count() > 1 && word.core.chars().all(char::is_uppercase);
    word.leading.is_empty()
        && word.ends_with_punctuation_only()
        && !shouted
        && FILLERS.contains(&word.core.to_lowercase().as_str())
}

fn carry_sentence_end(previous: &mut String, ending: &str) {
    if !ends_sentence(ending) {
        return;
    }
    let kept = Token::split(previous);
    if kept.ends_weakly() {
        let without_weak = previous.len() - kept.trailing.len();
        previous.truncate(without_weak);
        previous.push_str(ending);
    }
}
