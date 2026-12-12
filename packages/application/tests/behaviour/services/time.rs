use crate::fakes::{rig, EPOCH};
use speechify_application::dictation::{LIMIT_MS, TAP_MS};
use speechify_application::shortcuts::Bind;

#[test]
fn dictations_are_stamped_with_the_wall_clock_and_its_time_zone() {
    let mut rig = rig(&["stamp me"]);
    rig.wait(60_000);
    rig.dictate();
    assert_eq!(rig.last().created_at, EPOCH + 62);
    assert_eq!(rig.last().offset_min, 330);
}

#[test]
fn how_long_a_key_is_held_is_measured_on_the_steady_clock() {
    let mut rig = rig(&["held long enough"]);
    rig.press(Bind::PushToTalk);
    rig.wait(TAP_MS - 1);
    rig.release(Bind::PushToTalk);
    assert!(rig.pasted().is_empty());
    assert!(!rig.app.is_idle());
}

#[test]
fn the_recording_limit_is_measured_on_the_steady_clock() {
    let mut rig = rig(&["a very long talk"]);
    rig.press(Bind::HandsFree);
    rig.wait(LIMIT_MS - 1);
    rig.tick();
    assert!(!rig.app.is_idle());
    rig.wait(1);
    rig.tick();
    assert!(rig.app.is_idle());
}
