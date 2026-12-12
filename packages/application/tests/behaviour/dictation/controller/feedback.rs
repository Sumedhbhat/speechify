use crate::fakes::{listening, rig};
use speechify_application::dictation::Event;
use speechify_application::services::Bar;
use speechify_application::shortcuts::{Bind, SETTLE_MS};

#[test]
fn a_modifier_only_press_handled_late_chimes_as_soon_as_it_is_handled() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.mute_while_dictating = true);
    rig.wait(1000);
    rig.app.handle_with_input_age(Event::Down(Bind::PushToTalk), SETTLE_MS);
    assert_eq!(rig.log(), ["start:", "mute:true", "chime:Start"]);
    assert_eq!(rig.bars(), [listening(false, false)]);
}

#[test]
fn a_modifier_only_hands_free_press_chimes_once_it_settles() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.hotkeys.hands_free = "Right Ctrl".into());
    rig.press(Bind::HandsFree);
    rig.release(Bind::HandsFree);
    rig.wait(SETTLE_MS - 1);
    rig.tick();
    assert_eq!(rig.log(), ["start:"]);
    rig.wait(1);
    rig.tick();
    assert_eq!(rig.log(), ["start:", "chime:Start"]);
    assert_eq!(rig.last_bar(), listening(false, true));
}

#[test]
fn other_sounds_are_muted_while_dictating_and_back_after() {
    let mut rig = rig(&["quiet please"]);
    rig.set(|settings| {
        settings.mute_while_dictating = true;
        settings.sounds = false;
    });
    rig.dictate();
    assert_eq!(
        rig.log(),
        ["start:", "mute:true", "stop", "mute:false", "paste:Quiet please "]
    );
}

#[test]
fn sounds_are_unmuted_when_a_recording_is_cancelled() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.mute_while_dictating = true);
    rig.press(Bind::HandsFree);
    rig.wait(1000);
    rig.press(Bind::Cancel);
    assert_eq!(rig.log(), ["start:", "mute:true", "chime:Start", "stop", "mute:false"]);
}

#[test]
fn a_tap_that_is_dropped_never_mutes_or_chimes() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.mute_while_dictating = true);
    rig.press(Bind::PushToTalk);
    rig.release(Bind::PushToTalk);
    rig.wait(2000);
    rig.tick();
    assert_eq!(rig.log(), ["start:", "stop"]);
    assert_eq!(rig.bars(), [Bar::Idle]);
}

#[test]
fn with_sounds_off_nothing_chimes() {
    let mut rig = rig(&["no chimes here"]);
    rig.set(|settings| settings.sounds = false);
    rig.press(Bind::HandsFree);
    rig.wait(2000);
    rig.press(Bind::HandsFree);
    assert!(!rig.log().iter().any(|entry| entry.starts_with("chime")));
}
