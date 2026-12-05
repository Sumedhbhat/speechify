use super::Hint;

/// Whisper copies the style of its prompt. Without one it sometimes drops
/// capitals and punctuation for a whole dictation, so it always gets this.
pub const STYLE_PROMPT: &str = "Hello. This is a clear, well-punctuated transcript in Indian English.";

pub fn prompt(hint: &Hint) -> String {
    let mut text = if hint.language.is_empty() || hint.language == "en" {
        STYLE_PROMPT.to_string()
    } else {
        String::new()
    };
    if !hint.vocabulary.is_empty() {
        // Whisper's prompt holds about 220 tokens; the newest terms matter most.
        let mut terms: Vec<&str> = Vec::new();
        let mut budget = 400usize;
        for term in hint.vocabulary.iter().rev() {
            if term.len() + 2 > budget {
                break;
            }
            budget -= term.len() + 2;
            terms.push(term);
        }
        terms.reverse();
        text.push_str(&format!(" Glossary: {}.", terms.join(", ")));
    }
    let previous = hint.previous.trim();
    if !previous.is_empty() {
        // The most recent words, cut at a word boundary, last in the prompt
        // where Whisper expects the preceding transcript.
        let start = if previous.len() <= PREVIOUS_CHARS {
            0
        } else {
            previous
                .char_indices()
                .find(|(index, c)| c.is_whitespace() && previous.len() - index <= PREVIOUS_CHARS)
                .map_or(previous.len(), |(index, c)| index + c.len_utf8())
        };
        text.push(' ');
        text.push_str(&previous[start..]);
    }
    text.trim().to_string()
}

const PREVIOUS_CHARS: usize = 200;
