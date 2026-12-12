use crate::fakes::{listening, rig};
use speechify_application::dictation::Event;
use speechify_application::shortcuts::{Bind, SETTLE_MS};
use speechify_core::llm::Scripted;

#[test]
fn a_command_rewrites_the_selection_and_is_kept_as_a_command() {
    let mut rig = rig(&["make it formal"]);
    rig.desk().selected = "hey whats up".into();
    rig.app.engines.llm = Some(Scripted::new(vec![Ok("Hello, how are you?".into())]));
    rig.press(Bind::Command);
    rig.wait(SETTLE_MS);
    rig.tick();
    assert_eq!(rig.last_bar(), listening(true, false));
    rig.wait(1500);
    rig.release(Bind::Command);
    assert_eq!(rig.pasted(), ["Hello, how are you?"]);
    let seen = rig.app.engines.llm.as_ref().unwrap().seen.borrow().clone();
    assert!(seen[0].1.contains("hey whats up"));
    assert!(seen[0].1.contains("make it formal"));
    let saved = rig.last();
    assert!(saved.command);
    assert_eq!(saved.raw, "make it formal");
}

#[test]
fn switching_to_a_command_mid_dictation_treats_the_words_as_a_command() {
    let mut rig = rig(&["make it shorter"]);
    rig.app.engines.llm = Some(Scripted::new(vec![Ok("Shorter.".into())]));
    rig.press(Bind::PushToTalk);
    rig.wait(300);
    rig.press(Bind::Command);
    rig.wait(1500);
    rig.release(Bind::PushToTalk);
    assert_eq!(rig.pasted(), ["Shorter."]);
    assert!(rig.last().command);
}

#[test]
fn a_command_that_fails_can_be_retried_with_the_same_selection() {
    let mut rig = rig(&["make it formal", "make it formal"]);
    rig.desk().selected = "the original selection".into();
    rig.app.engines.llm = Some(Scripted::new(vec![
        Err("server unavailable".into()),
        Ok("Original selection, formally.".into()),
    ]));
    rig.press(Bind::Command);
    rig.wait(1500);
    rig.release(Bind::Command);
    assert!(rig.pasted().is_empty());
    rig.desk().selected = "something else".into();
    rig.app.handle(Event::Undo);
    assert_eq!(rig.pasted(), ["Original selection, formally."]);
}
