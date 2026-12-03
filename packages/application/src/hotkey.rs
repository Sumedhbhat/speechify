//! Shortcut parsing and chord tracking over raw key state.
//!
//! The shell reports which keys are down; this decides which shortcuts
//! went down or up. Working from state rather than key events means a
//! missed key-up can never leave dictation stuck on.

use serde::{Deserialize, Serialize};
use speechify_core::Result;
use std::collections::BTreeSet;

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
    /// A letter or digit, uppercase.
    Char(char),
    /// F1 to F24.
    Function(u8),
    /// Any key that cannot be part of a shortcut. It still counts as held,
    /// so Ctrl+Meta+Left is not mistaken for Ctrl+Meta.
    Other,
}

impl Key {
    pub fn is_modifier(self) -> bool {
        self.either_side().is_some()
    }

    /// The modifier without its side: Right Shift is a Shift.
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
    fn held_by(self, pressed: Key) -> bool {
        self == pressed || pressed.either_side() == Some(self)
    }

    /// Parses a key name as reported by the operating-system layer;
    /// unknown names are `Other`.
    pub fn from_name(name: &str) -> Key {
        Key::parse(name).unwrap_or(Key::Other)
    }

    fn parse(name: &str) -> Result<Key> {
        let lower: String = name
            .trim()
            .to_lowercase()
            .chars()
            .filter(|c| !matches!(c, ' ' | '_' | '-'))
            .collect();
        // "Right Shift", "Left Ctrl": one side of a modifier.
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

    /// The name settings use; `parse` reads it back.
    fn name(self) -> String {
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

/// Keys held together, such as Ctrl+Meta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord(BTreeSet<Key>);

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

    /// Whether these keys hold every key of the shortcut.
    fn held_by(&self, pressed: &BTreeSet<Key>) -> bool {
        self.0.iter().all(|key| pressed.iter().any(|&down| key.held_by(down)))
    }

    /// Whether holding this shortcut holds `other` too: Shift+Space extends
    /// Right Shift, since Right Shift+Space holds both.
    fn extends(&self, other: &Chord) -> bool {
        other
            .0
            .iter()
            .all(|&key| self.0.iter().any(|&mine| key.held_by(mine) || mine.held_by(key)))
    }

    /// Whether every key in `pressed` is part of the shortcut.
    fn covers(&self, pressed: &BTreeSet<Key>) -> bool {
        pressed.iter().all(|&down| self.0.iter().any(|key| key.held_by(down)))
    }

    /// Shift, Right Shift or Ctrl+Meta: keys people also hold to type
    /// capitals or other apps' shortcuts.
    fn modifiers_only(&self) -> bool {
        self.0.iter().all(|key| key.is_modifier())
    }
}

impl std::fmt::Display for Chord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<String> = self.0.iter().map(|key| key.name()).collect();
        write!(f, "{}", names.join("+"))
    }
}

const TWICE: &str = " x2";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    chord: Chord,
    double: bool,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bind {
    PushToTalk,
    HandsFree,
    Command,
    PasteLast,
    CopyLast,
    Cancel,
}

impl Bind {
    const ALL: [Bind; 6] = [
        Bind::PushToTalk,
        Bind::HandsFree,
        Bind::Command,
        Bind::PasteLast,
        Bind::CopyLast,
        Bind::Cancel,
    ];

    fn shortcut(self, hotkeys: &speechify_core::settings::Hotkeys) -> &str {
        match self {
            Bind::PushToTalk => &hotkeys.push_to_talk,
            Bind::HandsFree => &hotkeys.hands_free,
            Bind::Command => &hotkeys.command,
            Bind::PasteLast => &hotkeys.paste_last,
            Bind::CopyLast => &hotkeys.copy_last,
            Bind::Cancel => &hotkeys.cancel,
        }
    }

    /// Whether this shortcut is made only of modifiers, so that a press let
    /// go before `SETTLE_MS` comes as a tap that should stay quiet.
    pub fn unsure(self, hotkeys: &speechify_core::settings::Hotkeys) -> bool {
        Shortcut::parse(self.shortcut(hotkeys)).is_ok_and(|shortcut| shortcut.chord.modifiers_only())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Down(Bind),
    Up(Bind),
    /// Every key is up again; deferred pastes are safe now.
    Released,
}

/// A modifier-only shortcut held alone this long goes down, and from then on
/// it is dictation: extra keys are ignored, as for any shortcut. Typing a
/// capital usually adds the letter sooner, so Shift+A never opens the
/// microphone.
pub const SETTLE_MS: u64 = 150;
const TAP_MS: u64 = crate::session::TAP_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Up,
    /// Modifier-only and held alone since `since`, not yet down.
    Settling {
        since: u64,
    },
    Down {
        since: u64,
    },
    /// Used for something else; waits for its keys to be let go.
    Spent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tap {
    Waiting,
    First { since: u64 },
    Tapped { at: u64 },
    Spoiled,
}

struct Binding {
    bind: Bind,
    chord: Chord,
    double: bool,
    phase: Phase,
    tap: Tap,
}

impl Binding {
    fn second_press(&mut self, held: bool, clean: bool, now: u64) -> bool {
        let tap = match self.tap {
            Tap::Tapped { at } if now.saturating_sub(at) >= TAP_MS => Tap::Waiting,
            tap => tap,
        };
        let (tap, second) = match tap {
            Tap::Tapped { .. } if held => (Tap::Waiting, true),
            Tap::Tapped { .. } if clean => (tap, false),
            Tap::First { since } if !held && clean && now.saturating_sub(since) < TAP_MS => {
                (Tap::Tapped { at: now }, false)
            }
            _ if !held => (Tap::Waiting, false),
            Tap::First { .. } if clean => (tap, false),
            Tap::Waiting if clean => (Tap::First { since: now }, false),
            _ => (Tap::Spoiled, false),
        };
        self.tap = tap;
        second
    }
}

pub struct Tracker {
    bindings: Vec<Binding>,
    any_down: bool,
}

impl Tracker {
    pub fn new(hotkeys: &speechify_core::settings::Hotkeys) -> Result<Tracker> {
        let mut bindings = Vec::new();
        for bind in Bind::ALL {
            let text = bind.shortcut(hotkeys);
            // An empty shortcut switches the action off.
            if !text.trim().is_empty() {
                let Shortcut { chord, double } = Shortcut::parse(text)?;
                bindings.push(Binding {
                    bind,
                    chord,
                    double,
                    // Keys already held when the shortcuts change were
                    // pressed for something else.
                    phase: Phase::Spent,
                    tap: Tap::Waiting,
                });
            }
        }
        bindings.sort_by_key(|binding| !binding.double);
        Ok(Tracker {
            bindings,
            any_down: false,
        })
    }

    /// The shortcuts down now.
    pub fn down(&self) -> Vec<Bind> {
        self.bindings
            .iter()
            .filter(|binding| matches!(binding.phase, Phase::Down { .. }))
            .map(|binding| binding.bind)
            .collect()
    }

    /// Keys held now were pressed for something else, such as recording a
    /// new shortcut: nothing goes down until they are let go.
    pub fn hold_off(&mut self) {
        for binding in &mut self.bindings {
            binding.phase = Phase::Spent;
            binding.tap = Tap::Waiting;
        }
    }

    /// Whether a shortcut is settling, so `update` must be called again as
    /// time passes even though no key changed.
    pub fn settling(&self) -> bool {
        self.bindings
            .iter()
            .any(|binding| matches!(binding.phase, Phase::Settling { .. }))
    }

    /// Feeds the current key state and returns what changed. `now` is a
    /// monotonic clock in milliseconds.
    pub fn update(&mut self, pressed: &BTreeSet<Key>, now: u64) -> Vec<(Edge, u64)> {
        let mut edges = Vec::new();
        let chords: Vec<(Bind, Chord)> = self
            .bindings
            .iter()
            .map(|binding| (binding.bind, binding.chord.clone()))
            .collect();
        let mut doubled: Vec<Chord> = Vec::new();
        for binding in &mut self.bindings {
            let bind = binding.bind;
            let held = binding.chord.held_by(pressed);
            let clean = binding.chord.covers(pressed);
            let mut second = false;
            if binding.phase == Phase::Up {
                if binding.double {
                    if !binding.second_press(held, clean, now) {
                        continue;
                    }
                    second = true;
                } else if held && doubled.iter().any(|keys| binding.chord.held_by(&keys.0)) {
                    binding.phase = Phase::Spent;
                    continue;
                }
            }
            let chord = &binding.chord;
            // Extra keys are fine only when they extend this shortcut into
            // one that carries on dictating (Ctrl+Meta → Ctrl+Meta+Space).
            // Ctrl+Meta+Left is somebody else's shortcut, and Alt+Shift+Z
            // pastes: neither may start dictation.
            let ours = chords.iter().any(|(other_bind, other)| {
                (*other_bind == bind || matches!(other_bind, Bind::HandsFree | Bind::Command))
                    && other.extends(chord)
                    && other.covers(pressed)
            });
            let foreign = held && !ours;
            let extended = held && !foreign && !chord.covers(pressed);
            let quiet = chord.modifiers_only();
            binding.phase = match binding.phase {
                Phase::Up | Phase::Spent if !held => Phase::Up,
                Phase::Spent => Phase::Spent,
                Phase::Up if foreign => {
                    if quiet {
                        Phase::Spent
                    } else {
                        Phase::Up
                    }
                }
                Phase::Up if quiet && !extended => Phase::Settling { since: now },
                Phase::Up => {
                    edges.push((Edge::Down(bind), now));
                    Phase::Down { since: now }
                }
                Phase::Settling { since } if !held => {
                    // Let go cleanly before settling: a tap, which counts.
                    // Let go as another key went down: typing.
                    if chord.covers(pressed) {
                        edges.push((Edge::Down(bind), since));
                        edges.push((Edge::Up(bind), now));
                    }
                    Phase::Up
                }
                Phase::Settling { .. } if foreign => Phase::Spent,
                Phase::Settling { since } if extended || now.saturating_sub(since) >= SETTLE_MS => {
                    edges.push((Edge::Down(bind), since));
                    Phase::Down { since }
                }
                settling @ Phase::Settling { .. } => settling,
                Phase::Down { .. } if !held => {
                    edges.push((Edge::Up(bind), now));
                    Phase::Up
                }
                down @ Phase::Down { .. } => down,
            };
            if second && matches!(binding.phase, Phase::Settling { .. } | Phase::Down { .. }) {
                doubled.push(binding.chord.clone());
            }
        }
        if self.any_down && pressed.is_empty() {
            edges.push((Edge::Released, now));
        }
        self.any_down = !pressed.is_empty();
        edges
    }
}

#[cfg(test)]
#[path = "../tests/unit/hotkey.rs"]
mod tests;
