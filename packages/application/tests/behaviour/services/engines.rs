use crate::fakes::{notice, rig};
use speechify_application::shortcuts::Bind;
use speechify_core::asr::Fixed;

#[test]
fn the_models_are_warmed_when_a_recording_starts_and_used_when_it_stops() {
    let mut rig = rig(&["hello"]);
    rig.press(Bind::PushToTalk);
    assert_eq!(rig.app.engines.warmed.len(), 1);
    assert!(rig.app.engines.asked.is_empty());
    rig.wait(2000);
    rig.release(Bind::PushToTalk);
    assert_eq!(rig.app.engines.asked.len(), 1);
}

#[test]
fn the_models_are_given_the_users_settings() {
    let mut rig = rig(&["hello"]);
    rig.set(|settings| settings.speech.language = "de".into());
    rig.dictate();
    assert_eq!(rig.app.engines.warmed[0].speech.language, "de");
    assert_eq!(rig.app.engines.asked[0].speech.language, "de");
    assert_eq!(rig.app.engines.asr.heard[0].1, "de");
}

#[test]
fn everyday_models_that_cannot_load_are_reported_with_undo() {
    let mut rig = rig(&[]);
    rig.app.engines.broken = Some("Model missing".into());
    rig.dictate();
    assert_eq!(rig.last_bar(), notice("Model missing", true, true));
}

#[test]
fn the_teacher_model_is_used_only_for_the_nightly_review() {
    let mut rig = rig(&["sumit said hello"]);
    rig.dictate();
    rig.app.engines.teacher_asr = Fixed::new(&["Sumedh said hello."]);
    assert!(rig.app.engines.teacher_asr.heard.is_empty());
    rig.app.review_if_due(true, &|| true).unwrap().unwrap();
    assert_eq!(rig.app.engines.teacher_asr.heard.len(), 1);
}
