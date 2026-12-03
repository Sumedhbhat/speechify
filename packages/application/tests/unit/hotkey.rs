use super::*;
use speechify_core::settings::Hotkeys;
use Key::*;

fn keys(list: &[Key]) -> BTreeSet<Key> {
    list.iter().copied().collect()
}

fn windows() -> Hotkeys {
    Hotkeys {
        push_to_talk: "Ctrl+Win".into(),
        hands_free: "Ctrl+Win+Space".into(),
        command: "Ctrl+Win+Alt".into(),
        paste_last: "Alt+Shift+Z".into(),
        copy_last: String::new(),
        cancel: "Esc".into(),
    }
}

fn right_shift() -> Hotkeys {
    Hotkeys {
        push_to_talk: "Right Shift".into(),
        hands_free: String::new(),
        ..windows()
    }
}

impl Tracker {
    fn edges(&mut self, pressed: &BTreeSet<Key>, now: u64) -> Vec<Edge> {
        self.update(pressed, now).into_iter().map(|(edge, _)| edge).collect()
    }
}

/// A tracker that has seen the keyboard at rest.
fn fresh(hotkeys: &Hotkeys) -> Tracker {
    let mut tracker = Tracker::new(hotkeys).unwrap();
    assert_eq!(tracker.edges(&keys(&[]), 0), vec![]);
    tracker
}

#[test]
fn parses_names_and_aliases() {
    assert_eq!(
        Chord::parse("control + cmd + space").unwrap().to_string(),
        "Ctrl+Meta+Space"
    );
    assert_eq!(Chord::parse("Alt+Shift+z").unwrap().to_string(), "Alt+Shift+Z");
    assert_eq!(Chord::parse("F13").unwrap().to_string(), "F13");
    assert_eq!(Chord::parse("option+return").unwrap().to_string(), "Alt+Enter");
    assert_eq!(Chord::parse("caps lock").unwrap().keys().len(), 1);
    assert_eq!(Chord::parse("Shift+Tab").unwrap().to_string(), "Shift+Tab");
    for name in ["Right Shift", "rightshift", "right_shift"] {
        assert_eq!(Chord::parse(name).unwrap().to_string(), "Right Shift", "{name}");
    }
    assert_eq!(
        Chord::parse("left ctrl+right option").unwrap().to_string(),
        "Left Ctrl+Right Alt"
    );
    assert_eq!(Chord::parse("Left Cmd+Space").unwrap().to_string(), "Left Meta+Space");
    assert_eq!(Chord::parse("Left Win").unwrap().to_string(), "Left Meta");
    assert_eq!(Chord::parse("right meta").unwrap().to_string(), "Right Meta");
    assert_eq!(Chord::parse("Left Space").unwrap_err(), "Unknown key \"Left Space\"");
    assert_eq!(Chord::parse("Right").unwrap_err(), "Unknown key \"Right\"");
    assert_eq!(Key::from_name("Meta"), Meta);
    assert_eq!(Key::from_name("Right Shift"), RightShift);
    assert_eq!(Key::from_name("Left Alt"), LeftAlt);
    assert_eq!(Key::from_name("Other"), Other);
    for key in [
        LeftCtrl, RightCtrl, LeftAlt, RightAlt, LeftShift, RightShift, LeftMeta, RightMeta,
    ] {
        assert_eq!(Key::from_name(&key.name()), key);
    }
}

#[test]
fn rejects_unusable_shortcuts() {
    assert_eq!(
        Chord::parse("Z").unwrap_err(),
        "A shortcut needs Ctrl, Alt, Shift or the Windows/Command key"
    );
    assert_eq!(
        Chord::parse("Ctrl+Alt+Shift+Z").unwrap_err(),
        "A shortcut can have at most three keys"
    );
    assert_eq!(Chord::parse("Ctrl+Hyper").unwrap_err(), "Unknown key \"Hyper\"");
    assert_eq!(Chord::parse("F99").unwrap_err(), "Unknown key \"F99\"");
    assert_eq!(Chord::parse("").unwrap_err(), "Unknown key \"\"");
    assert!(Tracker::new(&Hotkeys {
        cancel: "Q".into(),
        ..windows()
    })
    .is_err());
}

#[test]
fn either_side_holds_a_plain_modifier() {
    let mut tracker = fresh(&windows());
    tracker.edges(&keys(&[RightCtrl, LeftMeta]), 0);
    assert_eq!(
        tracker.edges(&keys(&[RightCtrl, LeftMeta]), 200),
        vec![Edge::Down(Bind::PushToTalk)]
    );
    assert_eq!(
        tracker.edges(&keys(&[LeftAlt, RightShift, Char('Z')]), 3000),
        vec![Edge::Up(Bind::PushToTalk), Edge::Down(Bind::PasteLast)]
    );
}

#[test]
fn hold_settles_then_release() {
    let mut tracker = fresh(&windows());
    assert_eq!(tracker.edges(&keys(&[Ctrl]), 0), vec![]);
    assert_eq!(tracker.edges(&keys(&[Ctrl, Meta]), 10), vec![]);
    assert!(tracker.settling());
    assert_eq!(tracker.edges(&keys(&[Ctrl, Meta]), 100), vec![]);
    assert_eq!(
        tracker.edges(&keys(&[Ctrl, Meta]), 10 + SETTLE_MS),
        vec![Edge::Down(Bind::PushToTalk)]
    );
    assert!(!tracker.settling());
    assert_eq!(tracker.edges(&keys(&[Ctrl, Meta]), 1000), vec![]);
    assert_eq!(tracker.edges(&keys(&[Meta]), 2000), vec![Edge::Up(Bind::PushToTalk)]);
    assert_eq!(tracker.edges(&keys(&[]), 2010), vec![Edge::Released]);
    assert_eq!(tracker.edges(&keys(&[]), 2020), vec![]);
}

#[test]
fn a_clean_tap_counts_before_it_settles() {
    let mut tracker = fresh(&windows());
    tracker.edges(&keys(&[Ctrl, Meta]), 0);
    assert_eq!(
        tracker.edges(&keys(&[Ctrl]), 80),
        vec![Edge::Down(Bind::PushToTalk), Edge::Up(Bind::PushToTalk)]
    );
}

#[test]
fn extending_a_shortcut_keeps_the_first_one_down() {
    let mut tracker = fresh(&windows());
    tracker.edges(&keys(&[Ctrl, Meta]), 0);
    tracker.edges(&keys(&[Ctrl, Meta]), 200);
    assert_eq!(
        tracker.edges(&keys(&[Ctrl, Meta, Space]), 300),
        vec![Edge::Down(Bind::HandsFree)]
    );
    assert_eq!(
        tracker.edges(&keys(&[]), 400),
        vec![Edge::Up(Bind::PushToTalk), Edge::Up(Bind::HandsFree), Edge::Released]
    );
    // Extended at once, push-to-talk goes down without settling, then
    // Command Mode once it has settled.
    assert_eq!(
        tracker.edges(&keys(&[Ctrl, Meta, Space]), 1000),
        vec![Edge::Down(Bind::PushToTalk), Edge::Down(Bind::HandsFree)]
    );
    tracker.edges(&keys(&[]), 1100);
    assert_eq!(
        tracker.edges(&keys(&[Ctrl, Meta, Alt]), 2000),
        vec![Edge::Down(Bind::PushToTalk)]
    );
    assert_eq!(
        tracker.edges(&keys(&[Ctrl, Meta, Alt]), 2000 + SETTLE_MS),
        vec![Edge::Down(Bind::Command)]
    );
}

#[test]
fn other_apps_shortcuts_do_not_trigger() {
    let mut tracker = fresh(&windows());
    assert_eq!(tracker.edges(&keys(&[Ctrl, Meta, Char('D')]), 0), vec![]);
    // Letting go of the extra key does not start it either: this press was for something else.
    assert_eq!(tracker.edges(&keys(&[Ctrl, Meta]), 50), vec![]);
    assert_eq!(tracker.edges(&keys(&[Ctrl, Meta]), 1000), vec![]);
    assert_eq!(tracker.edges(&keys(&[]), 1100), vec![Edge::Released]);
    // A key pressed once dictation is under way does not interrupt it.
    tracker.edges(&keys(&[Ctrl, Meta]), 2000);
    tracker.edges(&keys(&[Ctrl, Meta]), 2000 + SETTLE_MS);
    assert_eq!(
        tracker.edges(&keys(&[Ctrl, Meta, Char('D')]), 2000 + SETTLE_MS + 1),
        vec![]
    );
    assert_eq!(
        tracker.edges(&keys(&[Escape]), 3000),
        vec![Edge::Up(Bind::PushToTalk), Edge::Down(Bind::Cancel)]
    );
}

#[test]
fn a_key_joining_once_settled_is_ignored() {
    let mut tracker = fresh(&windows());
    tracker.edges(&keys(&[Ctrl, Meta]), 0);
    assert_eq!(
        tracker.edges(&keys(&[Ctrl, Meta]), SETTLE_MS),
        vec![Edge::Down(Bind::PushToTalk)]
    );
    assert_eq!(tracker.edges(&keys(&[Ctrl, Meta, Char('D')]), SETTLE_MS + 1), vec![]);
    assert_eq!(tracker.down(), vec![Bind::PushToTalk]);
    assert_eq!(
        tracker.edges(&keys(&[]), 2100),
        vec![Edge::Up(Bind::PushToTalk), Edge::Released]
    );
}

#[test]
fn extra_keys_must_belong_to_a_single_extension() {
    let mut tracker = fresh(&windows());
    assert!(tracker.edges(&keys(&[Ctrl, Meta, Space, Alt]), 0).is_empty());
    assert_eq!(
        tracker.edges(&keys(&[Ctrl, Meta, Space]), 50),
        vec![Edge::Down(Bind::HandsFree)]
    );
}

#[test]
fn right_shift_only() {
    let mut tracker = fresh(&right_shift());
    // Left Shift is for typing.
    assert_eq!(tracker.edges(&keys(&[LeftShift]), 0), vec![]);
    assert!(!tracker.settling());
    assert_eq!(tracker.edges(&keys(&[LeftShift]), 1000), vec![]);
    tracker.edges(&keys(&[]), 1100);
    // Right Shift held alone dictates.
    tracker.edges(&keys(&[RightShift]), 2000);
    assert_eq!(
        tracker.edges(&keys(&[RightShift]), 2000 + SETTLE_MS),
        vec![Edge::Down(Bind::PushToTalk)]
    );
    assert_eq!(
        tracker.edges(&keys(&[]), 5000),
        vec![Edge::Up(Bind::PushToTalk), Edge::Released]
    );
    // Both Shift keys together are not the shortcut.
    assert_eq!(tracker.edges(&keys(&[LeftShift, RightShift]), 6000), vec![]);
    assert_eq!(tracker.edges(&keys(&[RightShift]), 7000), vec![]);
    tracker.edges(&keys(&[]), 7100);
}

#[test]
fn typing_with_right_shift_never_dictates() {
    let mut tracker = fresh(&right_shift());
    // A capital letter: the letter follows within the settling time.
    assert_eq!(tracker.edges(&keys(&[RightShift]), 0), vec![]);
    assert_eq!(tracker.edges(&keys(&[RightShift, Char('A')]), 80), vec![]);
    assert_eq!(tracker.edges(&keys(&[RightShift]), 150), vec![]);
    // More capitals while Shift stays down.
    assert_eq!(tracker.edges(&keys(&[RightShift]), 600), vec![]);
    assert_eq!(tracker.edges(&keys(&[RightShift, Char('B')]), 700), vec![]);
    assert_eq!(tracker.edges(&keys(&[]), 800), vec![Edge::Released]);
    // Shift held alone past the settling time is dictation, even if a
    // letter follows.
    tracker.edges(&keys(&[RightShift]), 1000);
    assert_eq!(
        tracker.edges(&keys(&[RightShift]), 1000 + SETTLE_MS),
        vec![Edge::Down(Bind::PushToTalk)]
    );
    assert_eq!(tracker.edges(&keys(&[RightShift, Char('C')]), 1250), vec![]);
    assert_eq!(
        tracker.edges(&keys(&[]), 1300),
        vec![Edge::Up(Bind::PushToTalk), Edge::Released]
    );
    // Alt+Shift+Z with the right Shift pastes and does not dictate.
    assert_eq!(
        tracker.edges(&keys(&[LeftAlt, RightShift, Char('Z')]), 2000),
        vec![Edge::Down(Bind::PasteLast)]
    );
}

#[test]
fn double_tap_right_shift() {
    let mut tracker = fresh(&right_shift());
    let tap = vec![Edge::Down(Bind::PushToTalk), Edge::Up(Bind::PushToTalk), Edge::Released];
    tracker.edges(&keys(&[RightShift]), 0);
    assert_eq!(tracker.edges(&keys(&[]), 90), tap);
    tracker.edges(&keys(&[RightShift]), 200);
    assert_eq!(tracker.edges(&keys(&[]), 290), tap);
}

#[test]
fn keys_held_when_shortcuts_change_wait_to_be_let_go() {
    let mut tracker = Tracker::new(&right_shift()).unwrap();
    assert_eq!(tracker.edges(&keys(&[RightShift]), 0), vec![]);
    assert_eq!(tracker.edges(&keys(&[RightShift]), 1000), vec![]);
    assert_eq!(tracker.edges(&keys(&[]), 1100), vec![Edge::Released]);
    tracker.edges(&keys(&[RightShift]), 2000);
    assert!(tracker.settling());
    // Recording a shortcut in Settings ends with Right Shift still down.
    assert_eq!(tracker.down(), vec![]);
    tracker.hold_off();
    assert!(!tracker.settling());
    assert_eq!(tracker.edges(&keys(&[RightShift]), 3000), vec![]);
    tracker.edges(&keys(&[]), 3100);
    tracker.edges(&keys(&[RightShift]), 4000);
    assert_eq!(
        tracker.edges(&keys(&[RightShift]), 4000 + SETTLE_MS),
        vec![Edge::Down(Bind::PushToTalk)]
    );
    assert_eq!(tracker.down(), vec![Bind::PushToTalk]);
}

#[test]
fn a_plain_shortcut_extends_one_side() {
    let mut tracker = fresh(&Hotkeys {
        hands_free: "Shift+Space".into(),
        ..right_shift()
    });
    tracker.edges(&keys(&[RightShift]), 0);
    assert_eq!(
        tracker.edges(&keys(&[RightShift, Space]), 50),
        vec![Edge::Down(Bind::PushToTalk), Edge::Down(Bind::HandsFree)]
    );
    // Letting go of Shift first is the end of the press, not typing.
    assert_eq!(
        tracker.edges(&keys(&[Space]), 150),
        vec![Edge::Up(Bind::PushToTalk), Edge::Up(Bind::HandsFree)]
    );
}

#[test]
fn letting_go_as_a_letter_goes_down_once_settled_ends_the_dictation() {
    let mut tracker = fresh(&right_shift());
    tracker.edges(&keys(&[RightShift]), 0);
    tracker.edges(&keys(&[RightShift]), SETTLE_MS);
    assert_eq!(
        tracker.edges(&keys(&[Char('A')]), SETTLE_MS + 1),
        vec![Edge::Up(Bind::PushToTalk)]
    );
}

#[test]
fn letting_go_as_a_letter_goes_down_is_typing() {
    let mut tracker = fresh(&right_shift());
    tracker.edges(&keys(&[RightShift]), 0);
    assert_eq!(tracker.edges(&keys(&[Char('A')]), 60), vec![]);
    assert_eq!(tracker.edges(&keys(&[]), 120), vec![Edge::Released]);
}

fn double_right_shift() -> Hotkeys {
    Hotkeys {
        hands_free: "Right Shift x2".into(),
        ..windows()
    }
}

#[test]
fn parses_a_double_tap() {
    for text in ["Right Shift x2", " right shift X2 ", "Right Shift  x2"] {
        let shortcut = Shortcut::parse(text).unwrap();
        assert!(shortcut.double, "{text}");
        assert_eq!(shortcut.to_string(), "Right Shift x2", "{text}");
    }
    assert_eq!(Shortcut::parse("Ctrl+Win x2").unwrap().to_string(), "Ctrl+Meta x2");
    let single = Shortcut::parse("Alt+Shift+Z").unwrap();
    assert!(!single.double);
    assert_eq!(single.to_string(), "Alt+Shift+Z");
    assert_eq!(
        Shortcut::parse("Right Shiftx2").unwrap_err(),
        "Unknown key \"Right Shiftx2\""
    );
    assert_eq!(
        Shortcut::parse("Z x2").unwrap_err(),
        "A shortcut needs Ctrl, Alt, Shift or the Windows/Command key"
    );
    assert!(Bind::HandsFree.unsure(&double_right_shift()));
}

#[test]
fn a_double_tap_goes_down_on_its_second_press() {
    let mut tracker = fresh(&double_right_shift());
    assert_eq!(tracker.edges(&keys(&[RightShift]), 1000), vec![]);
    assert_eq!(tracker.edges(&keys(&[RightShift]), 1050), vec![]);
    assert_eq!(tracker.edges(&keys(&[]), 1090), vec![Edge::Released]);
    assert_eq!(tracker.edges(&keys(&[]), 1100), vec![]);
    assert_eq!(tracker.edges(&keys(&[RightShift]), 1300), vec![]);
    assert!(tracker.settling());
    assert_eq!(
        tracker.update(&keys(&[RightShift]), 1300 + SETTLE_MS),
        vec![(Edge::Down(Bind::HandsFree), 1300)]
    );
    assert_eq!(
        tracker.update(&keys(&[]), 3000),
        vec![(Edge::Up(Bind::HandsFree), 3000), (Edge::Released, 3000)]
    );
    tracker.edges(&keys(&[RightShift]), 4000);
    tracker.edges(&keys(&[]), 4080);
    tracker.edges(&keys(&[RightShift]), 4200);
    assert_eq!(
        tracker.update(&keys(&[]), 4280),
        vec![
            (Edge::Down(Bind::HandsFree), 4200),
            (Edge::Up(Bind::HandsFree), 4280),
            (Edge::Released, 4280)
        ]
    );
    tracker.edges(&keys(&[RightShift]), 4400);
    assert_eq!(tracker.edges(&keys(&[]), 4480), vec![Edge::Released]);
}

#[test]
fn only_two_quick_clean_taps_are_a_double_tap() {
    let mut tracker = fresh(&double_right_shift());
    let second_tap = |tracker: &mut Tracker, at: u64| {
        tracker.edges(&keys(&[RightShift]), at);
        tracker.edges(&keys(&[]), at + 80)
    };
    tracker.edges(&keys(&[RightShift]), 0);
    tracker.edges(&keys(&[]), TAP_MS);
    assert_eq!(second_tap(&mut tracker, TAP_MS + 100), vec![Edge::Released]);
    tracker.edges(&keys(&[]), 2000);
    tracker.edges(&keys(&[RightShift]), 3000);
    tracker.edges(&keys(&[]), 3080);
    assert_eq!(second_tap(&mut tracker, 3080 + TAP_MS), vec![Edge::Released]);
    assert_eq!(
        second_tap(&mut tracker, 3080 + TAP_MS + 200),
        vec![Edge::Down(Bind::HandsFree), Edge::Up(Bind::HandsFree), Edge::Released]
    );
    tracker.edges(&keys(&[RightShift]), 5000);
    tracker.edges(&keys(&[RightShift, Char('A')]), 5050);
    tracker.edges(&keys(&[RightShift]), 5080);
    tracker.edges(&keys(&[]), 5100);
    assert_eq!(second_tap(&mut tracker, 5200), vec![Edge::Released]);
    tracker.edges(&keys(&[]), 6000);
    tracker.edges(&keys(&[RightShift]), 6100);
    tracker.edges(&keys(&[Char('A')]), 6150);
    tracker.edges(&keys(&[]), 6200);
    assert_eq!(second_tap(&mut tracker, 6300), vec![Edge::Released]);
    tracker.edges(&keys(&[]), 7000);
    tracker.edges(&keys(&[RightShift]), 7100);
    tracker.edges(&keys(&[]), 7180);
    tracker.edges(&keys(&[RightShift]), 7300);
    assert_eq!(tracker.edges(&keys(&[RightShift, Char('A')]), 7350), vec![]);
    assert_eq!(tracker.edges(&keys(&[]), 7400), vec![Edge::Released]);
}

#[test]
fn a_double_tap_of_the_push_to_talk_key_is_not_also_a_press_of_it() {
    let mut tracker = fresh(&Hotkeys {
        push_to_talk: "Right Shift".into(),
        ..double_right_shift()
    });
    tracker.edges(&keys(&[RightShift]), 0);
    assert_eq!(
        tracker.edges(&keys(&[]), 80),
        vec![Edge::Down(Bind::PushToTalk), Edge::Up(Bind::PushToTalk), Edge::Released]
    );
    tracker.edges(&keys(&[RightShift]), 200);
    assert_eq!(
        tracker.edges(&keys(&[RightShift]), 200 + SETTLE_MS),
        vec![Edge::Down(Bind::HandsFree)]
    );
    assert_eq!(
        tracker.edges(&keys(&[]), 2000),
        vec![Edge::Up(Bind::HandsFree), Edge::Released]
    );
    tracker.edges(&keys(&[RightShift]), 3000);
    assert_eq!(
        tracker.edges(&keys(&[RightShift]), 3000 + SETTLE_MS),
        vec![Edge::Down(Bind::PushToTalk)]
    );
}

#[test]
fn typing_between_the_taps_is_not_a_double_tap() {
    let mut tracker = fresh(&double_right_shift());
    tracker.edges(&keys(&[RightShift]), 0);
    tracker.edges(&keys(&[]), 80);
    tracker.edges(&keys(&[Char('A')]), 100);
    tracker.edges(&keys(&[]), 120);
    tracker.edges(&keys(&[RightShift]), 200);
    assert_eq!(tracker.edges(&keys(&[]), 280), vec![Edge::Released]);
}

#[test]
fn a_rejected_second_tap_leaves_other_shortcuts_alone() {
    let mut tracker = fresh(&double_right_shift());
    tracker.edges(&keys(&[RightShift]), 0);
    tracker.edges(&keys(&[]), 80);
    assert_eq!(
        tracker.edges(&keys(&[LeftAlt, RightShift, Char('Z')]), 200),
        vec![Edge::Down(Bind::PasteLast)]
    );
}

#[test]
fn holding_off_forgets_a_first_tap() {
    let mut tracker = fresh(&double_right_shift());
    tracker.edges(&keys(&[RightShift]), 0);
    tracker.edges(&keys(&[]), 80);
    tracker.hold_off();
    tracker.edges(&keys(&[]), 90);
    tracker.edges(&keys(&[RightShift]), 200);
    assert_eq!(tracker.edges(&keys(&[]), 280), vec![Edge::Released]);
}

#[test]
fn unsure_means_modifiers_only() {
    let hotkeys = right_shift();
    assert!(Bind::PushToTalk.unsure(&hotkeys));
    assert!(Bind::Command.unsure(&hotkeys));
    assert!(!Bind::HandsFree.unsure(&hotkeys));
    assert!(!Bind::PasteLast.unsure(&hotkeys));
    assert!(!Bind::Cancel.unsure(&hotkeys));
    assert!(!Bind::CopyLast.unsure(&hotkeys));
}
