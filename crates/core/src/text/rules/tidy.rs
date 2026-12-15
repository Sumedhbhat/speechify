use crate::text::TextStage;
use crate::text::tokens::{ATTACHING, capitalise_if_plain, map_lines};

pub struct Tidy;

impl TextStage for Tidy {
    fn apply(&self, text: &str) -> String {
        map_lines(text, tidy_line).trim().to_string()
    }
}

fn tidy_line(tokens: &[&str]) -> Vec<String> {
    let dangling = |token: &&&str| token.chars().all(|c| ATTACHING.contains(&c)) && !token.contains(['?', '!', '.']);
    let mut kept: Vec<String> = tokens
        .iter()
        .skip_while(dangling)
        .map(|token| (*token).to_string())
        .collect();
    if let Some(first) = kept.first_mut() {
        *first = capitalise_if_plain(first);
    }
    kept
}
