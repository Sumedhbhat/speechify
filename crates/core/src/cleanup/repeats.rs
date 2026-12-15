use super::TextStage;
use super::words::{bare, trailing_punctuation};

const MEANT_TWICE: [&str; 9] = ["had", "that", "very", "really", "no", "bye", "ha", "so", "many"];

pub struct Repeats;

impl TextStage for Repeats {
    fn apply(&self, text: &str) -> String {
        let mut kept: Vec<&str> = Vec::new();
        for word in text.split(' ').filter(|word| !word.is_empty()) {
            if kept.last().is_some_and(|previous| stutters(previous, word)) {
                kept.pop();
            }
            kept.push(word);
        }
        kept.join(" ")
    }
}

fn stutters(previous: &str, word: &str) -> bool {
    let repeated = bare(previous);
    trailing_punctuation(previous).is_empty()
        && !repeated.is_empty()
        && repeated == bare(word)
        && !MEANT_TWICE.contains(&repeated.as_str())
}
