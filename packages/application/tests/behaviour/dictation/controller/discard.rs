use crate::fakes::{notice, rig};
use speechify_application::dictation::Event;
use speechify_application::services::Bar;
use speechify_application::shortcuts::Bind;
use speechify_core::settings::Retention;
use speechify_core::store::Ending;
use speechify_core::trace::Stage;

#[test]
fn cancelling_stops_the_microphone_clears_the_bar_and_offers_undo() {
    let mut rig = rig(&[]);
    rig.press(Bind::HandsFree);
    rig.wait(900);
    rig.press(Bind::Cancel);
    assert_eq!(rig.log().last().unwrap(), "stop");
    assert_eq!(rig.bars()[1..], [Bar::Idle, notice("Dictation cancelled", false, true)]);
    assert!(rig.app.is_idle());
    assert!(rig.history().is_empty());
}

#[test]
fn a_cancelled_recording_is_noted_as_an_attempt() {
    let mut rig = rig(&[]);
    rig.press(Bind::PushToTalk);
    rig.wait(900);
    rig.app.handle(Event::BarCancel);
    let attempts = rig.attempts();
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0].ending, Ending::Cancelled);
    assert_eq!(attempts[0].duration_ms, 2000);
    assert_eq!(attempts[0].trace.last().unwrap().stage, Stage::Stop);
}

#[test]
fn nothing_is_noted_when_history_is_off() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.retention = Retention::Never);
    rig.press(Bind::PushToTalk);
    rig.wait(900);
    rig.press(Bind::Cancel);
    assert!(rig.attempts().is_empty());
}

#[test]
fn a_dropped_tap_is_not_noted_and_cannot_be_undone() {
    let mut rig = rig(&["never heard"]);
    rig.press(Bind::PushToTalk);
    rig.release(Bind::PushToTalk);
    rig.wait(2000);
    rig.tick();
    assert!(rig.attempts().is_empty());
    rig.app.handle(Event::Undo);
    assert!(rig.pasted().is_empty());
    assert!(rig.app.engines.asr.heard.is_empty());
}
