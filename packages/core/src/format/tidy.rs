pub fn collapse(text: &str) -> String {
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    lines.join("\n").trim().to_string()
}

pub fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

pub fn tidy(text: &str) -> String {
    let text = collapse(text);
    let mut tidied = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, ',' | '.' | ';' | ':' | '!' | '?') {
            while tidied.ends_with(' ') {
                tidied.pop();
            }
            // "milk,." keeps the stronger mark; "?." keeps the first.
            match tidied.chars().last() {
                Some(',') | Some(';') if ch != ',' && ch != ';' => {
                    tidied.pop();
                }
                Some(',') | Some(';') => continue,
                Some('!') | Some('?') | Some(':') if ch != '!' && ch != '?' => continue,
                Some('\n') | None if ch != '.' => continue,
                _ => {}
            }
        }
        tidied.push(ch);
    }
    // Dropping a leading mark can leave the space that followed it.
    let tidied = collapse(&tidied);
    let mut result = String::with_capacity(tidied.len());
    let mut start = true;
    let chars: Vec<char> = tidied.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if start && ch.is_alphabetic() {
            result.extend(ch.to_uppercase());
            start = false;
            continue;
        }
        if ch.is_alphanumeric() {
            start = false;
        }
        if ch == '\n' {
            start = true;
        }
        // A full stop ends a sentence only before a space: "3.5" and "a.m." do not.
        if matches!(ch, '.' | '!' | '?') && chars.get(i + 1).is_none_or(|next| next.is_whitespace()) {
            start = true;
        }
        result.push(ch);
    }
    result.trim().to_string()
}

#[cfg(test)]
#[path = "../../tests/unit/format/tidy.rs"]
mod tests;
