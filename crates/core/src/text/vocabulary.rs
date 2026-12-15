use super::TextStage;
use super::rules::words::{Word as Token, map_lines};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Word {
    pub written: String,
    pub heard: Vec<String>,
}

struct Phrase {
    words: Vec<String>,
    written: String,
}

pub struct Vocabulary {
    phrases: Vec<Phrase>,
}

impl Vocabulary {
    pub fn new(words: &[Word]) -> Vocabulary {
        let mut phrases: Vec<Phrase> = words
            .iter()
            .filter(|word| !word.written.trim().is_empty())
            .flat_map(|word| {
                let forms = std::iter::once(&word.written).chain(&word.heard);
                forms.map(|form| Phrase {
                    words: lowercase_words(form),
                    written: word.written.trim().to_string(),
                })
            })
            .filter(|phrase| !phrase.words.is_empty())
            .collect();
        phrases.sort_by_key(|phrase| std::cmp::Reverse(phrase.words.len()));
        Vocabulary { phrases }
    }

    fn replace_line(&self, tokens: &[&str]) -> Vec<String> {
        let mut kept = Vec::with_capacity(tokens.len());
        let mut at = 0;
        while at < tokens.len() {
            match self.phrases.iter().find(|phrase| matches_at(tokens, at, &phrase.words)) {
                Some(phrase) => {
                    let last = at + phrase.words.len() - 1;
                    let leading = Token::split(tokens[at]).leading;
                    let trailing = Token::split(tokens[last]).trailing;
                    kept.push(format!("{leading}{}{trailing}", phrase.written));
                    at = last + 1;
                }
                None => {
                    kept.push(tokens[at].to_string());
                    at += 1;
                }
            }
        }
        kept
    }
}

impl TextStage for Vocabulary {
    fn apply(&self, text: &str) -> String {
        map_lines(text, |tokens| self.replace_line(tokens))
    }
}

fn lowercase_words(form: &str) -> Vec<String> {
    form.split_whitespace()
        .map(|token| Token::split(token).core.to_lowercase())
        .filter(|core| !core.is_empty())
        .collect()
}

fn matches_at(tokens: &[&str], at: usize, words: &[String]) -> bool {
    let window = tokens.get(at..at + words.len());
    let inner_bare = |index: usize, token: &str| {
        let part = Token::split(token);
        let first = index == 0;
        let last = index + 1 == words.len();
        (first || part.leading.is_empty()) && (last || part.trailing.is_empty())
    };
    window.is_some_and(|window| {
        window
            .iter()
            .zip(words)
            .enumerate()
            .all(|(index, (token, word))| Token::split(token).core.to_lowercase() == *word && inner_bare(index, token))
    })
}
