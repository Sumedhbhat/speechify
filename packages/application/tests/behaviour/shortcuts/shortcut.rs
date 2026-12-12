use super::*;

#[test]
fn a_shortcut_can_ask_for_a_double_tap() {
    for text in ["Right Shift x2", " right shift X2 ", "Right Shift  x2"] {
        assert_eq!(Shortcut::parse(text).unwrap().to_string(), "Right Shift x2", "{text}");
    }
    assert_eq!(Shortcut::parse("Ctrl+Win x2").unwrap().to_string(), "Ctrl+Meta x2");
}

#[test]
fn a_shortcut_without_x2_is_a_single_press() {
    assert_eq!(Shortcut::parse("Alt+Shift+Z").unwrap().to_string(), "Alt+Shift+Z");
    assert_ne!(
        Shortcut::parse("Right Shift").unwrap(),
        Shortcut::parse("Right Shift x2").unwrap()
    );
}

#[test]
fn x2_must_be_set_apart_from_the_keys() {
    assert_eq!(
        Shortcut::parse("Right Shiftx2").unwrap_err(),
        "Unknown key \"Right Shiftx2\""
    );
}

#[test]
fn a_double_tap_still_needs_a_usable_chord() {
    assert_eq!(
        Shortcut::parse("Z x2").unwrap_err(),
        "A shortcut needs Ctrl, Alt, Shift or the Windows/Command key"
    );
}
