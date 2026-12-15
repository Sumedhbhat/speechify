const WEAK_ENDINGS: [char; 3] = [',', ';', ':'];
const OPENING_QUOTES: [&str; 8] = ["", "\"", "'", "“", "‘", "(", "[", "«"];
pub const ATTACHING: [char; 6] = [',', '.', '?', '!', ';', ':'];

pub struct Word<'a> {
    pub leading: &'a str,
    pub core: &'a str,
    pub trailing: &'a str,
}

impl Word<'_> {
    pub fn split(token: &str) -> Word<'_> {
        let start = token.find(|c: char| c.is_alphanumeric()).unwrap_or(token.len());
        let end = token.rfind(|c: char| c.is_alphanumeric()).map_or(start, |index| {
            index + token[index..].chars().next().map_or(0, char::len_utf8)
        });
        Word {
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

pub fn ends_sentence(punctuation: &str) -> bool {
    punctuation.contains(['.', '!', '?'])
}

pub fn map_lines(text: &str, line: impl Fn(&[&str]) -> Vec<String>) -> String {
    text.replace("\r\n", "\n")
        .split(['\n', '\r', '\u{2028}', '\u{2029}'])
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

pub fn capitalise_if_plain(token: &str) -> String {
    let word = Word::split(token);
    let plain = word.leading.is_empty()
        && word.is_plain_word()
        && word.ends_with_punctuation_only()
        && word.core.chars().all(|c| !c.is_uppercase());
    if !plain {
        return token.to_string();
    }
    let mut chars = token.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}
