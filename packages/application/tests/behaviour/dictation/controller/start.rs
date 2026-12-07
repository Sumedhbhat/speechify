use crate::fakes::{notice, rig, target};
use speechify_application::shortcuts::Bind;
use speechify_core::llm::Scripted;

#[test]
fn starting_records_from_the_chosen_microphone_and_warms_the_models() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.microphone = "USB Mic".into());
    rig.press(Bind::PushToTalk);
    assert_eq!(rig.log(), ["start:USB Mic"]);
    assert_eq!(rig.app.engines.warmed.len(), 1);
    assert!(!rig.app.is_idle());
}

#[test]
fn a_microphone_that_will_not_start_says_why_and_stays_idle() {
    let mut rig = rig(&[]);
    rig.desk().mic_error = Some("No microphone found".into());
    rig.press(Bind::PushToTalk);
    assert_eq!(rig.log(), ["start:", "chime:Error"]);
    assert_eq!(rig.bars(), [notice("No microphone found", true, false)]);
    assert!(rig.app.is_idle());
    assert!(rig.app.engines.warmed.is_empty());
    rig.desk().mic_error = None;
    rig.wait(100);
    rig.press(Bind::PushToTalk);
    assert!(!rig.app.is_idle());
}

#[test]
fn the_destination_is_the_app_focused_when_recording_starts() {
    let mut rig = rig(&["for the record"]);
    rig.desk().target = target("Notes", "notes.exe", "plan");
    rig.press(Bind::PushToTalk);
    rig.desk().target = target("Notes", "notes.exe", "another note");
    rig.wait(2000);
    rig.release(Bind::PushToTalk);
    assert_eq!(rig.last().app, "Notes");
    assert_eq!(rig.last().title, "plan");
}

#[test]
fn the_models_are_warmed_without_cleanup_while_cleanup_is_cooling_down() {
    let raw = "please send the report to the team tomorrow";
    let mut rig = rig(&[raw, raw]);
    rig.set(|settings| settings.rewrite.enabled = true);
    rig.app.engines.llm = Some(Scripted::new(vec![Err("timeout".into()), Err("timeout".into())]));
    rig.dictate();
    rig.dictate();
    assert!(rig.app.rewrite_retry_at_ms().is_some());
    rig.press(Bind::PushToTalk);
    let warmed: Vec<bool> = rig.app.engines.warmed.iter().map(|s| s.rewrite.enabled).collect();
    assert_eq!(warmed, [true, true, false]);
}
