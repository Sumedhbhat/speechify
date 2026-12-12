use crate::fakes::{notice, rig};
use speechify_application::shortcuts::Bind;

#[test]
fn with_no_history_there_is_nothing_to_copy() {
    let mut rig = rig(&[]);
    rig.tap(Bind::CopyLast);
    assert_eq!(rig.bars(), [notice("Nothing to copy yet", false, false)]);
    assert!(rig.log().is_empty());
}

#[test]
fn the_last_dictation_is_copied_and_the_bar_says_so() {
    let mut rig = rig(&["first words spoken here"]);
    rig.dictate();
    rig.tap(Bind::CopyLast);
    assert_eq!(rig.last_log(), "copy:First words spoken here.");
    assert_eq!(rig.last_bar(), notice("Copied your last dictation", false, false));
}

#[test]
fn the_corrected_text_is_copied_when_the_user_edited_it() {
    let mut rig = rig(&["see you at for"]);
    rig.dictate();
    rig.library.edit_dictation(rig.last().id, "See you at four.").unwrap();
    rig.tap(Bind::CopyLast);
    assert_eq!(rig.last_log(), "copy:See you at four.");
}

#[test]
fn a_clipboard_that_refuses_shows_its_error() {
    let mut rig = rig(&["first words spoken here"]);
    rig.dictate();
    rig.desk().copy_error = Some("The clipboard is busy".into());
    rig.tap(Bind::CopyLast);
    assert_eq!(rig.last_bar(), notice("The clipboard is busy", true, false));
}

#[test]
fn copy_last_is_ignored_while_recording() {
    let mut rig = rig(&["first words spoken here"]);
    rig.dictate();
    rig.press(Bind::HandsFree);
    rig.tap(Bind::CopyLast);
    assert!(!rig.log().iter().any(|entry| entry.starts_with("copy")));
}
