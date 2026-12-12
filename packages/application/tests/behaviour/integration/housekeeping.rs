use crate::fakes::{rig, store};
use speechify_application::shortcuts::Bind;
use speechify_core::asr::Fixed;
use speechify_core::llm::Scripted;
use speechify_core::settings::Retention;
use speechify_core::store::Dictation;
use std::cell::Cell;

#[test]
fn settings_saved_in_the_library_apply_to_the_very_next_dictation() {
    let mut rig = rig(&["first one", "second one"]);
    rig.dictate();
    rig.set(|settings| {
        settings.sounds = false;
        settings.microphone = "USB Mic".into();
        settings.keep_audio = false;
    });
    rig.desk().log.clear();
    rig.dictate();
    assert_eq!(rig.log(), ["start:USB Mic", "stop", "paste:Second one "]);
    assert_eq!(rig.last().audio, "");
}

#[test]
fn shortening_retention_clears_old_history_once_the_app_applies_it() {
    let mut rig = rig(&["today"]);
    store(&rig.library)
        .add_dictation(&Dictation {
            audio: "old.wav".into(),
            created_at: 1_700_000_000,
            text: "old".into(),
            ..Dictation::default()
        })
        .unwrap();
    rig.dictate();
    assert_eq!(rig.library.history("", 10, 0).unwrap().len(), 2);
    rig.set(|settings| settings.retention = Retention::Day);
    assert!(rig.app.apply_retention());
    let left = rig.library.history("", 10, 0).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].text, "Today");
    assert!(rig.log().contains(&"delete:old.wav".to_string()));
}

#[test]
fn the_nightly_review_waits_while_dictating_and_runs_once_idle() {
    let mut rig = rig(&["ask sumit about the launch plan", "tell sumit it shipped on time"]);
    rig.dictate();
    rig.dictate();
    rig.app.engines.teacher_asr = Fixed::new(&["Ask Sumedh about the launch plan.", "Tell Sumedh it shipped on time."]);
    rig.press(Bind::HandsFree);
    assert!(rig.app.review_if_due(false, &|| true).is_none());
    rig.tap(Bind::Cancel);
    let report = rig.app.review_if_due(false, &|| true).unwrap().unwrap();
    assert_eq!(report.reviewed, 2);
    assert_eq!(rig.library.dictionary().unwrap()[0].term, "Sumedh");
    let status = serde_json::to_value(rig.library.review_status(false)).unwrap();
    assert_eq!(status["report"]["reviewed"], 2);
    assert!(rig.app.review_if_due(false, &|| true).is_none());
}

#[test]
fn a_review_yields_when_asked_and_picks_up_where_it_stopped() {
    let mut rig = rig(&["first recording for review", "second recording for review"]);
    rig.dictate();
    rig.dictate();
    rig.app.engines.teacher_asr = Fixed::new(&["first recording for review", "second recording for review"]);
    let polls = Cell::new(0);
    let keep_going = || {
        polls.set(polls.get() + 1);
        polls.get() == 1
    };
    assert_eq!(rig.app.review_if_due(false, &keep_going).unwrap().unwrap().reviewed, 1);
    let waiting = serde_json::to_value(rig.library.review_status(false)).unwrap()["waiting"].clone();
    assert_eq!(waiting, 1);
    assert_eq!(rig.app.review_if_due(false, &|| true).unwrap().unwrap().reviewed, 1);
    assert!(rig.app.review_if_due(false, &|| true).is_none());
}

#[test]
fn a_resting_language_model_is_reported_until_it_may_be_tried_again() {
    let raw = "please send the report to the team tomorrow";
    let mut rig = rig(&[raw, raw, raw]);
    rig.set(|settings| settings.rewrite.enabled = true);
    rig.app.engines.llm = Some(Scripted::new(vec![
        Err("timeout".into()),
        Err("timeout".into()),
        Ok("Please send the report to the team tomorrow.".into()),
    ]));
    rig.dictate();
    rig.dictate();
    let retry = rig.app.rewrite_retry_at_ms().unwrap();
    assert!(retry > rig.desk().now);
    rig.wait(1);
    assert_eq!(rig.app.rewrite_retry_at_ms(), Some(retry));
    rig.desk().now = retry;
    assert_eq!(rig.app.rewrite_retry_at_ms(), None);
    rig.dictate();
    assert!(rig.last().rewritten);
}
