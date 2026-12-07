use crate::fakes::rig;
use speechify_application::shortcuts::Bind;

fn sounds(log: Vec<String>) -> Vec<String> {
    log.into_iter()
        .filter(|entry| entry.starts_with("chime") || entry.starts_with("mute"))
        .collect()
}

#[test]
fn a_dictation_chimes_when_it_starts_and_when_it_stops() {
    let mut rig = rig(&["hello"]);
    rig.dictate();
    assert_eq!(sounds(rig.log()), ["chime:Start", "chime:Stop"]);
}

#[test]
fn a_failure_chimes_an_error() {
    let mut rig = rig(&[]);
    rig.app.engines.broken = Some("broken".into());
    rig.dictate();
    assert_eq!(sounds(rig.log()), ["chime:Start", "chime:Stop", "chime:Error"]);
}

#[test]
fn a_microphone_failure_chimes_an_error_even_with_sounds_off() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.sounds = false);
    rig.desk().mic_error = Some("No microphone".into());
    rig.press(Bind::PushToTalk);
    assert_eq!(sounds(rig.log()), ["chime:Error"]);
}

#[test]
fn other_sounds_are_muted_for_the_recording_and_unmuted_once() {
    let mut rig = rig(&["hello"]);
    rig.set(|settings| settings.mute_while_dictating = true);
    rig.dictate();
    assert_eq!(
        sounds(rig.log()),
        ["mute:true", "chime:Start", "mute:false", "chime:Stop"]
    );
}
