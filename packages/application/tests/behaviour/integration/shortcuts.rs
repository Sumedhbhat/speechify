use crate::fakes::{listening, rig, Rig};
use speechify_application::dictation::Event;
use speechify_application::services::Bar;
use speechify_application::shortcuts::{Chord, Edge, Key, Tracker, SETTLE_MS};
use std::collections::BTreeSet;

struct Keyboard {
    tracker: Tracker,
}

impl Keyboard {
    fn new(rig: &Rig) -> Keyboard {
        let mut tracker = Tracker::new(&rig.library.settings().hotkeys).unwrap();
        tracker.update(&BTreeSet::new(), 0);
        Keyboard { tracker }
    }

    fn hold(&mut self, rig: &mut Rig, keys: &[Key], at: u64) {
        rig.desk().now = at;
        let pressed: BTreeSet<Key> = keys.iter().copied().collect();
        for (edge, when) in self.tracker.update(&pressed, at) {
            let event = match edge {
                Edge::Down(bind) => Event::Down(bind),
                Edge::Up(bind) => Event::Up(bind),
                Edge::Released => Event::Released,
            };
            rig.app.handle_with_input_age(event, at - when);
        }
        rig.tick();
    }
}

#[test]
fn holding_right_shift_dictates_and_letting_go_pastes() {
    let mut rig = rig(&["hello from the keyboard"]);
    let mut keyboard = Keyboard::new(&rig);
    keyboard.hold(&mut rig, &[Key::RightShift], 1000);
    assert!(rig.bars().is_empty());
    keyboard.hold(&mut rig, &[Key::RightShift], 1000 + SETTLE_MS);
    assert_eq!(rig.bars(), [listening(false, false)]);
    keyboard.hold(&mut rig, &[], 4000);
    assert_eq!(rig.pasted(), ["Hello from the keyboard. "]);
}

#[test]
fn typing_a_capital_letter_with_right_shift_never_dictates() {
    let mut rig = rig(&[]);
    let mut keyboard = Keyboard::new(&rig);
    keyboard.hold(&mut rig, &[Key::RightShift], 1000);
    keyboard.hold(&mut rig, &[Key::RightShift, Key::Char('A')], 1060);
    keyboard.hold(&mut rig, &[], 1120);
    keyboard.hold(&mut rig, &[], 3000);
    assert!(rig.log().is_empty());
    assert!(rig.bars().is_empty());
}

#[test]
fn double_tapping_right_shift_locks_hands_free_until_the_next_press() {
    let mut rig = rig(&["hands free words"]);
    let mut keyboard = Keyboard::new(&rig);
    keyboard.hold(&mut rig, &[Key::RightShift], 1000);
    keyboard.hold(&mut rig, &[], 1080);
    keyboard.hold(&mut rig, &[Key::RightShift], 1200);
    keyboard.hold(&mut rig, &[], 1280);
    assert_eq!(rig.last_bar(), listening(false, true));
    keyboard.hold(&mut rig, &[], 6000);
    assert!(!rig.app.is_idle());
    keyboard.hold(&mut rig, &[Key::RightShift], 8000);
    keyboard.hold(&mut rig, &[Key::RightShift], 8000 + SETTLE_MS);
    assert_eq!(rig.pasted(), ["Hands free words. "]);
    keyboard.hold(&mut rig, &[], 8300);
    keyboard.hold(&mut rig, &[Key::RightShift], 8400);
    keyboard.hold(&mut rig, &[], 8480);
    assert!(rig.app.is_idle());
    assert_eq!(rig.pasted().len(), 1);
}

#[test]
fn escape_cancels_and_paste_last_pastes_after_the_keys_are_let_go() {
    let mut rig = rig(&["paste me again"]);
    let mut keyboard = Keyboard::new(&rig);
    keyboard.hold(&mut rig, &[Key::RightShift], 1000);
    keyboard.hold(&mut rig, &[], 1080);
    keyboard.hold(&mut rig, &[Key::RightShift], 1200);
    keyboard.hold(&mut rig, &[], 1280);
    keyboard.hold(&mut rig, &[Key::Escape], 2000);
    assert_eq!(rig.bars()[1], Bar::Idle);
    keyboard.hold(&mut rig, &[], 2100);
    rig.app.handle(Event::Undo);
    assert_eq!(rig.pasted(), ["Paste me again. "]);
    let paste_last = Chord::parse(&rig.library.settings().hotkeys.paste_last).unwrap();
    let paste_last: Vec<Key> = paste_last.keys().iter().copied().collect();
    keyboard.hold(&mut rig, &paste_last, 3000);
    assert_eq!(rig.pasted().len(), 1);
    keyboard.hold(&mut rig, &[], 3100);
    assert_eq!(rig.pasted(), ["Paste me again. ", "Paste me again."]);
}
