use crate::fakes::{card, notice, rig, target};
use speechify_application::services::Focus;
use speechify_application::shortcuts::Bind;
use speechify_core::store::Outcome;

#[test]
fn with_no_history_there_is_nothing_to_paste() {
    let mut rig = rig(&[]);
    rig.tap(Bind::PasteLast);
    assert_eq!(rig.bars(), [notice("Nothing to paste yet", false, false)]);
    assert!(rig.pasted().is_empty());
}

#[test]
fn the_last_dictation_is_pasted_into_whatever_has_focus_now() {
    let mut rig = rig(&["note to self buy milk"]);
    rig.desk().focus = Focus::NotEditable;
    rig.dictate();
    assert_eq!(rig.last().outcome, Outcome::Copied);
    rig.desk().focus = Focus::Unknown;
    rig.desk().target = target("Notes", "notes.exe", "groceries");
    rig.tap(Bind::PasteLast);
    assert_eq!(rig.pasted(), ["Note to self buy milk."]);
    assert_eq!(rig.last().outcome, Outcome::Pasted);
}

#[test]
fn the_corrected_text_is_pasted_when_the_user_edited_it() {
    let mut rig = rig(&["see you at for"]);
    rig.dictate();
    rig.library.edit_dictation(rig.last().id, "See you at four.").unwrap();
    rig.tap(Bind::PasteLast);
    assert_eq!(rig.pasted().last().unwrap(), "See you at four.");
}

#[test]
fn a_paste_into_a_place_without_a_text_box_shows_the_text_instead() {
    let mut rig = rig(&["note to self buy milk"]);
    rig.desk().focus = Focus::NotEditable;
    rig.dictate();
    rig.tap(Bind::PasteLast);
    assert_eq!(
        rig.last_bar(),
        card("Note to self buy milk.", "Select a text box first, then dictate")
    );
    assert_eq!(rig.last().outcome, Outcome::Copied);
}

#[test]
fn paste_last_waits_for_the_keys_to_be_let_go() {
    let mut rig = rig(&["wait for it"]);
    rig.dictate();
    rig.press(Bind::PasteLast);
    assert_eq!(rig.pasted().len(), 1);
    rig.app.handle(speechify_application::dictation::Event::Released);
    assert_eq!(rig.pasted().len(), 2);
}
