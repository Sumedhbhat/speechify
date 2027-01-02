mod vetting;

use super::TextStage;
use super::terms::Term;
use super::tokens::Token;
use crate::Result;

const CLEANUP: &str = include_str!("cleanup.txt");
pub const POLISH: &str = "polish";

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
        let mut text = answer.to_string();
        for spelling in self.spellings.iter().filter(|spelling| !spelling.contains(' ')) {
            let core = Token::split(spelling).core.to_lowercase();
            let spoken = cores_matching(said, &core);
            if spoken.is_empty() || cores_matching(&text, &core).len() != spoken.len() {
                continue;
            }
            let mut spoken = spoken.into_iter();
            text = text
                .split_inclusive(char::is_whitespace)
                .map(|piece| {
                    let word = Token::split(piece.trim_end());
                    match (word.core.to_lowercase() == core).then(|| spoken.next()).flatten() {
                        Some(original) => piece.replacen(word.core, &original, 1),
                        None => piece.to_string(),
                    }
                })
                .collect();
        }
        text
    }
}

impl TextStage for Polish {
    fn name(&self) -> &'static str {
        POLISH
    }

    fn apply(&self, text: &str) -> Result<String> {
        if text.trim().is_empty() {
            return Ok(text.to_string());
        }
        let answer = self
            .rewriter
            .rewrite(&self.system, &format!("<transcript>\n{text}\n</transcript>"))?;
        let vetted = vetting::vet(text, &answer, &self.spellings)
            .map_err(|reason| format!("the language model's answer {reason}"))?;
        Ok(self.restore_spellings(text, &vetted))
    }
}

fn cores_matching(text: &str, core: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| Token::split(word).core.to_string())
        .filter(|each| !each.is_empty() && each.to_lowercase() == core)
        .collect()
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
