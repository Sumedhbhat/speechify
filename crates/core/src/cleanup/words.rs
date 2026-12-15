const WEAK_ENDINGS: [char; 3] = [',', ';', ':'];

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

    pub fn ends_weakly(&self) -> bool {
        self.trailing.chars().all(|c| WEAK_ENDINGS.contains(&c))
    }
}

pub fn ends_sentence(punctuation: &str) -> bool {
    punctuation.contains(['.', '!', '?'])
}

pub fn map_lines(text: &str, line: impl Fn(&[&str]) -> Vec<String>) -> String {
    text.lines()
        .map(|each| line(&each.split_whitespace().collect::<Vec<_>>()).join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}
