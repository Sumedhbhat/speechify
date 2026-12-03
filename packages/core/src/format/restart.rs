use super::Edits;

const LONGEST: usize = 6;
const INSERTED: usize = 2;
const EXACT: usize = 3;
const JOINERS: &[&str] = &["and", "or", "but", "nor", "then", "than", "vs", "versus"];
const OTHERS: &[&str] = &["other", "another", "second", "next", "different", "wrong", "same"];
const VERBS: &[&str] = &[
    "is", "are", "was", "were", "am", "be", "been", "can", "could", "will", "would", "should", "shall", "must", "may",
    "might", "has", "have", "had", "do", "does", "did", "stays", "needs", "wants", "looks", "seems", "goes", "works",
    "got", "went", "came", "broke", "took", "left", "made", "said", "sent", "kept", "ran", "fell", "gave", "told",
    "found", "thought", "brought", "began", "won", "lost", "felt", "knew", "saw",
];
const DETERMINERS: &[&str] = &[
    "the", "a", "an", "my", "our", "your", "their", "his", "her", "its", "these", "those", "some", "any", "two",
    "three", "few", "many", "more", "new", "old",
];
const BARE: &[&str] = &[
    "cost", "need", "want", "seem", "look", "stay", "belong", "mean", "matter", "fill", "sell", "hurt",
];
const SUBJECTS: &[&str] = &["i", "we", "you", "he", "she", "they", "it"];
const STRONGER: &[&str] = &[
    "very",
    "so",
    "too",
    "much",
    "way",
    "super",
    "really",
    "just",
    "even",
    "still",
    "all",
    "actually",
    "quite",
    "pretty",
    "truly",
    "totally",
    "absolutely",
    "extremely",
    "incredibly",
    "seriously",
    "ever",
    "best",
    "favorite",
    "favourite",
    "beautiful",
    "amazing",
    "wonderful",
    "lovely",
    "dear",
    "sweet",
    "good",
    "whole",
    "entire",
    "only",
    "own",
    "real",
    "true",
    "honest",
    "dream",
];
const CLOSERS: &[&str] = &["into", "to", "by", "before", "after", "then", "please", "now"];
const UNFINISHED: &[&str] = &["the", "a", "an", "my", "our", "your", "to", "of", "with", "and"];

fn core(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

fn pauses(word: &str) -> bool {
    word.ends_with([',', '.', '!', '?', ';', ':'])
}

fn negates(word: &str) -> bool {
    let word = core(word).replace('’', "'");
    matches!(word.as_str(), "not" | "no" | "never" | "nor") || word.ends_with("n't")
}

fn restated(left: &[String], right: &[String]) -> Option<(usize, bool)> {
    let (first, last) = (core(&left[0]), core(&left[left.len() - 1]));
    if right.is_empty() || core(&right[0]) != first || left[..left.len() - 1].iter().any(|w| pauses(w)) {
        return None;
    }
    let exact = left.len() >= EXACT
        && right.len() > left.len()
        && left.iter().zip(right).all(|(a, b)| core(a) == core(b))
        && !pauses(&right[left.len() - 1]);
    if exact {
        return Some((left.len(), true));
    }
    let clause = left.iter().any(|word| {
        let plain = core(word).replace('’', "'");
        SUBJECTS.contains(&plain.as_str()) || VERBS.contains(&plain.as_str()) || plain.contains('\'')
    });
    if clause {
        return None;
    }
    let mut at = 1;
    let mut inserted = 0;
    for wanted in &left[1..] {
        let wanted = core(wanted);
        loop {
            let word = right.get(at)?;
            if pauses(word) && core(word) != wanted {
                return None;
            }
            at += 1;
            if core(word) == wanted {
                break;
            }
            let plain = core(word);
            if JOINERS.contains(&plain.as_str())
                || OTHERS.contains(&plain.as_str())
                || STRONGER.contains(&plain.as_str())
                || VERBS.contains(&plain.as_str())
                || negates(word)
                || word.ends_with(['\'', '’'])
                || word.contains("'s")
                || word.contains("’s")
            {
                return None;
            }
            inserted += 1;
            if inserted > INSERTED {
                return None;
            }
        }
    }
    (inserted > 0 && core(&right[at - 1]) == last && first != last).then_some((at, false))
}

fn restarts(words: &[String], at: usize) -> Option<usize> {
    if !words[at - 1].ends_with(',') {
        return None;
    }
    (2..=LONGEST.min(at)).find(|&len| {
        let start = at - len;
        let next = |said: usize, ahead: usize| words.get(at + said + ahead).map(|word| core(word));
        let continues =
            |said: usize| next(said, 0).is_some_and(|word| negates(&word) || VERBS.contains(&word.as_str()));
        let verbless = |from: usize| {
            for (i, word) in words.iter().enumerate().skip(from) {
                let plain = core(word);
                let counted = i > 0 && {
                    let before = core(&words[i - 1]);
                    DETERMINERS.contains(&before.as_str())
                        || !before.is_empty() && before.chars().all(|c| c.is_ascii_digit())
                };
                let plural = plain.ends_with('s') && !plain.ends_with("ss") && !counted;
                let acts = plain.len() > 4 && (plain.ends_with("ed") || plural);
                if negates(word) || VERBS.contains(&plain.as_str()) || BARE.contains(&plain.as_str()) || acts {
                    return false;
                }
                if word.ends_with(['.', '!', '?', ';', ':']) {
                    break;
                }
            }
            true
        };
        let closes = |said: usize| {
            words[at + said - 1].ends_with(['.', '!', '?'])
                || match next(said, 0) {
                    None => true,
                    Some(word) if word == "and" => next(said, 1).as_deref() == Some("then") && verbless(at + said),
                    Some(word) => CLOSERS.contains(&word.as_str()) && verbless(at + said),
                }
        };
        let describes = matches!(core(&words[start]).as_str(), "a" | "an" | "what")
            || start > 0 && {
                let before = core(&words[start - 1]).replace('’', "'");
                matches!(
                    before.as_str(),
                    "is" | "are" | "was" | "were" | "be" | "been" | "am" | "got"
                ) || (before.ends_with("'s") && before != "let's")
                    || before.ends_with("'m")
                    || before.ends_with("'re")
            };
        (start == 0 || !negates(&words[start - 1]))
            && restated(&words[start..at], &words[at..]).is_some_and(|(said, exact)| {
                if exact {
                    !continues(said) && UNFINISHED.contains(&core(&words[at + said - 1]).as_str())
                } else {
                    !describes && closes(said)
                }
            })
    })
}

pub fn apply(text: &str, edits: &mut Edits) -> String {
    let mut changed = false;
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let mut words: Vec<String> = line.split(' ').filter(|w| !w.is_empty()).map(str::to_string).collect();
            let mut at = 1;
            while at < words.len() {
                match restarts(&words, at) {
                    Some(len) => {
                        let start = at - len;
                        if words[start].starts_with(char::is_uppercase) {
                            words[at] = super::tidy::capitalize(&words[at]);
                        }
                        words.drain(start..at);
                        edits.backtracks += 1;
                        changed = true;
                        at = start.max(1);
                    }
                    None => at += 1,
                }
            }
            words.join(" ")
        })
        .collect();
    if changed {
        lines.join("\n")
    } else {
        text.to_string()
    }
}

#[cfg(test)]
#[path = "../../tests/unit/format/restart.rs"]
mod tests;
