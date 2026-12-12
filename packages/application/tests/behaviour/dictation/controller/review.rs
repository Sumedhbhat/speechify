use crate::fakes::{rig, Rig};
use serde_json::Value;
use speechify_application::shortcuts::Bind;
use speechify_core::asr::Fixed;
use speechify_core::settings::Retention;
use speechify_core::teacher::Report;
use std::cell::Cell;

fn status(rig: &Rig) -> Value {
    serde_json::to_value(rig.library.review_status(false)).unwrap()
}

#[test]
fn the_nightly_review_learns_from_the_days_dictations() {
    let mut rig = rig(&["ask sumit about the launch plan", "tell sumit it shipped on time"]);
    rig.dictate();
    rig.dictate();
    rig.app.engines.teacher_asr = Fixed::new(&["Ask Sumedh about the launch plan.", "Tell Sumedh it shipped on time."]);
    let report = rig.app.review_if_due(false, &|| true).unwrap().unwrap();
    assert_eq!(report.reviewed, 2);
    assert_eq!(report.learned.len(), 1);
    assert_eq!(rig.library.dictionary().unwrap()[0].term, "Sumedh");
    assert!(rig.log().iter().filter(|entry| entry.starts_with("load:")).count() == 2);
    let status = status(&rig);
    assert_eq!(status["report"]["reviewed"], 2);
    assert_eq!(status["last_run"], Value::from(crate::fakes::EPOCH + 4));
    assert_eq!(status["waiting"], 0);
}

#[test]
fn a_review_that_already_ran_today_is_not_due() {
    let mut rig = rig(&["one recording"]);
    rig.dictate();
    rig.app.engines.teacher_asr = Fixed::new(&["One recording."]);
    rig.app.review_if_due(false, &|| true).unwrap().unwrap();
    assert!(rig.app.review_if_due(false, &|| true).is_none());
}

#[test]
fn a_forced_review_with_nothing_waiting_reports_nothing_and_counts_as_run() {
    let mut rig = rig(&[]);
    assert_eq!(
        rig.app.review_if_due(true, &|| true).unwrap().unwrap(),
        Report::default()
    );
    assert!(status(&rig)["last_run"].is_number());
}

#[test]
fn a_teacher_that_cannot_load_is_reported() {
    let mut rig = rig(&["another one for tonight"]);
    rig.dictate();
    rig.app.engines.broken = Some("The teacher model is not downloaded".into());
    assert_eq!(
        rig.app.review_if_due(true, &|| true).unwrap().unwrap_err(),
        "The teacher model is not downloaded"
    );
    assert!(status(&rig)["last_run"].is_null());
    assert_eq!(status(&rig)["waiting"], 1);
}

#[test]
fn there_is_no_review_when_history_is_off() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.retention = Retention::Never);
    assert!(rig.app.review_if_due(true, &|| true).is_none());
}

#[test]
fn there_is_no_review_while_the_user_is_dictating() {
    let mut rig = rig(&[]);
    rig.press(Bind::HandsFree);
    assert!(rig.app.review_if_due(true, &|| true).is_none());
}

#[test]
fn an_interrupted_review_stays_due_the_same_day() {
    let mut rig = rig(&["first recording for review", "second recording for review"]);
    rig.dictate();
    rig.dictate();
    rig.app.engines.teacher_asr = Fixed::new(&["first recording for review", "second recording for review"]);
    let polls = Cell::new(0);
    let first = rig
        .app
        .review_if_due(false, &|| {
            let n = polls.get();
            polls.set(n + 1);
            n == 0
        })
        .unwrap()
        .unwrap();
    assert_eq!(first.reviewed, 1);
    assert!(status(&rig)["last_run"].is_null());
    assert_eq!(status(&rig)["waiting"], 1);
    assert_eq!(status(&rig)["report"]["reviewed"], 1);
    assert_eq!(rig.app.review_if_due(false, &|| true).unwrap().unwrap().reviewed, 1);
    assert!(status(&rig)["last_run"].is_number());
}
