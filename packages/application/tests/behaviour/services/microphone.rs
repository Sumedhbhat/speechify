use crate::fakes::{notice, paused_speech, rig};
use speechify_application::shortcuts::Bind;

#[test]
fn capture_starts_on_the_chosen_microphone_and_stops_once_per_recording() {
    let mut rig = rig(&["one", "two"]);
    rig.set(|settings| settings.microphone = "Headset".into());
    rig.dictate();
    rig.dictate();
    let log = rig.log();
    assert_eq!(log.iter().filter(|entry| *entry == "start:Headset").count(), 2);
    assert_eq!(log.iter().filter(|entry| *entry == "stop").count(), 2);
}

#[test]
fn what_capture_returns_when_stopped_is_what_gets_transcribed() {
    let mut rig = rig(&["spoken"]);
    rig.desk().audio = vec![0.0; 32_000];
    rig.dictate();
    assert_eq!(
        rig.last_bar(),
        notice("No speech heard. Is your microphone muted?", true, false)
    );
    assert!(rig.app.engines.asr.heard.is_empty());
}

#[test]
fn audio_so_far_is_read_from_where_the_last_piece_ended() {
    let mut rig = rig(&["first part", "second part", "rest"]);
    rig.app.engines.asr.detects = true;
    rig.desk().audio = paused_speech();
    rig.press(Bind::PushToTalk);
    rig.wait(5000);
    rig.tick();
    rig.tick();
    let reads = rig.desk().recorded_from.clone();
    assert_eq!(reads[0], 0);
    assert!(reads[1] > 0 && reads[1] < paused_speech().len());
}

#[test]
fn audio_so_far_is_not_read_when_not_recording() {
    let mut rig = rig(&[]);
    rig.tick();
    assert!(rig.desk().recorded_from.is_empty());
}

#[test]
fn a_microphone_that_fails_to_start_is_reported() {
    let mut rig = rig(&[]);
    rig.desk().mic_error = Some("Microphone is in use".into());
    rig.press(Bind::HandsFree);
    assert_eq!(rig.last_bar(), notice("Microphone is in use", true, false));
    assert!(!rig.log().contains(&"stop".to_string()));
}
