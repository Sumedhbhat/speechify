use super::tokens::Kept;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Term {
    pub written: String,
    pub heard: Vec<String>,
}

pub fn resolve(terms: Vec<Term>) -> Vec<Term> {
    let mut kept: Vec<Term> = Vec::with_capacity(terms.len());
    for term in terms {
        let written = term.written.trim().to_string();
        if written.is_empty() {
            continue;
        }
        let earlier = kept.iter().position(|each| same(&each.written, &written));
        let mut heard = earlier.map(|at| kept.remove(at).heard).unwrap_or_default();
        heard.extend(term.heard.iter().map(|form| form.trim().to_string()));
        let heard = distinct_forms(&written, heard);
        let claimed = |form: &str| same(form, &written) || heard.iter().any(|each| same(each, form));
        kept.retain(|each| !claimed(&each.written));
        for each in &mut kept {
            each.heard.retain(|form| !claimed(form));
        }
        kept.push(Term { written, heard });
    }
    kept
}

fn distinct_forms(written: &str, heard: Vec<String>) -> Vec<String> {
    let mut forms: Vec<String> = Vec::with_capacity(heard.len());
    for form in heard {
        let new = !form.is_empty() && normal(&form) != normal(written) && !forms.iter().any(|kept| same(kept, &form));
        if new {
            forms.push(form);
        }
    }
    forms
}

fn same(first: &str, second: &str) -> bool {
    normal(first).to_lowercase() == normal(second).to_lowercase()
}

fn normal(text: &str) -> String {
    text.nfc()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn spellings(terms: &[Term]) -> Kept {
    terms.iter().map(|term| normal(&term.written)).collect()
}
