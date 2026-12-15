use super::TextStage;
use super::terms::Term;
use super::tokens::{LINE_BREAKS, Token};
use std::cmp::Reverse;
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

const POSSESSIVES: [&str; 2] = ["'s", "’s"];

#[derive(PartialEq, Eq)]
struct Part {
    lead: String,
    core: String,
    trail: String,
}

struct Phrase {
    parts: Vec<Part>,
    written: String,
    heard: bool,
}

struct Spoken<'a> {
    start: usize,
    end: usize,
    token: Token<'a>,
    core: String,
    broken_before: bool,
}

pub struct Vocabulary {
    by_first_word: HashMap<String, Vec<Phrase>>,
}

impl Vocabulary {
    pub fn new(terms: &[Term]) -> Vocabulary {
        let mut phrases: Vec<Phrase> = Vec::new();
        for term in terms.iter().rev().filter(|term| !term.written.trim().is_empty()) {
            for (form, heard) in forms_of(term) {
                let parts: Vec<Part> = form.split_whitespace().map(Part::of).collect();
                if !parts.is_empty() && !phrases.iter().any(|known| known.parts == parts) {
                    phrases.push(Phrase {
                        parts,
                        written: term.written.trim().to_string(),
                        heard,
                    });
                }
            }
        }
        phrases.sort_by_key(|phrase| Reverse(phrase.parts.len()));
        let mut by_first_word: HashMap<String, Vec<Phrase>> = HashMap::new();
        for phrase in phrases {
            by_first_word
                .entry(phrase.parts[0].core.clone())
                .or_default()
                .push(phrase);
        }
        Vocabulary { by_first_word }
    }

    fn replacement_at(&self, said: &[Spoken<'_>]) -> Option<(usize, String)> {
        let first = said.first()?;
        let base = POSSESSIVES.iter().find_map(|suffix| first.core.strip_suffix(suffix));
        let keys = std::iter::once(first.core.as_str()).chain(base);
        keys.filter_map(|key| self.by_first_word.get(key))
            .flatten()
            .filter_map(|phrase| phrase.replacing(said).map(|text| (phrase.parts.len(), text)))
            .min_by_key(|(length, _)| Reverse(*length))
    }
}

impl TextStage for Vocabulary {
    fn apply(&self, text: &str) -> String {
        let said = spoken(text);
        let mut written = String::with_capacity(text.len());
        let (mut copied, mut at) = (0, 0);
        while at < said.len() {
            match self.replacement_at(&said[at..]) {
                Some((length, replacement)) => {
                    written.push_str(&text[copied..said[at].start]);
                    written.push_str(&replacement);
                    copied = said[at + length - 1].end;
                    at += length;
                }
                None => at += 1,
            }
        }
        written.push_str(&text[copied..]);
        written
    }
}

impl Part {
    fn of(word: &str) -> Part {
        let token = Token::split(word);
        Part {
            lead: token.leading.to_string(),
            core: comparable(token.core),
            trail: token.trailing.to_string(),
        }
    }
}

impl Phrase {
    fn replacing(&self, said: &[Spoken<'_>]) -> Option<String> {
        let said = said.get(..self.parts.len())?;
        let last = self.parts.len() - 1;
        let mut possessive = "";
        for (index, (part, word)) in self.parts.iter().zip(said).enumerate() {
            if index > 0 && word.broken_before {
                return None;
            }
            possessive = word.fits(part, index == 0, index == last && self.heard, index == last)?;
        }
        let (opening, closing) = (&said[0].token, &said[last].token);
        let lead = opening
            .leading
            .strip_suffix(&self.parts[0].lead)
            .unwrap_or(opening.leading);
        let trail = closing
            .trailing
            .strip_prefix(&self.parts[last].trail)
            .unwrap_or(closing.trailing);
        Some(format!("{lead}{}{possessive}{trail}", self.written))
    }
}

impl Spoken<'_> {
    fn fits(&self, part: &Part, first: bool, may_own: bool, last: bool) -> Option<&'static str> {
        let possessive = if self.core == part.core {
            ""
        } else if may_own {
            POSSESSIVES
                .into_iter()
                .find(|suffix| self.core.strip_suffix(suffix) == Some(part.core.as_str()))?
        } else {
            return None;
        };
        let leading_fits =
            if first { self.token.leading.ends_with(&part.lead) } else { self.token.leading == part.lead };
        let trailing_fits =
            if last { self.token.trailing.starts_with(&part.trail) } else { self.token.trailing == part.trail };
        (leading_fits && trailing_fits).then_some(possessive)
    }
}

fn forms_of(term: &Term) -> impl Iterator<Item = (&String, bool)> {
    let itself = spelled_unusually(&term.written).then_some((&term.written, false));
    itself.into_iter().chain(term.heard.iter().map(|form| (form, true)))
}

fn spelled_unusually(written: &str) -> bool {
    let written: String = written.trim().nfc().collect();
    let mixed_case = written.chars().skip(1).any(char::is_uppercase) && written.chars().any(char::is_lowercase);
    written.split_whitespace().count() > 1 || mixed_case || written.chars().any(|c| !c.is_alphabetic())
}

fn comparable(core: &str) -> String {
    core.nfc().collect::<String>().to_lowercase()
}

fn spoken(text: &str) -> Vec<Spoken<'_>> {
    let mut previous_end = 0;
    text.split_whitespace()
        .map(|word| {
            let start = word.as_ptr().addr() - text.as_ptr().addr();
            let broken_before = text[previous_end..start].contains(LINE_BREAKS);
            previous_end = start + word.len();
            let token = Token::split(word);
            Spoken {
                start,
                end: previous_end,
                core: comparable(token.core),
                token,
                broken_before,
            }
        })
        .collect()
}
