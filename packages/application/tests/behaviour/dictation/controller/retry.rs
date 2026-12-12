use crate::fakes::rig;
use speechify_application::dictation::Event;
use speechify_application::shortcuts::Bind;
use speechify_core::asr::Fixed;
use speechify_core::llm::Scripted;

#[test]
fn undo_after_a_cancel_transcribes_the_kept_recording() {
    let mut rig = rig(&["this was nearly lost"]);
    rig.press(Bind::PushToTalk);
    rig.wait(900);
    rig.tick();
    rig.press(Bind::Cancel);
    rig.desk().audio = Vec::new();
    rig.app.handle(Event::Undo);
    assert_eq!(rig.pasted(), ["This was nearly lost. "]);
    assert!(rig.app.is_idle());
    assert_eq!(rig.last().text, "This was nearly lost.");
}

#[test]
fn undo_works_once() {
    let mut rig = rig(&["only once", "never twice"]);
    rig.press(Bind::HandsFree);
    rig.wait(900);
    rig.press(Bind::Cancel);
    rig.app.handle(Event::Undo);
    rig.app.handle(Event::Undo);
    assert_eq!(rig.pasted(), ["Only once "]);
}

#[test]
fn undo_after_a_failure_tries_the_same_recording_again() {
    let mut rig = rig(&[]);
    rig.app.engines.broken = Some("The speech model is still downloading".into());
    rig.dictate();
    assert!(rig.pasted().is_empty());
    rig.app.engines.broken = None;
    rig.app.engines.asr = Fixed::new(&["now it works fine"]);
    rig.app.handle(Event::Undo);
    assert_eq!(rig.pasted(), ["Now it works fine. "]);
}

#[test]
fn a_retried_command_uses_the_selection_it_was_given_first() {
    let mut rig = rig(&["make it formal", "make it formal"]);
    rig.desk().selected = "the original selection".into();
    rig.app.engines.llm = Some(Scripted::new(vec![
        Err("server unavailable".into()),
        Ok("Original selection, formally.".into()),
    ]));
    rig.press(Bind::Command);
    rig.wait(1500);
    rig.release(Bind::Command);
    rig.desk().selected = "different selected words".into();
    rig.app.handle(Event::Undo);
    let seen = rig.app.engines.llm.as_ref().unwrap().seen.borrow().clone();
    assert_eq!(seen.len(), 2);
    for (_, user) in &seen {
        assert!(user.contains("the original selection"));
        assert!(!user.contains("different selected words"));
    }
    assert_eq!(rig.desk().selection_reads, 1);
    assert_eq!(rig.last().text, "Original selection, formally.");
}

#[test]
fn a_cancelled_command_keeps_its_selection_for_undo() {
    let mut rig = rig(&["make it formal"]);
    rig.app.engines.llm = Some(Scripted::new(vec![Ok("Original selection, formally.".into())]));
    rig.desk().selected = "original selection".into();
    rig.press(Bind::Command);
    rig.wait(1000);
    rig.app.handle(Event::BarCancel);
    rig.desk().selected = String::new();
    rig.app.handle(Event::Undo);
    assert_eq!(rig.desk().selection_reads, 1);
    let seen = rig.app.engines.llm.as_ref().unwrap().seen.borrow().clone();
    assert!(seen[0].1.contains("original selection"));
    assert!(rig.last().command);
}
