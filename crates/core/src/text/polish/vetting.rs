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
const FILLERS: [&str; 7] = ["um", "umm", "uh", "uhh", "uhm", "erm", "hmm"];
const NEGATIONS: [&str; 16] = [
    "not",
    "no",
    "never",
    "nor",
    "without",
    "don't",
    "doesn't",
    "didn't",
    "can't",
    "cannot",
    "won't",
    "isn't",
    "aren't",
    "wasn't",
    "weren't",
    "shouldn't",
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
const ENOUGH_WORDS_TO_MEASURE: usize = 4;
const NEW_WORDS_ALLOWED: usize = 2;
const NEW_WORDS_SHARE: usize = 5;

pub fn vet(raw: &str, answer: &str, spellings: &[String]) -> Result<String, &'static str> {
    let text = unwrap(answer);
    if text.trim_end_matches('.').to_lowercase() == EMPTY {
        return if only_fillers(raw, spellings) { Ok(String::new()) } else { Err("dropped everything") };
    }
    let checks: [(bool, &'static str); 9] = [
        (text.is_empty(), "was empty"),
        (new_preamble(raw, &text), "talked back instead of cleaning up"),
        (invented_list(raw, &text), "made a list nobody spoke"),
        (
            grew(raw, &text) || brought_in_words(raw, &text),
            "added words that weren't said",
        ),
        (dropped_words(raw, &text), "left out too much of what was said"),
        (!same_negations(raw, &text), "changed a \"not\""),
        (!no_new_numbers(raw, &text), "changed a number"),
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

fn unwrap(answer: &str) -> String {
    let mut text = without_thinking(answer)
        .replace("<transcript>", "")
        .replace("</transcript>", "")
        .trim()
        .to_string();
    for label in LABELS {
        if text.to_lowercase().starts_with(label) {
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

fn has_list(text: &str) -> bool {
    text.lines().map(str::trim_start).any(|line| {
        let bullet = ["- ", "* ", "• "].iter().any(|mark| line.starts_with(mark));
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        let numbered = digits > 0 && (line[digits..].starts_with(". ") || line[digits..].starts_with(") "));
        bullet || numbered
    })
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
        .filter(|word| word.chars().count() > 2 && !FILLERS.contains(&word.as_str()))
        .collect()
}

fn share(of: &[String], within: &[String]) -> f64 {
    if of.is_empty() {
        return 1.0;
    }
    of.iter().filter(|word| within.contains(word)).count() as f64 / of.len() as f64
}

fn dropped_words(raw: &str, text: &str) -> bool {
    let (heard, written) = (content(raw), content(text));
    heard.len() >= ENOUGH_WORDS_TO_MEASURE && share(&heard, &written) < KEPT
}

fn brought_in_words(raw: &str, text: &str) -> bool {
    let (heard, written) = (content(raw), content(text));
    let new = written.iter().filter(|word| !heard.contains(word)).count();
    new > NEW_WORDS_ALLOWED.max(written.len() / NEW_WORDS_SHARE)
}

fn answered_question(raw: &str, text: &str) -> bool {
    raw.trim_end().ends_with('?') && !text.contains('?')
}

fn count_of(text: &str, list: &[&str]) -> usize {
    words(text).iter().filter(|word| list.contains(&word.as_str())).count()
}

fn same_negations(raw: &str, text: &str) -> bool {
    count_of(raw, &NEGATIONS) == count_of(text, &NEGATIONS)
}

fn without_list_marker(line: &str) -> &str {
    let line = line.trim_start();
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let marked = digits > 0 && (line[digits..].starts_with(". ") || line[digits..].starts_with(") "));
    if marked { &line[digits + 2..] } else { line }
}

fn numbers(text: &str) -> Vec<String> {
    text.lines()
        .map(without_list_marker)
        .collect::<Vec<_>>()
        .join("\n")
        .split(|c: char| !c.is_ascii_digit())
        .filter(|digits| !digits.is_empty())
        .map(str::to_string)
        .collect()
}

fn no_new_numbers(raw: &str, text: &str) -> bool {
    let heard = numbers(raw);
    numbers(text).iter().all(|number| heard.contains(number))
}

fn no_new_names(raw: &str, text: &str, spellings: &[String]) -> bool {
    let heard = words(raw);
    let known: Vec<String> = spellings.iter().flat_map(|spelling| words(spelling)).collect();
    text.split_whitespace()
        .filter(|word| word.chars().any(char::is_uppercase))
        .flat_map(words)
        .all(|word| heard.contains(&word) || known.contains(&word))
}

fn only_fillers(raw: &str, spellings: &[String]) -> bool {
    let known: Vec<String> = spellings.iter().flat_map(|spelling| words(spelling)).collect();
    raw.split_whitespace().all(|token| {
        let bare = token.trim_matches(|c: char| !c.is_alphanumeric());
        bare.is_empty() || (FILLERS.contains(&bare.to_lowercase().as_str()) && !known.iter().any(|word| word == bare))
    })
}
