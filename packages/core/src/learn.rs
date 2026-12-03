//! Finds corrections worth remembering in the difference between what was
//! written and what it should have been.

use crate::asr::Heard;
use crate::diff::{align, normalize, words, Op};
use crate::format::Replacement;

/// Below this the recogniser was close to guessing between words, as in
/// a 50/50 call. Confidence is the lowest token probability in a word.
pub const UNSURE: f32 = 0.6;

/// Everyday words are never dictionary material on their own; swapping one
/// for another is a rewording, not a recognition error.
const COMMON: &str = " a about after again all also am an and any are as at back be because been before being but by can come could day did do does done down each even first for from get go going good had has have he her here him his how i if in into is it its just know like look made make many me more most much my new no not now of on one only or other our out over people said same see she should so some take than that the their them then there these they thing think this those time to too two up us use very want was way we well were what when where which who why will with work would year yes you your shall may might must okay ok hi hello thanks thank please sorry today tomorrow yesterday ";

fn common(word: &str) -> bool {
    COMMON.contains(&format!(" {} ", normalize(word)))
}

/// Paths, links, numbers and code are not vocabulary.
fn learnable(word: &str) -> bool {
    let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
    !bare.is_empty()
        && bare.chars().count() <= 40
        && !bare.chars().any(|c| c.is_ascii_digit())
        // "two" to "three" is a change of fact, never a spelling fix.
        && !crate::format::is_number_word(&bare.to_lowercase())
        && !word.contains(['/', '\\', '@', '_', '=', '(', '{', '<'])
        && !word.contains("://")
        && !word.contains("::")
}

fn strip(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphanumeric() && c != '+' && c != '#')
}

/// Corrections found by comparing `before` with the corrected `after`.
/// Only small swaps count: a rewritten sentence teaches nothing about spelling.
pub fn corrections(before: &str, after: &str) -> Vec<Replacement> {
    let ops = align(before, after);
    let total = words(before).len().max(1);
    let changed: usize = ops
        .iter()
        .map(|op| if let Op::Change(left, _) = op { left.len().max(1) } else { 0 })
        .sum();
    if changed * 2 > total && total > 3 {
        return vec![];
    }
    let mut found: Vec<Replacement> = Vec::new();
    for op in &ops {
        let Op::Change(left, right) = op else {
            continue;
        };
        if left.is_empty() || right.is_empty() || left.len() > 3 || right.len() > 3 {
            continue;
        }
        if !left.iter().chain(right.iter()).all(|word| learnable(word)) {
            continue;
        }
        // Replacing one common word with another is editing, not correcting.
        if right.iter().all(|word| common(word)) {
            continue;
        }
        let from = left
            .iter()
            .map(|word| strip(word))
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let to = right.iter().map(|word| strip(word)).collect::<Vec<_>>().join(" ");
        if from == to.to_lowercase() || found.iter().any(|known| known.from == from) {
            continue;
        }
        found.push(Replacement { from, to });
    }
    // Capitalisation fixes ("github" → "GitHub") align as equal words.
    for op in &ops {
        let Op::Same(left, right) = op else { continue };
        let (left, right) = (strip(left), strip(right));
        let cased = right.chars().skip(1).any(char::is_uppercase);
        if left != right && cased && learnable(right) && !found.iter().any(|known| known.from == left.to_lowercase()) {
            found.push(Replacement {
                from: left.to_lowercase(),
                to: right.to_string(),
            });
        }
    }
    found
}

/// Names and terms in a text that a recogniser is likely to get wrong:
/// mixed-case or capitalised mid-sentence words that are not everyday English.
pub fn notable_terms(text: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    let mut sentence_start = true;
    for word in text.split_whitespace() {
        let bare = strip(word);
        let capital = bare.chars().next().is_some_and(char::is_uppercase);
        let mixed = bare.chars().skip(1).any(char::is_uppercase);
        if learnable(word)
            && !common(bare)
            && bare.chars().count() > 2
            && (mixed || (capital && !sentence_start))
            && !terms.iter().any(|t| t == bare)
        {
            terms.push(bare.to_string());
        }
        sentence_start = word.ends_with(['.', '!', '?', ':']);
    }
    terms
}

/// A rough sound of a word: letters grouped by how they are spoken, vowels
/// merged, silent letters dropped, repeats collapsed. "Sumedh Bhat" and
/// "sumit bat" share one sound; "open" and "close" do not.
fn sound(text: &str) -> Vec<char> {
    let letters: Vec<char> = text.to_lowercase().chars().filter(char::is_ascii_alphabetic).collect();
    let mut key: Vec<char> = Vec::new();
    for (index, letter) in letters.iter().enumerate() {
        let next = letters.get(index + 1).copied().unwrap_or(' ');
        let class = match letter {
            'a' | 'e' | 'i' | 'o' | 'u' | 'y' => 'V',
            'b' | 'p' => 'B',
            'f' | 'v' => 'F',
            'd' | 't' => 'T',
            'l' => 'L',
            'm' | 'n' => 'M',
            'r' => 'R',
            'c' if matches!(next, 'e' | 'i' | 'y') => 'S',
            'c' | 'k' | 'q' | 'g' => 'K',
            's' | 'z' | 'x' => 'S',
            'j' => 'J',
            // h and w: silent, or part of a vowel, in most words and names.
            _ => continue,
        };
        if key.last() != Some(&class) {
            key.push(class);
        }
    }
    key
}

/// Levenshtein distance between two sequences.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, left) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, right) in b.iter().enumerate() {
            let previous = row[j + 1];
            row[j + 1] = (diagonal + usize::from(left != right))
                .min(row[j] + 1)
                .min(previous + 1);
            diagonal = previous;
        }
    }
    row[b.len()]
}

/// Whether `to` sounds like `from`: a fix of what the recogniser heard,
/// rather than a change of what the user meant.
pub fn sounds_alike(from: &str, to: &str) -> bool {
    let (a, b) = (sound(from), sound(to));
    !a.is_empty() && distance(&a, &b) * 5 <= a.len().max(b.len()) * 2
}

/// How sure the recogniser was of `phrase`. Each word counts at its most
/// confident occurrence, so an unsure "sumit" elsewhere in the dictation
/// cannot make a confident one look unsure. `None` when the recogniser did
/// not say, or a word of the phrase is missing.
pub fn certainty(phrase: &str, heard: &[Heard]) -> Option<f32> {
    let each = words(phrase).into_iter().map(normalize).map(|wanted| {
        heard
            .iter()
            .filter(|h| normalize(&h.word) == wanted)
            .map(|h| h.p)
            .reduce(f32::max)
    });
    each.collect::<Option<Vec<f32>>>()?.into_iter().reduce(f32::min)
}

/// Words that state a fact. Changing one changes what is true, so it is
/// never a spelling fix, however alike the two sound ("Tuesday", "Thursday").
const FACTS: &str = " monday tuesday wednesday thursday friday saturday sunday today tomorrow yesterday tonight january february march april may june july august september october november december morning evening afternoon night am pm yes no not never always before after above below more less ";

fn states_a_fact(phrase: &str) -> bool {
    words(phrase)
        .into_iter()
        .map(normalize)
        .any(|word| FACTS.contains(&format!(" {word} ")) || crate::format::is_number_word(&word))
}

/// Plain letters only: the sound comparison can judge it.
fn comparable(phrase: &str) -> bool {
    phrase
        .chars()
        .all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '\'' || c == '-')
}

/// Whether `to` reads as a name or term rather than an ordinary word:
/// mixed case ("GitHub"), a capitalised word after the first ("Sumedh Bhat"),
/// or a capital on a word that `written` has somewhere other than the start
/// of a sentence ("sumit" or "Kerr" to "Kher", but not "Increase" to
/// "Decrease" when it opens the sentence).
fn name_like(from: &str, to: &str, written: &str) -> bool {
    let capital = |word: &str| word.chars().next().is_some_and(char::is_uppercase);
    let parts = words(to);
    let mixed = parts.iter().any(|word| word.chars().skip(1).any(char::is_uppercase));
    let later = parts.iter().skip(1).any(|word| capital(word));
    let first = from.split_whitespace().next().unwrap_or_default();
    let said = words(written);
    let mid_sentence = (1..said.len()).any(|i| normalize(said[i]) == first && !said[i - 1].ends_with(['.', '!', '?']));
    mixed || later || (parts.first().is_some_and(|word| capital(word)) && mid_sentence)
}

/// How much a correction proves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    /// A name or term that sounds like what was heard, and the recogniser
    /// was unsure of it: learn it now.
    Strong,
    /// A name or term that sounds alike, but the recogniser was sure or did
    /// not say: learn it once the same correction comes up again.
    Repeat,
    /// Possibly a recognition fix, but between ordinary words, or in a form
    /// the sound comparison cannot judge (another script, symbols such as
    /// "C++"): offer it as a suggestion the user accepts in the Dictionary.
    Ask,
    /// A change of meaning or of a fact: never learn it.
    None,
}

/// Judges a correction of `written` (the text the user corrected), using the
/// recogniser's per-word confidence `heard` for that dictation (maybe empty).
pub fn evidence(correction: &Replacement, written: &str, heard: &[Heard]) -> Evidence {
    let (from, to) = (&correction.from, &correction.to);
    if states_a_fact(from) || states_a_fact(to) {
        return Evidence::None;
    }
    if !comparable(from) || !comparable(to) {
        return Evidence::Ask;
    }
    if !sounds_alike(from, to) {
        return Evidence::None;
    }
    if !name_like(from, to, written) {
        return Evidence::Ask;
    }
    match certainty(from, heard) {
        Some(p) if p < UNSURE => Evidence::Strong,
        _ => Evidence::Repeat,
    }
}

/// A single recognition mismatch needs independent spelling evidence as well
/// as a small edit distance. Title case alone is not proof of a correction.
/// Ordinary lower-case words never qualify for automatic one-shot replacement.
pub fn corroborated(correction: &Replacement, before: &str, vocabulary: &[String]) -> bool {
    let source = notable_terms(before)
        .iter()
        .any(|term| normalize(term) == correction.from);
    let target = vocabulary.iter().any(|term| term == &correction.to);
    let a: Vec<char> = correction.from.chars().collect();
    let b: Vec<char> = correction.to.to_lowercase().chars().collect();
    if !source
        || !target
        || !correction.to.chars().any(char::is_uppercase)
        || a.len() < 4
        || common(&correction.from)
        || common(&correction.to)
    {
        return false;
    }
    distance(&a, &b) <= a.len().max(b.len()).div_ceil(3)
}

#[cfg(test)]
#[path = "../tests/unit/learn.rs"]
mod tests;
