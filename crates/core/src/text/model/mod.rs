mod chat;
mod vetting;

use super::TextStage;
use super::terms::Term;
use crate::Result;
pub use chat::Chat;

const CLEANUP: &str = include_str!("cleanup.txt");

pub struct Polish {
    chat: Chat,
    system: String,
}

impl Polish {
    pub fn new(chat: Chat, terms: &[Term]) -> Polish {
        Polish {
            chat,
            system: system_prompt(terms),
        }
    }
}

impl TextStage for Polish {
    fn apply(&self, text: &str) -> Result<String> {
        if text.trim().is_empty() {
            return Ok(text.to_string());
        }
        let answer = self.chat.ask(&self.system, text)?;
        vetting::vet(text, &answer)
            .ok_or_else(|| "the language model rewrote too much, so the rule-cleaned text was pasted".into())
    }
}

fn system_prompt(terms: &[Term]) -> String {
    if terms.is_empty() {
        return CLEANUP.to_string();
    }
    let spellings: Vec<&str> = terms.iter().map(|term| term.written.as_str()).collect();
    format!(
        "{CLEANUP}\nVocabulary (spell these exactly): {}\n",
        spellings.join(", ")
    )
}
