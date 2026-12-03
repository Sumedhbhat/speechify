pub fn normalize(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

pub fn words(text: &str) -> Vec<&str> {
    text.split_whitespace()
        .filter(|word| !normalize(word).is_empty())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlignmentOperation<'a> {
    Same(&'a str, &'a str),
    Change(Vec<&'a str>, Vec<&'a str>),
}

pub fn align<'a>(before: &'a str, after: &'a str) -> Vec<AlignmentOperation<'a>> {
    let (before_words, after_words) = (words(before), words(after));
    let (normalized_before, normalized_after): (Vec<String>, Vec<String>) = (
        before_words.iter().map(|w| normalize(w)).collect(),
        after_words.iter().map(|w| normalize(w)).collect(),
    );
    let width = after_words.len() + 1;
    let mut cost = vec![0u32; (before_words.len() + 1) * width];
    for i in 0..=before_words.len() {
        for j in 0..=after_words.len() {
            cost[i * width + j] = if i == 0 {
                j as u32
            } else if j == 0 {
                i as u32
            } else {
                let change =
                    cost[(i - 1) * width + j - 1] + u32::from(normalized_before[i - 1] != normalized_after[j - 1]);
                change
                    .min(cost[(i - 1) * width + j] + 1)
                    .min(cost[i * width + j - 1] + 1)
            };
        }
    }
    let mut operations: Vec<AlignmentOperation> = Vec::new();
    let push_change = |operations: &mut Vec<AlignmentOperation<'a>>, from: Option<&'a str>, to: Option<&'a str>| {
        if !matches!(operations.last(), Some(AlignmentOperation::Change(..))) {
            operations.push(AlignmentOperation::Change(vec![], vec![]));
        }
        if let Some(AlignmentOperation::Change(left, right)) = operations.last_mut() {
            left.extend(from);
            right.extend(to);
        }
    };
    let (mut i, mut j) = (before_words.len(), after_words.len());
    while i > 0 || j > 0 {
        let current_cost = cost[i * width + j];
        if i > 0
            && j > 0
            && normalized_before[i - 1] == normalized_after[j - 1]
            && current_cost == cost[(i - 1) * width + j - 1]
        {
            operations.push(AlignmentOperation::Same(before_words[i - 1], after_words[j - 1]));
            (i, j) = (i - 1, j - 1);
        } else if i > 0 && j > 0 && current_cost == cost[(i - 1) * width + j - 1] + 1 {
            push_change(&mut operations, Some(before_words[i - 1]), Some(after_words[j - 1]));
            (i, j) = (i - 1, j - 1);
        } else if i > 0 && current_cost == cost[(i - 1) * width + j] + 1 {
            push_change(&mut operations, Some(before_words[i - 1]), None);
            i -= 1;
        } else {
            push_change(&mut operations, None, Some(after_words[j - 1]));
            j -= 1;
        }
    }
    operations.reverse();
    for operation in &mut operations {
        if let AlignmentOperation::Change(left, right) = operation {
            left.reverse();
            right.reverse();
        }
    }
    operations
}

/// Word error rate of `hypothesis` against `reference`, from 0 upward.
pub fn word_error_rate(reference: &str, hypothesis: &str) -> f64 {
    let total = words(reference).len();
    let errors: usize = align(reference, hypothesis)
        .iter()
        .map(|operation| match operation {
            AlignmentOperation::Same(..) => 0,
            AlignmentOperation::Change(left, right) => left.len().max(right.len()),
        })
        .sum();
    if total == 0 {
        return if errors == 0 { 0.0 } else { 1.0 };
    }
    errors as f64 / total as f64
}

#[cfg(test)]
#[path = "../tests/unit/diff.rs"]
mod tests;
