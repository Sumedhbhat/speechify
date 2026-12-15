use crate::Result;
use crate::text::TextStage;
use crate::text::tokens::{ATTACHING, Kept, capitalise_if_plain, map_lines};

pub struct Tidy {
    pub kept: Kept,
}

impl TextStage for Tidy {
    fn name(&self) -> &'static str {
        "tidy"
    }

    fn apply(&self, text: &str) -> Result<String> {
        Ok(map_lines(text, |tokens| tidy_line(tokens, &self.kept))
            .trim()
            .to_string())
    }
}

fn tidy_line(tokens: &[&str], kept: &Kept) -> Vec<String> {
    let dangling = |token: &&&str| token.chars().all(|c| ATTACHING.contains(&c)) && !token.contains(['?', '!', '.']);
    let mut tidied: Vec<String> = tokens
        .iter()
        .skip_while(dangling)
        .map(|token| (*token).to_string())
        .collect();
    if let Some(first) = tidied.first_mut() {
        *first = capitalise_if_plain(first, kept);
    }
    tidied
}
