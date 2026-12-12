mod bind;
mod chord;
mod key;
mod shortcut;
mod tracker;

pub use speechify_application::dictation::TAP_MS;
pub use speechify_application::shortcuts::{Bind, Chord, Edge, Key, Shortcut, Tracker, SETTLE_MS};
pub use speechify_core::settings::Hotkeys;
pub use std::collections::BTreeSet;
pub use Key::*;

pub fn keys(list: &[Key]) -> BTreeSet<Key> {
    list.iter().copied().collect()
}

pub fn windows() -> Hotkeys {
    Hotkeys {
        push_to_talk: "Ctrl+Win".into(),
        hands_free: "Ctrl+Win+Space".into(),
        command: "Ctrl+Win+Alt".into(),
        paste_last: "Alt+Shift+Z".into(),
        copy_last: String::new(),
        cancel: "Esc".into(),
    }
}

pub fn right_shift() -> Hotkeys {
    Hotkeys {
        push_to_talk: "Right Shift".into(),
        hands_free: String::new(),
        ..windows()
    }
}

pub trait Edges {
    fn edges(&mut self, pressed: &BTreeSet<Key>, now: u64) -> Vec<Edge>;
}

impl Edges for Tracker {
    fn edges(&mut self, pressed: &BTreeSet<Key>, now: u64) -> Vec<Edge> {
        self.update(pressed, now).into_iter().map(|(edge, _)| edge).collect()
    }
}

pub fn fresh(hotkeys: &Hotkeys) -> Tracker {
    let mut tracker = Tracker::new(hotkeys).unwrap();
    assert_eq!(tracker.edges(&keys(&[]), 0), vec![]);
    tracker
}

pub fn double_right_shift() -> Hotkeys {
    Hotkeys {
        hands_free: "Right Shift x2".into(),
        ..windows()
    }
}
