const PREAMBLES: [&str; 14] = [
    "sure",
    "certainly",
    "of course",
    "absolutely",
    "here's",
    "here is",
    "here are",
    "i'd be happy",
    "i can help",
    "i'm sorry",
    "i cannot",
    "i can't",
    "as an ai",
    "okay, here",
];
const EMPTY: &str = "EMPTY";
const SHARED_WORDS: f64 = 0.5;

pub fn vet(raw: &str, answer: &str) -> Option<String> {
    let text = unwrap(answer);
    if text == EMPTY {
        return (!raw.chars().any(char::is_alphanumeric) || only_fillers(raw)).then(String::new);
    }
    let invented_list = has_list(&text) && !has_list(raw);
    let grew = text.split_whitespace().count() > raw.split_whitespace().count() * 3 / 2 + 8;
    let usable = !text.is_empty() && !opens_with_preamble(&text) && !invented_list && !grew && keeps_words(raw, &text);
    usable.then_some(text)
}

fn unwrap(answer: &str) -> String {
    let mut text = without_thinking(answer).trim().to_string();
    if let Some(fenced) = text.strip_prefix("```") {
        text = fenced
            .split_once('\n')
            .map_or(fenced, |(_, body)| body)
            .trim_end()
            .trim_end_matches("```")
            .trim()
            .to_string();
    }
    let quoted = (text.starts_with('"') && text.ends_with('"')) || (text.starts_with('“') && text.ends_with('”'));
    if quoted && text.chars().count() >= 2 && text.matches(['"', '“', '”']).count() == 2 {
        let mut chars = text.chars();
        chars.next();
        chars.next_back();
        text = chars.as_str().trim().to_string();
    }
    text
}

fn without_thinking(answer: &str) -> String {
    let mut kept = String::with_capacity(answer.len());
    let mut rest = answer;
    while let Some(start) = rest.find("<think>") {
        kept.push_str(&rest[..start]);
        rest = rest[start..]
            .find("</think>")
            .map_or("", |end| &rest[start + end + "</think>".len()..]);
    }
    kept.push_str(rest);
    kept
}

fn opens_with_preamble(text: &str) -> bool {
    let lower = text.to_lowercase();
    PREAMBLES.iter().any(|preamble| {
        lower
            .strip_prefix(preamble)
            .is_some_and(|after| after.chars().next().is_none_or(|c| !c.is_alphanumeric()))
    })
}

fn has_list(text: &str) -> bool {
    text.lines().map(str::trim_start).any(|line| {
        let bullet = ["- ", "* ", "• "].iter().any(|mark| line.starts_with(mark));
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        let numbered = digits > 0 && (line[digits..].starts_with(". ") || line[digits..].starts_with(") "));
        bullet || numbered
    })
}

fn content_words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .filter(|word| word.chars().count() > 2 && word.chars().all(char::is_alphabetic))
        .collect()
}

fn keeps_words(raw: &str, text: &str) -> bool {
    let (heard, written) = (content_words(raw), content_words(text));
    if written.is_empty() {
        return heard.is_empty();
    }
    let shared = written.iter().filter(|word| heard.contains(word)).count();
    shared as f64 >= written.len() as f64 * SHARED_WORDS
}

fn only_fillers(raw: &str) -> bool {
    raw.split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .all(|word| word.is_empty() || ["um", "umm", "uh", "uhh", "uhm", "erm", "hmm", "mm"].contains(&word.as_str()))
}
