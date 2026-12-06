use serde::{Deserialize, Serialize};
use speechify_core::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Key {
    /// Either Ctrl key. The keyboard reports a side; a shortcut may name one.
    Ctrl,
    Alt,
    Shift,
    /// Windows key, Command on a Mac, Super on Linux.
    Meta,
    LeftCtrl,
    RightCtrl,
    LeftAlt,
    /// Also AltGr.
    RightAlt,
    LeftShift,
    RightShift,
    LeftMeta,
    RightMeta,
    Space,
    Escape,
    CapsLock,
    Enter,
    Tab,
    Char(char),
    Function(u8),
    /// Any key that cannot be part of a shortcut. It still counts as held,
    /// so Ctrl+Meta+Left is not mistaken for Ctrl+Meta.
    Other,
}

impl Key {
    pub fn is_modifier(self) -> bool {
        self.either_side().is_some()
    }

    fn either_side(self) -> Option<Key> {
        Some(match self {
            Key::Ctrl | Key::LeftCtrl | Key::RightCtrl => Key::Ctrl,
            Key::Alt | Key::LeftAlt | Key::RightAlt => Key::Alt,
            Key::Shift | Key::LeftShift | Key::RightShift => Key::Shift,
            Key::Meta | Key::LeftMeta | Key::RightMeta => Key::Meta,
            _ => return None,
        })
    }

    /// Whether holding `pressed` holds this shortcut key. Shift is held by
    /// either Shift key; Right Shift only by the right one.
    pub(super) fn held_by(self, pressed: Key) -> bool {
        self == pressed || pressed.either_side() == Some(self)
    }

    pub fn from_name(name: &str) -> Key {
        Key::parse(name).unwrap_or(Key::Other)
    }

    pub(super) fn parse(name: &str) -> Result<Key> {
        let lower: String = name
            .trim()
            .to_lowercase()
            .chars()
            .filter(|c| !matches!(c, ' ' | '_' | '-'))
            .collect();
        for (prefix, left) in [("left", true), ("right", false)] {
            if let Some(rest) = lower.strip_prefix(prefix) {
                return match (Key::parse(rest), left) {
                    (Ok(Key::Ctrl), true) => Ok(Key::LeftCtrl),
                    (Ok(Key::Ctrl), false) => Ok(Key::RightCtrl),
                    (Ok(Key::Alt), true) => Ok(Key::LeftAlt),
                    (Ok(Key::Alt), false) => Ok(Key::RightAlt),
                    (Ok(Key::Shift), true) => Ok(Key::LeftShift),
                    (Ok(Key::Shift), false) => Ok(Key::RightShift),
                    (Ok(Key::Meta), true) => Ok(Key::LeftMeta),
                    (Ok(Key::Meta), false) => Ok(Key::RightMeta),
                    _ => Err(format!("Unknown key \"{}\"", name.trim())),
                };
            }
        }
        Ok(match lower.as_str() {
            "ctrl" | "control" => Key::Ctrl,
            "alt" | "option" | "opt" => Key::Alt,
            "shift" => Key::Shift,
            "meta" | "win" | "windows" | "cmd" | "command" | "super" => Key::Meta,
            "space" => Key::Space,
            "escape" | "esc" => Key::Escape,
            "capslock" | "caps" => Key::CapsLock,
            "enter" | "return" => Key::Enter,
            "tab" => Key::Tab,
            _ => {
                let mut chars = lower.chars();
                match (chars.next(), chars.as_str()) {
                    (Some(c), "") if c.is_ascii_alphanumeric() => Key::Char(c.to_ascii_uppercase()),
                    (Some('f'), number) => match number.parse::<u8>() {
                        Ok(n) if (1..=24).contains(&n) => Key::Function(n),
                        _ => return Err(format!("Unknown key \"{}\"", name.trim())),
                    },
                    _ => return Err(format!("Unknown key \"{}\"", name.trim())),
                }
            }
        })
    }

    #[cfg_attr(feature = "fakes", visibility::make(pub))]
    pub(super) fn name(self) -> String {
        match self {
            Key::Char(c) => c.to_string(),
            Key::Function(n) => format!("F{n}"),
            Key::LeftCtrl => "Left Ctrl".into(),
            Key::RightCtrl => "Right Ctrl".into(),
            Key::LeftAlt => "Left Alt".into(),
            Key::RightAlt => "Right Alt".into(),
            Key::LeftShift => "Left Shift".into(),
            Key::RightShift => "Right Shift".into(),
            Key::LeftMeta => "Left Meta".into(),
            Key::RightMeta => "Right Meta".into(),
            other => format!("{other:?}"),
        }
    }
}
