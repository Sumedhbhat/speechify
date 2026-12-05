use crate::diff::normalize;
use regex::Regex;
use std::sync::LazyLock;

static THINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<think>.*?</think>").unwrap());
static PREAMBLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(sure|certainly|of course|absolutely|here(?:'s| is| are)|i'd be happy|i would be happy|i can help|i'm sorry|i am sorry|i cannot|i can't|as an ai|okay, here)\b").unwrap()
});

static LIST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)(?:^|:\s+)\s*(?:[-*•]|[0-9]+[.)])\s+").unwrap());

fn content_words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(normalize)
        .filter(|word| word.chars().count() > 2 && word.chars().all(char::is_alphabetic))
        .collect()
}

fn unwrap_answer(output: &str) -> String {
    let mut text = THINK.replace_all(output, "").trim().to_string();
    if text.starts_with("```") {
        text = match text.strip_prefix("```").unwrap().split_once('\n') {
            Some((_, body)) => body.trim_end().trim_end_matches("```").trim().to_string(),
            None => text.trim_matches('`').trim().to_string(),
        };
    }
    for label in ["RESULT:", "OUTPUT:", "<<<"] {
        if let Some(rest) = text.strip_prefix(label) {
            text = rest.trim().to_string();
        }
    }
    text = text.trim_end_matches(">>>").trim().to_string();
    let quoted = text.len() >= 2
        && ((text.starts_with('"') && text.ends_with('"')) || (text.starts_with('“') && text.ends_with('”')));
    if quoted && text.matches(['"', '“', '”']).count() == 2 {
        let mut chars = text.chars();
        chars.next();
        chars.next_back();
        text = chars.as_str().trim().to_string();
    }
    text
}

pub fn vet_cleanup(raw: &str, output: &str) -> Option<String> {
    vet_cleanup_after(raw, output, "")
}

/// Like `vet_cleanup`, for a block that `before` precedes: a block may
/// carry on a numbered list that `before` ends in.
pub fn vet_cleanup_after(raw: &str, output: &str, before: &str) -> Option<String> {
    let continues_list = before.lines().last().is_some_and(|line| LIST.is_match(line));
    let text = unwrap_answer(output);
    if text == "EMPTY" {
        let source = crate::format::remove_fillers(&crate::asr::strip_tags(raw), &mut crate::format::Edits::default());
        return (!source.chars().any(char::is_alphanumeric)).then(String::new);
    }
    if text.is_empty() {
        return None;
    }
    if PREAMBLE.is_match(&text) && !PREAMBLE.is_match(raw.trim()) {
        return None;
    }
    if LIST.is_match(&text) && !continues_list && !LIST.is_match(raw) && !crate::format::enumerated(raw) {
        return None;
    }
    let (heard, written) = (content_words(raw), content_words(&text));
    if text.split_whitespace().count() > raw.split_whitespace().count() * 3 / 2 + 8 {
        return None;
    }
    let kept = written.iter().filter(|word| heard.contains(word)).count();
    // An answer with no words at all ("2.") is not a cleanup of speech that had some.
    if (written.is_empty() && !heard.is_empty()) || (kept as f64) < written.len() as f64 * 0.5 {
        return None;
    }
    Some(text)
}

pub fn vet_command(output: &str) -> Option<String> {
    Some(unwrap_answer(output)).filter(|text| !text.is_empty())
}
