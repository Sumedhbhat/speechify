use super::TextStage;
use super::words::{bare, trailing_punctuation};

const FILLERS: [&str; 10] = ["um", "umm", "uh", "uhh", "uhm", "er", "erm", "ah", "hmm", "mm"];

pub struct Fillers;

impl TextStage for Fillers {
    fn apply(&self, text: &str) -> String {
        let mut kept: Vec<String> = Vec::new();
        for word in text.split(' ').filter(|word| !word.is_empty()) {
            if !FILLERS.contains(&bare(word).as_str()) {
                kept.push(word.to_string());
            } else if let Some(previous) = kept.last_mut() {
                carry_sentence_end(previous, word);
            }
        }
        kept.join(" ")
    }
}

fn carry_sentence_end(previous: &mut String, filler: &str) {
    let ending = trailing_punctuation(filler);
    if ending.contains(['.', '!', '?']) && trailing_punctuation(previous).is_empty() {
        previous.push_str(ending);
    }
}
