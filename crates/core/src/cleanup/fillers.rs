use super::TextStage;
use super::words::{Word, ends_sentence, map_lines};

const FILLERS: [&str; 7] = ["um", "umm", "uh", "uhh", "uhm", "erm", "hmm"];

pub struct Fillers;

impl TextStage for Fillers {
    fn apply(&self, text: &str) -> String {
        map_lines(text, remove_fillers)
    }
}

fn remove_fillers(tokens: &[&str]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::with_capacity(tokens.len());
    for token in tokens {
        let word = Word::split(token);
        if !is_filler(&word) {
            kept.push((*token).to_string());
        } else if let Some(previous) = kept.last_mut() {
            carry_sentence_end(previous, word.trailing);
        }
    }
    kept
}

fn is_filler(word: &Word<'_>) -> bool {
    word.leading.is_empty() && word.ends_weakly_or_sentence() && FILLERS.contains(&word.core.to_lowercase().as_str())
}

fn carry_sentence_end(previous: &mut String, ending: &str) {
    if !ends_sentence(ending) {
        return;
    }
    let kept = Word::split(previous);
    if kept.ends_weakly() {
        let without_weak = previous.len() - kept.trailing.len();
        previous.truncate(without_weak);
        previous.push_str(ending);
    }
}

impl Word<'_> {
    fn ends_weakly_or_sentence(&self) -> bool {
        self.trailing
            .chars()
            .all(|c| matches!(c, ',' | ';' | ':' | '.' | '!' | '?'))
    }
}
