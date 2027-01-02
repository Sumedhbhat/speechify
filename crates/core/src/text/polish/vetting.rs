use crate::text::rules::FILLERS;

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
const NEGATIONS: [&str; 5] = ["not", "never", "nor", "without", "cannot"];
const CORRECTIONS: [&str; 8] = ["actually", "no", "sorry", "scratch", "mean", "make", "rather", "wait"];
const SPOKEN_LAYOUT: [&str; 14] = [
    "comma",
    "period",
    "full",
    "stop",
    "colon",
    "semicolon",
    "new",
    "line",
    "paragraph",
    "question",
    "mark",
    "exclamation",
    "dash",
    "hyphen",
];
const NUMBER_WORDS: [(&str, &str); 21] = [
    ("zero", "0"),
    ("one", "1"),
    ("two", "2"),
    ("three", "3"),
    ("four", "4"),
    ("five", "5"),
    ("six", "6"),
    ("seven", "7"),
    ("eight", "8"),
    ("nine", "9"),
    ("ten", "10"),
    ("eleven", "11"),
    ("twelve", "12"),
    ("fifteen", "15"),
    ("twenty", "20"),
    ("thirty", "30"),
    ("forty", "40"),
    ("fifty", "50"),
    ("hundred", "100"),
    ("thousand", "1000"),
    ("half", "0.5"),
];
const COUNTING: [&str; 9] = [
    "first", "second", "third", "fourth", "one", "two", "three", "four", "bullet",
];
const LABELS: [&str; 5] = [
    "cleaned text:",
    "cleaned up text:",
    "corrected text:",
    "output:",
    "result:",
];
const EMPTY: &str = "empty";
const KEPT: f64 = 0.5;
const KEPT_AFTER_A_CORRECTION: f64 = 0.25;
const ENOUGH_WORDS_TO_MEASURE: usize = 2;
const NEW_WORDS_ALLOWED: usize = 2;
const NEW_WORDS_SHARE: usize = 5;

pub fn vet(raw: &str, answer: &str, spellings: &[String]) -> Result<String, &'static str> {
    let text = unwrap(raw, answer);
    if text.trim_end_matches('.').to_lowercase() == EMPTY {
        return if only_fillers(raw, spellings) { Ok(String::new()) } else { Err("dropped everything") };
    }
    let checks: [(bool, &'static str); 9] = [
        (!text.chars().any(char::is_alphanumeric), "was empty"),
        (new_preamble(raw, &text), "talked back instead of cleaning up"),
        (invented_list(raw, &text), "made a list nobody spoke"),
        (
            grew(raw, &text) || brought_in_words(raw, &text),
            "added words that weren't said",
        ),
        (dropped_words(raw, &text), "left out too much of what was said"),
        (negations(raw) != negations(&text), "changed a \"not\""),
        (!numbers_kept(raw, &text), "changed a number"),
        (
            !no_new_names(raw, &text, spellings),
            "brought in a name that wasn't said",
        ),
        (
            answered_question(raw, &text),
            "answered the question instead of writing it",
        ),
    ];
    match checks.into_iter().find(|(failed, _)| *failed) {
        Some((_, reason)) => Err(reason),
        None => Ok(text),
    }
}

fn unwrap(raw: &str, answer: &str) -> String {
    let mut text = without_thinking(answer)
        .replace("<transcript>", "")
        .replace("</transcript>", "")
        .trim()
        .to_string();
    let said = raw.trim().to_lowercase();
    for label in LABELS {
        if text.to_lowercase().starts_with(label) && !said.starts_with(label) {
            text = text[label.len()..].trim().to_string();
        }
    }
    if let Some(fenced) = text.strip_prefix("```") {
        text = fenced
            .split_once('\n')
            .map_or(fenced, |(_, body)| body)
            .trim_end()
            .trim_end_matches("```")
            .trim()
            .to_string();
    }
    let quoted =
        |text: &str| (text.starts_with('"') && text.ends_with('"')) || (text.starts_with('“') && text.ends_with('”'));
    if quoted(&text) && !quoted(raw.trim()) && text.chars().count() >= 2 && text.matches(['"', '“', '”']).count() == 2
    {
        let mut chars = text.chars();
        chars.next();
        chars.next_back();
        text = chars.as_str().trim().to_string();
    }
    text
}

fn without_thinking(answer: &str) -> String {
    let answer = match (answer.find("<think>"), answer.find("</think>")) {
        (None, Some(end)) => &answer[end + "</think>".len()..],
        (Some(start), Some(end)) if end < start => &answer[end + "</think>".len()..],
        _ => answer,
    };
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

fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| {
            word.replace('’', "'")
                .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
                .to_lowercase()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

fn opens_with_preamble(text: &str) -> bool {
    let lower = text.to_lowercase().replace('’', "'");
    PREAMBLES.iter().any(|preamble| {
        lower
            .strip_prefix(preamble)
            .is_some_and(|after| after.chars().next().is_none_or(|c| !c.is_alphanumeric()))
    })
}

fn new_preamble(raw: &str, text: &str) -> bool {
    opens_with_preamble(text) && !opens_with_preamble(raw)
}

fn list_marker(line: &str) -> Option<usize> {
    let line = line.trim_start();
    if ["- ", "* ", "• "].iter().any(|mark| line.starts_with(mark)) {
        return Some(2);
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let numbered = digits > 0 && (line[digits..].starts_with(". ") || line[digits..].starts_with(") "));
    numbered.then_some(digits + 2)
}

fn has_list(text: &str) -> bool {
    text.lines().any(|line| list_marker(line).is_some())
}

fn invented_list(raw: &str, text: &str) -> bool {
    let counted = words(raw)
        .iter()
        .filter(|word| COUNTING.contains(&word.as_str()))
        .count()
        >= 2;
    has_list(text) && !has_list(raw) && !counted
}

fn grew(raw: &str, text: &str) -> bool {
    words(text).len() > words(raw).len() * 3 / 2 + 8
}

fn content(text: &str) -> Vec<String> {
    words(text)
        .into_iter()
        .filter(|word| {
            word.chars().count() > 2 && !FILLERS.contains(&word.as_str()) && !SPOKEN_LAYOUT.contains(&word.as_str())
        })
        .collect()
}

fn share(of: &[String], within: &[String]) -> f64 {
    if of.is_empty() {
        return 1.0;
    }
    of.iter().filter(|word| within.contains(word)).count() as f64 / of.len() as f64
}

fn corrects_itself(raw: &str) -> bool {
    words(raw).iter().any(|word| CORRECTIONS.contains(&word.as_str()))
}

fn dropped_words(raw: &str, text: &str) -> bool {
    let (heard, written) = (content(raw), content(text));
    let needed = if corrects_itself(raw) { KEPT_AFTER_A_CORRECTION } else { KEPT };
    heard.len() >= ENOUGH_WORDS_TO_MEASURE && share(&heard, &written) < needed
}

fn brought_in_words(raw: &str, text: &str) -> bool {
    let (heard, written) = (content(raw), content(text));
    let new = written.iter().filter(|word| !heard.contains(word)).count();
    new > NEW_WORDS_ALLOWED.max(written.len() / NEW_WORDS_SHARE)
}

fn answered_question(raw: &str, text: &str) -> bool {
    raw.trim_end().ends_with('?') && !text.trim_end().ends_with('?')
}

fn negations(text: &str) -> usize {
    words(text)
        .iter()
        .filter(|word| NEGATIONS.contains(&word.as_str()) || word.ends_with("n't"))
        .count()
}

fn numbers(text: &str, spelled_out: bool) -> Vec<String> {
    let unlisted: Vec<&str> = text
        .lines()
        .map(|line| list_marker(line).map_or(line, |at| &line.trim_start()[at..]))
        .collect();
    let mut found = Vec::new();
    for word in unlisted.join("\n").split_whitespace() {
        let lower = word.to_lowercase();
        let bare = lower.trim_matches(|c: char| !c.is_alphanumeric());
        if let Some((_, digits)) = NUMBER_WORDS.iter().find(|(name, _)| spelled_out && *name == bare) {
            found.push((*digits).to_string());
            continue;
        }
        let number: String = word
            .chars()
            .skip_while(|c| !c.is_ascii_digit() && *c != '-')
            .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
            .collect();
        let number = number.trim_end_matches(['.', ',']);
        if number.chars().any(|c| c.is_ascii_digit()) {
            found.push(number.replace(',', ""));
        }
    }
    found
}

fn numbers_kept(raw: &str, text: &str) -> bool {
    let heard = numbers(raw, true);
    let mut from = 0;
    numbers(text, false)
        .iter()
        .all(|number| match heard[from..].iter().position(|each| each == number) {
            Some(at) => {
                from += at + 1;
                true
            }
            None => false,
        })
}

fn no_new_names(raw: &str, text: &str, spellings: &[String]) -> bool {
    let heard = words(raw);
    let known: Vec<String> = spellings.iter().flat_map(|spelling| words(spelling)).collect();
    let mut sentence_start = true;
    let mut fine = true;
    for token in text.split_whitespace() {
        let capitalised = token.chars().any(char::is_uppercase);
        if capitalised && !sentence_start {
            fine &= words(token)
                .iter()
                .all(|word| heard.contains(word) || known.contains(word));
        }
        sentence_start = token.ends_with(['.', '!', '?', ':']) || token.ends_with('\n');
    }
    fine
}

fn only_fillers(raw: &str, spellings: &[String]) -> bool {
    let known: Vec<String> = spellings.iter().flat_map(|spelling| words(spelling)).collect();
    raw.split_whitespace().all(|token| {
        let bare = token.trim_matches(|c: char| !c.is_alphanumeric());
        bare.is_empty() || (FILLERS.contains(&bare.to_lowercase().as_str()) && !known.iter().any(|word| word == bare))
    })
}
