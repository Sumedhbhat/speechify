use std::collections::HashSet;

const WEAK_ENDINGS: [char; 3] = [',', ';', ':'];
const OPENING_QUOTES: [&str; 8] = ["", "\"", "'", "“", "‘", "(", "[", "«"];
pub const ATTACHING: [char; 6] = [',', '.', '?', '!', ';', ':'];

pub struct Token<'a> {
    pub leading: &'a str,
    pub core: &'a str,
    pub trailing: &'a str,
}

impl Token<'_> {
    pub fn split(token: &str) -> Token<'_> {
        let start = token.find(|c: char| c.is_alphanumeric()).unwrap_or(token.len());
        let end = token
            .rfind(|c: char| c.is_alphanumeric() || is_combining(c))
            .map_or(start, |index| {
                index + token[index..].chars().next().map_or(0, char::len_utf8)
            });
        Token {
            leading: &token[..start],
            core: &token[start..end.max(start)],
            trailing: &token[end.max(start)..],
        }
    }

    pub fn is_plain_word(&self) -> bool {
        !self.core.is_empty() && self.core.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '’')
    }

    pub fn opens_with_quote_or_nothing(&self) -> bool {
        OPENING_QUOTES.contains(&self.leading)
    }

    pub fn ends_with_punctuation_only(&self) -> bool {
        self.trailing.chars().all(|c| ATTACHING.contains(&c))
    }

    pub fn ends_weakly(&self) -> bool {
        self.trailing.chars().all(|c| WEAK_ENDINGS.contains(&c))
    }
}

fn is_combining(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}'
    )
}

pub fn ends_sentence(punctuation: &str) -> bool {
    punctuation.contains(['.', '!', '?'])
}

pub const LINE_BREAKS: [char; 7] = ['\n', '\r', '\u{0B}', '\u{0C}', '\u{85}', '\u{2028}', '\u{2029}'];

pub type Kept = HashSet<String>;

pub fn map_lines(text: &str, line: impl Fn(&[&str]) -> Vec<String>) -> String {
    text.replace("\r\n", "\n")
        .split(LINE_BREAKS)
        .map(|each| line(&tokens_of(each).iter().map(String::as_str).collect::<Vec<_>>()).join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

fn tokens_of(line: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    for token in line.split_whitespace() {
        let standalone = token.chars().all(|c| ATTACHING.contains(&c));
        match tokens.last_mut() {
            Some(previous) if standalone => previous.push_str(token),
            _ => tokens.push(token.to_string()),
        }
    }
    tokens
}

pub fn capitalise_if_plain(token: &str, kept: &Kept) -> String {
    let parts = Token::split(token);
    let plain = parts.leading.is_empty()
        && !kept.contains(parts.core)
        && parts.is_plain_word()
        && parts.ends_with_punctuation_only()
        && parts.core.chars().all(|c| !c.is_uppercase());
    if !plain {
        return token.to_string();
    }
    let mut chars = token.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}
