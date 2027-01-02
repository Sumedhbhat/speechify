use crate::Result;
use crate::text::TextStage;
use crate::text::tokens::{Kept, Token, map_lines};

const MEANT_TWICE: [&str; 10] = ["had", "that", "very", "really", "no", "bye", "ha", "so", "many", "is"];

pub struct Repeats {
    pub kept: Kept,
}

impl TextStage for Repeats {
    fn name(&self) -> &'static str {
        "repeats"
    }

    fn apply(&self, text: &str) -> Result<String> {
        Ok(map_lines(text, |tokens| self.collapse(tokens)))
    }
}

impl Repeats {
    fn collapse(&self, tokens: &[&str]) -> Vec<String> {
        let mut collapsed: Vec<String> = Vec::with_capacity(tokens.len());
        for token in tokens {
            match collapsed.last_mut() {
                Some(previous) if self.stutters(previous, token) => *previous = merged(previous, token),
                _ => collapsed.push((*token).to_string()),
            }
        }
        collapsed
    }

    fn stutters(&self, previous: &str, token: &str) -> bool {
        let (first, second) = (Token::split(previous), Token::split(token));
        let repeated = first.core.to_lowercase();
        first.trailing.is_empty()
            && first.opens_with_quote_or_nothing()
            && second.leading.is_empty()
            && second.ends_with_punctuation_only()
            && first.is_plain_word()
            && repeated == second.core.to_lowercase()
            && !MEANT_TWICE.contains(&repeated.as_str())
            && !self.kept.contains(&format!("{} {}", first.core, second.core))
    }
}

fn merged(previous: &str, token: &str) -> String {
    let (first, second) = (Token::split(previous), Token::split(token));
    format!("{}{}{}", first.leading, first.core, second.trailing)
}
