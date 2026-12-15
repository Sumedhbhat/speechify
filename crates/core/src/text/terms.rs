use super::tokens::Kept;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use ts_rs::TS;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Term {
    pub written: String,
    pub heard: Vec<String>,
}

pub fn resolve(terms: &[Term]) -> Vec<Term> {
    let mut resolved = Resolved::default();
    for term in terms {
        resolved.add(term);
    }
    resolved.slots.into_iter().flatten().collect()
}

#[derive(Default)]
struct Resolved {
    slots: Vec<Option<Term>>,
    by_key: HashMap<String, usize>,
    owners: HashMap<String, usize>,
}

impl Resolved {
    fn add(&mut self, term: &Term) {
        let written = normal(&term.written);
        if written.is_empty() {
            return;
        }
        let key = key_of(&written);
        let mut heard = self.release(&key).map(|earlier| earlier.heard).unwrap_or_default();
        self.take_from_owner(&key);
        heard.extend(term.heard.iter().map(|form| normal(form)));
        let heard = distinct_forms(&written, heard);
        let slot = self.slots.len();
        for form in &heard {
            let form_key = key_of(form);
            self.release(&form_key);
            self.take_from_owner(&form_key);
            self.owners.insert(form_key, slot);
        }
        self.by_key.insert(key, slot);
        self.slots.push(Some(Term { written, heard }));
    }

    fn release(&mut self, key: &str) -> Option<Term> {
        let slot = self.by_key.remove(key)?;
        let term = self.slots[slot].take()?;
        for form in &term.heard {
            self.owners.remove(&key_of(form));
        }
        Some(term)
    }

    fn take_from_owner(&mut self, form_key: &str) {
        let Some(slot) = self.owners.remove(form_key) else { return };
        if let Some(owner) = self.slots[slot].as_mut() {
            owner.heard.retain(|form| key_of(form) != form_key);
        }
    }
}

fn distinct_forms(written: &str, heard: Vec<String>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    heard
        .into_iter()
        .filter(|form| !form.is_empty() && form != written && seen.insert(key_of(form)))
        .collect()
}

fn key_of(text: &str) -> String {
    normal(text).to_lowercase()
}

fn normal(text: &str) -> String {
    text.nfc()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn spellings(terms: &[Term]) -> Kept {
    terms
        .iter()
        .flat_map(|term| {
            let written = normal(&term.written);
            let words: Vec<String> = written.split(' ').map(str::to_string).collect();
            std::iter::once(written).chain(words)
        })
        .collect()
}
