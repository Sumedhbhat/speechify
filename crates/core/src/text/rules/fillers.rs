use crate::Result;
use crate::text::TextStage;
use crate::text::tokens::{Kept, Token, capitalise_if_plain, ends_sentence, map_lines};

pub const FILLERS: [&str; 7] = ["um", "umm", "uh", "uhh", "uhm", "erm", "hmm"];

pub struct Fillers {
    pub kept: Kept,
}

impl TextStage for Fillers {
    fn name(&self) -> &'static str {
        "fillers"
    }

    fn apply(&self, text: &str) -> Result<String> {
        Ok(map_lines(text, |tokens| self.remove_fillers(tokens)))
    }
}

impl Fillers {
    fn remove_fillers(&self, tokens: &[&str]) -> Vec<String> {
        let mut remaining: Vec<String> = Vec::with_capacity(tokens.len());
        let mut capital_owed = false;
        for token in tokens {
            let word = Token::split(token);
            if !self.is_filler(&word) {
                let next = if capital_owed { capitalise_if_plain(token, &self.kept) } else { (*token).to_string() };
                remaining.push(next);
                capital_owed = false;
                continue;
            }
            capital_owed |= opens_sentence(&remaining, &word);
            if let Some(previous) = remaining.last_mut() {
                carry_sentence_end(previous, word.trailing);
            }
        }
        remaining
    }

    fn is_filler(&self, word: &Token<'_>) -> bool {
        word.leading.is_empty()
            && word.ends_with_punctuation_only()
            && !self.kept.contains(word.core)
            && FILLERS.contains(&word.core.to_lowercase().as_str())
    }
}

fn opens_sentence(remaining: &[String], filler: &Token<'_>) -> bool {
    let after_sentence = remaining
        .last()
        .is_none_or(|previous| ends_sentence(Token::split(previous).trailing));
    after_sentence && filler.core.chars().next().is_some_and(char::is_uppercase)
}

fn carry_sentence_end(previous: &mut String, ending: &str) {
    if !ends_sentence(ending) {
        return;
    }
    let before = Token::split(previous);
    if before.ends_weakly() {
        let without_weak = previous.len() - before.trailing.len();
        previous.truncate(without_weak);
        previous.push_str(ending);
    }
}
