use crate::fakes::{listening, rig};
use speechify_application::services::Bar;
use speechify_application::shortcuts::{Bind, SETTLE_MS};

#[test]
fn a_modifier_only_press_shows_the_bar_once_it_settles() {
    let mut rig = rig(&[]);
    rig.press(Bind::PushToTalk);
    assert!(rig.bars().is_empty());
    rig.wait(SETTLE_MS);
    rig.tick();
    assert_eq!(rig.bars(), [listening(false, false)]);
}

#[test]
fn a_shortcut_with_an_ordinary_key_shows_the_bar_at_once() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.hotkeys.push_to_talk = "Ctrl+Space".into());
    rig.press(Bind::PushToTalk);
    assert_eq!(rig.bars(), [listening(false, false)]);
    assert_eq!(rig.log(), ["start:", "chime:Start"]);
}

#[test]
fn the_bar_shows_a_command_and_a_switch_to_command() {
    let mut rig = rig(&[]);
    rig.press(Bind::Command);
    rig.wait(SETTLE_MS);
    rig.tick();
    assert_eq!(rig.bars(), [listening(true, false)]);

    let mut rig = crate::fakes::rig(&[]);
    rig.press(Bind::PushToTalk);
    rig.wait(SETTLE_MS);
    rig.tick();
    rig.press(Bind::Command);
    assert_eq!(rig.bars(), [listening(false, false), listening(true, false)]);
}

#[test]
fn the_bar_shows_hands_free_once_locked() {
    let mut rig = rig(&[]);
    rig.press(Bind::PushToTalk);
    rig.wait(SETTLE_MS);
    rig.tick();
    rig.press(Bind::HandsFree);
    assert_eq!(rig.bars(), [listening(false, false), listening(false, true)]);
}

#[test]
fn hands_free_from_idle_chimes_and_shows_the_bar_at_once() {
    let mut rig = rig(&[]);
    rig.press(Bind::HandsFree);
    assert_eq!(rig.log(), ["start:", "chime:Start"]);
    assert_eq!(rig.bars(), [listening(false, true)]);
}

#[test]
fn a_tap_stays_quiet_and_a_double_tap_shows_hands_free_at_once() {
    let mut rig = rig(&[]);
    rig.press(Bind::PushToTalk);
    rig.release(Bind::PushToTalk);
    rig.wait(SETTLE_MS);
    rig.tick();
    assert_eq!(rig.log(), ["start:"]);
    assert!(rig.bars().is_empty());
    rig.press(Bind::PushToTalk);
    assert_eq!(rig.log(), ["start:", "chime:Start"]);
    assert_eq!(rig.bars(), [listening(false, true)]);
}

#[test]
fn a_lone_tap_ends_without_a_sound_or_a_trace() {
    let mut rig = rig(&[]);
    rig.press(Bind::PushToTalk);
    rig.release(Bind::PushToTalk);
    rig.wait(2000);
    rig.tick();
    assert_eq!(rig.log(), ["start:", "stop"]);
    assert_eq!(rig.bars(), [Bar::Idle]);
    assert!(rig.attempts().is_empty());
    assert!(rig.app.is_idle());
}
