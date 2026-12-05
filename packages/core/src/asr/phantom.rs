use regex::Regex;
use std::sync::LazyLock;

/// Phrases Whisper produces from silence or noise, learned from video captions.
const PHANTOMS: &[&str] = &[
    "thank you",
    "thanks for watching",
    "thank you for watching",
    "you",
    "bye",
    "thanks",
    "thank you very much",
    "please subscribe",
    "subtitles by the amara org community",
    "so",
    "okay",
    "the end",
    "i'm sorry",
    "music",
];

/// The shortest believable time to say one of the phrases above: a fixed
/// start plus time per word (nobody speaks faster than about six words a
/// second). A real "Thank you." said faster than this is dropped along with
/// the invented ones; the two cannot be told apart from text and timing.
///
/// Kept deliberately strict for now (decided 2026-11-13). To let brief
/// replies through later, lower these, or check the voice detector's
/// speech probability for the clip instead of its length.
pub const PHANTOM_BASE_MS: u64 = 350;
pub const PHANTOM_MS_PER_WORD: u64 = 170;

pub fn is_phantom(text: &str, speech_ms: u64) -> bool {
    let plain: String = text
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '\'')
        .collect();
    let words = plain.split_whitespace().count() as u64;
    PHANTOMS.contains(&plain.trim()) && speech_ms < PHANTOM_BASE_MS + words * PHANTOM_MS_PER_WORD
}

pub fn strip_tags(text: &str) -> String {
    static TAGS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\[(?:blank_audio|silence|music|noise|applause|laughter|inaudible)\]|\((?:blank_audio|silence|music|noise|applause|laughter|inaudible)\)").unwrap()
    });
    TAGS.replace_all(text, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
