use super::*;

#[test]
fn shortcuts_that_would_get_in_the_way_of_typing_are_refused() {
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
fn a_key_named_twice_counts_once() {
    let chord = Chord::parse("Ctrl+Control+Space").unwrap();
    assert_eq!(chord.keys().len(), 2);
    assert_eq!(chord.to_string(), "Ctrl+Space");
}

#[test]
fn escape_caps_lock_and_function_keys_work_alone() {
    for alone in ["Escape", "Caps Lock", "F13"] {
        assert_eq!(Chord::parse(alone).unwrap().keys().len(), 1, "{alone}");
    }
}

#[test]
fn keys_are_shown_in_a_fixed_order() {
    assert_eq!(Chord::parse("Space+Meta+Ctrl").unwrap().to_string(), "Ctrl+Meta+Space");
}
