use crate::library::{clock, library};
use speechify_application::review::{finished, save_report};
use speechify_core::teacher::Report;
use speechify_core::testing::dictation;

#[test]
fn status_reads_what_the_last_review_left() {
    let library = library("review-status");
    let empty = library.review_status(false);
    assert_eq!(
        (
            empty.running(),
            empty.last_run(),
            empty.report().is_none(),
            empty.waiting()
        ),
        (false, None, true, 0)
    );

    let store = library.connect().unwrap();
    let mut spoken = dictation("hello", "Slack", clock().now);
    spoken.audio = "a.wav".into();
    store.add_dictation(&spoken).unwrap();
    finished(&store, 42);
    save_report(
        &store,
        &Report {
            reviewed: 3,
            ..Report::default()
        },
    );
    let status = library.review_status(true);
    assert!(status.running());
    assert_eq!(status.last_run(), Some(42));
    assert_eq!(status.report().unwrap().reviewed, 3);
    assert_eq!(status.waiting(), 1);
    assert_eq!(
        serde_json::to_value(library.review_status(false)).unwrap()["last_run"],
        serde_json::json!(42)
    );
}

#[test]
fn exports_reviewed_dictations_only() {
    let library = library("review-export");
    assert!(library
        .export_training()
        .unwrap_err()
        .starts_with("Nothing to export yet"));

    let store = library.connect().unwrap();
    let mut spoken = dictation("hello", "Slack", clock().now);
    spoken.audio = "a.wav".into();
    let id = store.add_dictation(&spoken).unwrap();
    store.save_review(id, "hello", "Hello.", 0.0, clock()).unwrap();
    let path = library.export_training().unwrap();
    assert_eq!(path, library.data_dir().join("training.jsonl"));
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .contains("\"teacher_heard\":\"hello\""));

    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(library.export_training().unwrap_err().starts_with("Could not write"));
}
