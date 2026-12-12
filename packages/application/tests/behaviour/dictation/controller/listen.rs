use crate::fakes::{library, paused_speech, rig, rig_on, store, Rig};
use speechify_application::shortcuts::Bind;
use speechify_core::audio::tone;
use speechify_core::catalog;
use speechify_core::llm::Scripted;
use speechify_core::testing::dictation;

const LONG: &str = "so the plan for the launch is simple we finish the review on monday we fix whatever it finds on tuesday and wednesday and we ship on thursday morning if nothing else comes up before then and the build stays green.";

fn speaking(heard: &[&str]) -> Rig {
    let mut rig = rig(heard);
    rig.app.engines.asr.detects = true;
    rig.desk().audio = paused_speech();
    rig
}

fn after_a_slow_dictation(model: &str, heard: &[&str]) -> Rig {
    let library = library("slow-recogniser");
    let mut slow = dictation("an old one", "Slack", 1_800_000_000);
    slow.asr_ms = 30_000;
    slow.speech_model = model.into();
    store(&library).add_dictation(&slow).unwrap();
    let mut rig = rig_on(library, heard);
    rig.app.engines.asr.detects = true;
    rig.desk().audio = paused_speech();
    rig
}

fn first_pause(rig: &mut Rig) -> usize {
    rig.press(Bind::PushToTalk);
    rig.wait(5000);
    rig.tick();
    rig.app.engines.asr.heard.len()
}

fn local_model() -> String {
    format!("{}-Q8_0", catalog::dictation().id)
}

#[test]
fn speech_is_recognised_at_a_pause_while_the_user_is_still_talking() {
    let mut rig = speaking(&["first part", "and the second part"]);
    assert_eq!(first_pause(&mut rig), 1);
    assert_eq!(rig.app.engines.asr.heard[0].0, 4000 * 16 + 4800);
    rig.wait(2000);
    rig.release(Bind::PushToTalk);
    assert_eq!(rig.app.engines.asr.heard.len(), 2);
    assert_eq!(rig.app.engines.asr.heard[1].3, "first part");
    assert_eq!(rig.pasted(), ["First part and the second part. "]);
    assert_eq!(rig.last().speech_ms, 6000);
}

#[test]
fn nothing_is_recognised_between_ticks() {
    let mut rig = speaking(&["first part", "and the second part"]);
    rig.press(Bind::PushToTalk);
    rig.wait(5000);
    assert!(rig.app.engines.asr.heard.is_empty());
}

#[test]
fn long_dictations_are_cleaned_up_while_the_user_is_still_talking() {
    let mut rig = speaking(&[LONG, "and that is all for this week"]);
    rig.set(|settings| settings.rewrite.enabled = true);
    rig.app.engines.llm = Some(Scripted::new(vec![
        Ok("The plan is simple.".into()),
        Ok("That is all for this week.".into()),
    ]));
    first_pause(&mut rig);
    assert_eq!(rig.app.engines.llm_seen(), 1);
    rig.wait(2000);
    rig.release(Bind::PushToTalk);
    assert_eq!(rig.pasted(), ["The plan is simple. That is all for this week. "]);
}

#[test]
fn a_command_is_not_cleaned_up_while_the_user_is_still_talking() {
    let mut rig = speaking(&[LONG, "and that is all for this week"]);
    rig.set(|settings| settings.rewrite.enabled = true);
    rig.app.engines.llm = Some(Scripted::new(vec![Ok("Done.".into())]));
    rig.press(Bind::Command);
    rig.wait(5000);
    rig.tick();
    assert_eq!(rig.app.engines.asr.heard.len(), 1);
    assert_eq!(rig.app.engines.llm_seen(), 0);
}

#[test]
fn models_that_are_not_ready_yet_are_tried_again_on_the_next_tick() {
    let mut rig = speaking(&["first part", "all of it"]);
    rig.app.engines.broken = Some("loading".into());
    assert_eq!(first_pause(&mut rig), 0);
    rig.app.engines.broken = None;
    rig.tick();
    assert_eq!(rig.app.engines.asr.heard.len(), 1);
}

#[test]
fn a_cancelled_recordings_pieces_are_not_carried_into_the_next() {
    let mut rig = speaking(&["cancelled words", "all of it"]);
    first_pause(&mut rig);
    rig.tap(Bind::Cancel);
    rig.desk().audio = tone(3000, 0.3);
    rig.dictate();
    assert_eq!(rig.app.engines.asr.heard[1].3, "");
    assert_eq!(rig.last().raw, "all of it");
}

#[test]
fn ticks_after_a_dictation_recognise_nothing() {
    let mut rig = speaking(&["one", "two"]);
    rig.dictate();
    let heard = rig.app.engines.asr.heard.len();
    rig.wait(5000);
    rig.tick();
    assert_eq!(rig.app.engines.asr.heard.len(), heard);
}

#[test]
fn without_a_voice_detector_the_recording_is_recognised_once_at_the_end() {
    let mut rig = rig(&["once"]);
    rig.desk().audio = paused_speech();
    first_pause(&mut rig);
    rig.wait(1000);
    rig.tick();
    assert!(rig.app.engines.asr.heard.is_empty());
    rig.release(Bind::PushToTalk);
    assert_eq!(rig.app.engines.asr.heard.len(), 1);
    assert_eq!(rig.last().raw, "once");
}

#[test]
fn after_a_slow_recogniser_the_first_recording_waits_for_longer_pieces() {
    let mut rig = after_a_slow_dictation(&local_model(), &["all at once"]);
    assert_eq!(first_pause(&mut rig), 0);
}

#[test]
fn a_slow_dictation_by_another_speech_model_does_not_slow_the_pieces() {
    let mut rig = after_a_slow_dictation("whisper-large-v3-turbo-Q8_0", &["first part", "rest"]);
    assert_eq!(first_pause(&mut rig), 1);
}

#[test]
fn a_slow_dictation_by_the_configured_server_model_slows_the_pieces() {
    let library = library("slow-server");
    crate::fakes::save(&library, |settings| {
        settings.speech.remote_url = "http://speech.local".into();
        settings.speech.remote_model = "whisper-large-v3-turbo".into();
    });
    let mut slow = dictation("an old one", "Slack", 1_800_000_000);
    slow.asr_ms = 30_000;
    slow.speech_model = "whisper-large-v3-turbo".into();
    store(&library).add_dictation(&slow).unwrap();
    let mut rig = rig_on(library, &["all at once"]);
    rig.app.engines.asr.detects = true;
    rig.desk().audio = paused_speech();
    assert_eq!(first_pause(&mut rig), 0);
}

#[test]
fn a_fast_dictation_brings_the_pieces_back_to_normal() {
    let mut rig = after_a_slow_dictation(&local_model(), &["all at once", "first part", "rest"]);
    rig.dictate();
    assert_eq!(first_pause(&mut rig), 2);
}

#[test]
fn changing_the_speech_settings_forgets_how_slow_the_last_model_was() {
    let mut rig = after_a_slow_dictation(&local_model(), &["first part", "rest"]);
    rig.set(|settings| settings.speech.device = "cpu".into());
    assert_eq!(first_pause(&mut rig), 1);
}

#[test]
fn a_silent_retry_keeps_what_is_known_of_the_recognisers_speed() {
    let mut rig = after_a_slow_dictation(&local_model(), &["all at once"]);
    rig.desk().audio = vec![0.0; 32_000];
    rig.press(Bind::PushToTalk);
    rig.wait(2000);
    rig.tap(Bind::Cancel);
    rig.app.handle(speechify_application::dictation::Event::Undo);
    assert!(rig.app.engines.asr.heard.is_empty());
    rig.desk().audio = paused_speech();
    rig.wait(1000);
    assert_eq!(first_pause(&mut rig), 0);
}
