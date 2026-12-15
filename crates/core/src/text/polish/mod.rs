mod vetting;

use super::TextStage;
use super::terms::Term;
use super::tokens::Token;
use crate::Result;

const CLEANUP: &str = include_str!("cleanup.txt");

pub trait Rewriter: Send {
    fn rewrite(&self, system: &str, user: &str) -> Result<String>;
}

pub struct Polish {
    rewriter: Box<dyn Rewriter>,
    system: String,
    spellings: Vec<String>,
}

impl Polish {
    pub fn new(rewriter: Box<dyn Rewriter>, terms: &[Term]) -> Polish {
        let spellings: Vec<String> = terms.iter().map(|term| term.written.clone()).collect();
        Polish {
            rewriter,
            system: system_prompt(&spellings),
            spellings,
        }
    }

    fn restore_spellings(&self, said: &str, answer: &str) -> String {
        let kept: Vec<&String> = self
            .spellings
            .iter()
            .filter(|spelling| {
                !spelling.contains(' ')
                    && said
                        .split_whitespace()
                        .any(|word| Token::split(word).core == spelling.as_str())
            })
            .collect();
        answer
            .split_inclusive(char::is_whitespace)
            .map(|piece| {
                let word = Token::split(piece.trim_end());
                match kept
                    .iter()
                    .find(|spelling| spelling.to_lowercase() == word.core.to_lowercase())
                {
                    Some(spelling) => piece.replacen(word.core, spelling, 1),
                    None => piece.to_string(),
                }
            })
            .collect()
    }
}

impl TextStage for Polish {
    fn apply(&self, text: &str) -> Result<String> {
        if text.trim().is_empty() {
            return Ok(text.to_string());
        }
        let answer = self
            .rewriter
            .rewrite(&self.system, &format!("<transcript>\n{text}\n</transcript>"))?;
        let vetted = vetting::vet(text, &answer, &self.spellings)
            .map_err(|reason| format!("the language model's answer {reason}, so the cleaned text was pasted"))?;
        Ok(self.restore_spellings(text, &vetted))
    }
}

fn system_prompt(spellings: &[String]) -> String {
    if spellings.is_empty() {
        return CLEANUP.to_string();
    }
    format!(
        "{CLEANUP}\nVocabulary (spell these exactly): {}\n",
        spellings.join(", ")
    )
}
