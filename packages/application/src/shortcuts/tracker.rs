use super::{Bind, Chord, Edge, Key, Shortcut};
use speechify_core::Result;
use std::collections::BTreeSet;

/// A modifier-only shortcut held alone this long goes down, and from then on
/// it is dictation: extra keys are ignored, as for any shortcut. Typing a
/// capital usually adds the letter sooner, so Shift+A never opens the
/// microphone.
pub const SETTLE_MS: u64 = 150;
const TAP_MS: u64 = crate::dictation::TAP_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Up,
    Settling { since: u64 },
    Down { since: u64 },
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

    pub fn settling(&self) -> bool {
        self.bindings
            .iter()
            .any(|binding| matches!(binding.phase, Phase::Settling { .. }))
    }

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
