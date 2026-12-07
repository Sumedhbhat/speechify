use crate::fakes::{clock, library, rig, store};
use serde_json::{json, Value};
use speechify_core::asr::Fixed;
use speechify_core::testing::dictation;

#[test]
fn before_any_review_the_status_shows_nothing_run_and_nothing_waiting() {
    let library = library("review-status-empty");
    let status = serde_json::to_value(library.review_status(false)).unwrap();
    assert_eq!(
        status,
        json!({"running": false, "last_run": null, "report": null, "waiting": 0})
    );
}

#[test]
fn the_status_counts_kept_recordings_waiting_for_review_and_says_whether_one_runs() {
    let library = library("review-status-waiting");
    let mut spoken = dictation("hello", "Slack", clock().now);
    spoken.audio = "a.wav".into();
    store(&library).add_dictation(&spoken).unwrap();
    store(&library)
        .add_dictation(&dictation("no audio kept", "Slack", clock().now))
        .unwrap();
    let status = serde_json::to_value(library.review_status(true)).unwrap();
    assert_eq!(status["running"], true);
    assert_eq!(status["waiting"], 1);
}

#[test]
fn the_status_shows_when_the_last_review_ran_and_what_it_found() {
    let mut rig = rig(&["hello there team"]);
    rig.dictate();
    rig.app.engines.teacher_asr = Fixed::new(&["Hello there team."]);
    rig.app.review_if_due(true, &|| true).unwrap().unwrap();
    let status = serde_json::to_value(rig.library.review_status(false)).unwrap();
    assert!(matches!(status["last_run"], Value::Number(_)));
    assert_eq!(status["report"]["reviewed"], 1);
    assert_eq!(status["waiting"], 0);
}

#[test]
fn there_is_nothing_to_export_before_a_review() {
    let library = library("review-export-empty");
    assert!(library
        .export_training()
        .unwrap_err()
        .starts_with("Nothing to export yet"));
}

#[test]
fn reviewed_dictations_are_exported_for_training() {
    let library = library("review-export");
    let store = store(&library);
    let mut spoken = dictation("hello", "Slack", clock().now);
    spoken.audio = "a.wav".into();
    let id = store.add_dictation(&spoken).unwrap();
    store
        .add_dictation(&dictation("unreviewed", "Slack", clock().now))
        .unwrap();
    store.save_review(id, "hello", "Hello.", 0.0, clock()).unwrap();
    let path = library.export_training().unwrap();
    assert_eq!(path, library.data_dir().join("training.jsonl"));
    let lines = std::fs::read_to_string(&path).unwrap();
    assert!(lines.contains("\"teacher_heard\":\"hello\""));
    assert!(!lines.contains("unreviewed"));
}

#[test]
fn an_export_that_cannot_be_written_says_why() {
    let library = library("review-export-blocked");
    let store = store(&library);
    let mut spoken = dictation("hello", "Slack", clock().now);
    spoken.audio = "a.wav".into();
    let id = store.add_dictation(&spoken).unwrap();
    store.save_review(id, "hello", "Hello.", 0.0, clock()).unwrap();
    std::fs::create_dir(library.data_dir().join("training.jsonl")).unwrap();
    assert!(library.export_training().unwrap_err().starts_with("Could not write"));
}
