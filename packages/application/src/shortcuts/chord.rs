use super::Key;
use speechify_core::Result;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord(pub(super) BTreeSet<Key>);

impl Chord {
    /// Parses "Ctrl+Meta+Space". A shortcut has one to three keys and
    /// needs a modifier, except Escape, Caps Lock and function keys,
    /// which are safe to bind alone.
    pub fn parse(text: &str) -> Result<Chord> {
        let keys = text.split('+').map(Key::parse).collect::<Result<BTreeSet<Key>>>()?;
        let alone_ok = |key: &Key| matches!(key, Key::Escape | Key::CapsLock | Key::Function(_));
        if keys.len() > 3 {
            return Err("A shortcut can have at most three keys".into());
        }
        if !keys.iter().any(|key| key.is_modifier() || alone_ok(key)) {
            return Err("A shortcut needs Ctrl, Alt, Shift or the Windows/Command key".into());
        }
        Ok(Chord(keys))
    }

    pub fn keys(&self) -> &BTreeSet<Key> {
        &self.0
    }

    pub(super) fn held_by(&self, pressed: &BTreeSet<Key>) -> bool {
        self.0.iter().all(|key| pressed.iter().any(|&down| key.held_by(down)))
    }

    /// Whether holding this shortcut holds `other` too: Shift+Space extends
    /// Right Shift, since Right Shift+Space holds both.
    pub(super) fn extends(&self, other: &Chord) -> bool {
        other
            .0
            .iter()
            .all(|&key| self.0.iter().any(|&mine| key.held_by(mine) || mine.held_by(key)))
    }

    pub(super) fn covers(&self, pressed: &BTreeSet<Key>) -> bool {
        pressed.iter().all(|&down| self.0.iter().any(|key| key.held_by(down)))
    }

    pub(super) fn modifiers_only(&self) -> bool {
        self.0.iter().all(|key| key.is_modifier())
    }
}

impl std::fmt::Display for Chord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<String> = self.0.iter().map(|key| key.name()).collect();
        write!(f, "{}", names.join("+"))
    }
}
