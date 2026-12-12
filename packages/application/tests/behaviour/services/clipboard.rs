use crate::fakes::{notice, rig};
use speechify_application::shortcuts::Bind;

#[test]
fn the_clipboard_is_used_only_to_copy_the_last_dictation() {
    let mut rig = rig(&["copy me later"]);
    rig.dictate();
    assert!(!rig.log().iter().any(|entry| entry.starts_with("copy:")));
    rig.tap(Bind::CopyLast);
    assert_eq!(rig.last_log(), "copy:Copy me later.");
}

#[test]
fn a_clipboard_error_is_shown_as_an_error() {
    let mut rig = rig(&["copy me later"]);
    rig.dictate();
    rig.desk().copy_error = Some("Clipboard locked".into());
    rig.tap(Bind::CopyLast);
    assert_eq!(rig.last_bar(), notice("Clipboard locked", true, false));
}
