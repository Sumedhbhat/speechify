use crate::fakes::{card, listening, notice, rig};
use speechify_application::dictation::Event;
use speechify_application::services::{Bar, Focus};
use speechify_application::shortcuts::Bind;
use speechify_core::asr::Fixed;
use speechify_core::store::{Ending, Outcome};

#[test]
fn hold_speak_and_release_pastes_records_and_shows_the_words() {
    let mut rig = rig(&["hello team the build is green"]);
    rig.dictate();
    assert_eq!(rig.pasted(), ["Hello team the build is green. "]);
    assert_eq!(rig.last_bar(), Bar::Done { words: 6 });
    let saved = rig.last();
    assert_eq!(
        (saved.text.as_str(), saved.outcome),
        ("Hello team the build is green.", Outcome::Pasted)
    );
    assert_eq!(rig.library.history("build", 10, 0).unwrap().len(), 1);
    assert_eq!(rig.library.insights().unwrap().words, 6);
    assert_eq!(
        rig.library.recording(saved.id).unwrap(),
        None,
        "the fake platform writes no files"
    );
}

#[test]
fn a_tap_then_a_press_locks_and_the_next_press_ends_it() {
    let mut rig = rig(&["locked words"]);
    rig.press(Bind::PushToTalk);
    rig.wait(100);
    rig.release(Bind::PushToTalk);
    rig.wait(200);
    rig.press(Bind::PushToTalk);
    assert_eq!(rig.last_bar(), listening(false, true));
    rig.wait(100);
    rig.release(Bind::PushToTalk);
    rig.wait(10_000);
    rig.tick();
    assert!(rig.pasted().is_empty());
    rig.press(Bind::PushToTalk);
    assert_eq!(rig.pasted(), ["Locked words "]);
    rig.release(Bind::PushToTalk);
    rig.wait(100);
    rig.press(Bind::PushToTalk);
    assert!(rig.app.is_idle(), "the press that stopped it does not start another");
}

#[test]
fn a_third_quick_press_cancels_and_undo_brings_the_words_back() {
    let mut rig = rig(&["almost lost"]);
    for wait in [100, 100, 100] {
        rig.press(Bind::PushToTalk);
        rig.wait(wait);
        rig.release(Bind::PushToTalk);
        rig.wait(wait);
    }
    assert!(rig.bars().contains(&notice("Dictation cancelled", false, true)));
    rig.app.handle(Event::Undo);
    assert_eq!(rig.pasted(), ["Almost lost "]);
}

#[test]
fn cancel_then_undo_turns_the_cancelled_attempt_into_a_dictation() {
    let mut rig = rig(&["this was nearly lost"]);
    rig.press(Bind::PushToTalk);
    rig.wait(900);
    rig.tick();
    rig.press(Bind::Cancel);
    assert_eq!(rig.attempts()[0].ending, Ending::Cancelled);
    assert!(rig.history().is_empty());
    rig.app.handle(Event::Undo);
    assert_eq!(rig.history().len(), 1);
    assert_eq!(rig.attempts().len(), 1);
}

#[test]
fn a_failure_then_undo_once_the_model_is_ready_delivers_the_text() {
    let mut rig = rig(&[]);
    rig.app.engines.broken = Some("The speech model is still downloading".into());
    rig.dictate();
    assert_eq!(rig.attempts()[0].ending, Ending::Failed);
    rig.app.engines.broken = None;
    rig.app.engines.asr = Fixed::new(&["now it works fine"]);
    rig.app.handle(Event::Undo);
    assert_eq!(rig.pasted(), ["Now it works fine. "]);
    assert_eq!(rig.last_bar(), Bar::Done { words: 4 });
}

#[test]
fn text_for_a_place_without_a_text_box_can_be_pasted_later() {
    let mut rig = rig(&["note to self buy milk"]);
    rig.desk().focus = Focus::NotEditable;
    rig.dictate();
    assert_eq!(
        rig.last_bar(),
        card("Note to self buy milk.", "Select a text box first, then dictate")
    );
    assert_eq!(rig.library.insights().unwrap().dictations, 1);
    rig.desk().focus = Focus::Editable;
    rig.tap(Bind::PasteLast);
    assert_eq!(rig.pasted(), ["Note to self buy milk."]);
    assert_eq!(rig.last().outcome, Outcome::Pasted);
}

#[test]
fn a_failed_paste_keeps_the_dictation_as_copied_and_copy_last_still_works() {
    let mut rig = rig(&["second try works"]);
    rig.desk().paste_error = Some("The clipboard is busy".into());
    rig.dictate();
    assert_eq!(rig.last_bar(), card("Second try works.", "The clipboard is busy"));
    assert_eq!(rig.last().outcome, Outcome::Copied);
    rig.tap(Bind::CopyLast);
    assert_eq!(rig.last_log(), "copy:Second try works.");
}

#[test]
fn an_edit_in_history_is_what_paste_last_delivers() {
    let mut rig = rig(&["send it to sumit"]);
    rig.dictate();
    rig.library.edit_dictation(rig.last().id, "Send it to Sumedh.").unwrap();
    assert_eq!(rig.last().edited.as_deref(), Some("Send it to Sumedh."));
    rig.tap(Bind::PasteLast);
    assert_eq!(rig.pasted().last().unwrap(), "Send it to Sumedh.");
}

#[test]
fn snippets_and_dictionary_words_from_the_library_shape_the_next_dictation() {
    let mut rig = rig(&["email me at my email about tory"]);
    rig.library.save_snippet(None, "my email", "me@example.com").unwrap();
    rig.library.add_word("tory", "Tauri").unwrap();
    rig.dictate();
    let pasted = rig.pasted()[0].clone();
    assert!(pasted.contains("me@example.com"), "{pasted}");
    assert!(pasted.contains("Tauri"), "{pasted}");
}
