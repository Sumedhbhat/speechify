use super::*;

#[test]
fn a_bind_is_modifier_only_when_its_configured_chord_is() {
    let hotkeys = right_shift();
    assert!(Bind::PushToTalk.is_modifier_only(&hotkeys));
    assert!(Bind::Command.is_modifier_only(&hotkeys));
    assert!(!Bind::HandsFree.is_modifier_only(&hotkeys));
    assert!(!Bind::PasteLast.is_modifier_only(&hotkeys));
    assert!(!Bind::Cancel.is_modifier_only(&hotkeys));
    assert!(!Bind::CopyLast.is_modifier_only(&hotkeys));
}

#[test]
fn a_double_tap_of_a_modifier_is_modifier_only() {
    assert!(Bind::HandsFree.is_modifier_only(&double_right_shift()));
}

#[test]
fn binds_are_saved_by_their_snake_case_names() {
    assert_eq!(serde_json::to_value(Bind::PushToTalk).unwrap(), "push_to_talk");
    assert_eq!(
        serde_json::from_value::<Bind>("copy_last".into()).unwrap(),
        Bind::CopyLast
    );
}
