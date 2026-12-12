use super::*;

fn shown(text: &str) -> String {
    Chord::parse(text).unwrap().to_string()
}

#[test]
fn key_names_and_their_aliases_are_understood() {
    assert_eq!(shown("control + cmd + space"), "Ctrl+Meta+Space");
    assert_eq!(shown("Alt+Shift+z"), "Alt+Shift+Z");
    assert_eq!(shown("option+return"), "Alt+Enter");
    assert_eq!(shown("opt+enter"), "Alt+Enter");
    assert_eq!(shown("Shift+Tab"), "Shift+Tab");
    assert_eq!(shown("ctrl+super+7"), "Ctrl+Meta+7");
    assert_eq!(shown("windows+win+command"), "Meta");
    assert_eq!(shown("Esc"), "Escape");
    assert_eq!(shown("caps"), "CapsLock");
    assert_eq!(shown("caps lock"), "CapsLock");
}

#[test]
fn function_keys_go_from_f1_to_f24() {
    assert_eq!(shown("F1"), "F1");
    assert_eq!(shown("f24"), "F24");
    assert_eq!(Chord::parse("F25").unwrap_err(), "Unknown key \"F25\"");
    assert_eq!(Chord::parse("F0").unwrap_err(), "Unknown key \"F0\"");
    assert_eq!(Chord::parse("Fx").unwrap_err(), "Unknown key \"Fx\"");
}

#[test]
fn a_modifier_can_name_its_side() {
    for name in ["Right Shift", "rightshift", "right_shift", "right-shift"] {
        assert_eq!(shown(name), "Right Shift", "{name}");
    }
    assert_eq!(shown("left ctrl+right option"), "Left Ctrl+Right Alt");
    assert_eq!(shown("Left Cmd+Space"), "Left Meta+Space");
    assert_eq!(shown("Left Win"), "Left Meta");
    assert_eq!(shown("right meta"), "Right Meta");
    assert_eq!(shown("left shift"), "Left Shift");
    assert_eq!(shown("right ctrl"), "Right Ctrl");
    assert_eq!(shown("left alt"), "Left Alt");
}

#[test]
fn only_modifiers_have_sides() {
    assert_eq!(Chord::parse("Left Space").unwrap_err(), "Unknown key \"Left Space\"");
    assert_eq!(Chord::parse("Right").unwrap_err(), "Unknown key \"Right\"");
}

#[test]
fn keys_reported_by_the_keyboard_are_read_by_the_same_names() {
    assert_eq!(Key::from_name("Meta"), Meta);
    assert_eq!(Key::from_name("Right Shift"), RightShift);
    assert_eq!(Key::from_name("Left Alt"), LeftAlt);
    assert_eq!(Key::from_name("a"), Char('A'));
    assert_eq!(Key::from_name("F5"), Function(5));
    assert_eq!(Key::from_name("Other"), Other);
    assert_eq!(Key::from_name("Volume Up"), Other);
    for name in [
        "Left Ctrl",
        "Right Ctrl",
        "Left Alt",
        "Right Alt",
        "Left Shift",
        "Right Shift",
        "Left Meta",
        "Right Meta",
    ] {
        assert_eq!(shown(&format!("{name}+Space")), format!("{name}+Space"));
        assert!(Key::from_name(name).is_modifier(), "{name}");
    }
}

#[test]
fn only_ctrl_alt_shift_and_meta_are_modifiers() {
    for key in [Ctrl, Alt, Shift, Meta, LeftCtrl, RightAlt] {
        assert!(key.is_modifier(), "{key:?}");
    }
    for key in [Space, Escape, CapsLock, Enter, Tab, Char('A'), Function(1), Other] {
        assert!(!key.is_modifier(), "{key:?}");
    }
}
