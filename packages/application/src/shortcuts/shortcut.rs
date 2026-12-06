use super::Chord;
use speechify_core::Result;

const TWICE: &str = " x2";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub(super) chord: Chord,
    pub(super) double: bool,
}

impl Shortcut {
    pub fn parse(text: &str) -> Result<Shortcut> {
        let text = text.trim();
        let lower = text.to_ascii_lowercase();
        let (keys, double) = match lower.strip_suffix(TWICE.trim_start()) {
            Some(rest) if rest.ends_with(char::is_whitespace) => (&text[..rest.len()], true),
            _ => (text, false),
        };
        Ok(Shortcut {
            chord: Chord::parse(keys)?,
            double,
        })
    }
}

impl std::fmt::Display for Shortcut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", self.chord, if self.double { TWICE } else { "" })
    }
}

#[cfg(feature = "fakes")]
impl Shortcut {
    pub fn double(&self) -> bool {
        self.double
    }
}
