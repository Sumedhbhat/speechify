use super::{progress, seen};
use crate::fakes::library;
use speechify_application::models::Downloads;
use speechify_core::catalog;

#[test]
fn an_unknown_model_cannot_be_downloaded() {
    assert!(Downloads::default().begin("nope").is_err());
}

#[test]
fn a_model_downloads_once_at_a_time() {
    let downloads = Downloads::default();
    let id = catalog::dictation().id;
    let download = downloads.begin(&id).unwrap();
    assert!(download.is_some());
    assert!(downloads.begin(&id).unwrap().is_none());
    assert!(downloads.begin(&catalog::teacher().id).unwrap().is_some());
}

#[test]
fn a_download_reports_progress_now_and_then_until_cancelled() {
    let downloads = Downloads::default();
    let id = catalog::dictation().id;
    let download = downloads.begin(&id).unwrap().unwrap();
    let mut updates = Vec::new();
    let mut answers = Vec::new();
    download.run_with(
        |progress| {
            answers.push(progress(1, 10));
            answers.push(progress(2, 10));
            downloads.cancel(&id);
            answers.push(progress(3, 10));
            Err("stopped".into())
        },
        |update| updates.push(update),
    );
    assert_eq!(answers, [true, true, false]);
    let bytes = catalog::dictation().bytes;
    assert_eq!(
        seen(&updates),
        [
            progress(&id, 1, 10, false, ""),
            progress(&id, bytes, bytes, true, "stopped")
        ]
    );
}

#[test]
fn a_finished_download_can_start_again() {
    let downloads = Downloads::default();
    let id = catalog::dictation().id;
    let download = downloads.begin(&id).unwrap().unwrap();
    download.run_with(|_| Err("offline".into()), |_| {});
    assert!(downloads.begin(&id).unwrap().is_some());
}

#[test]
fn cancelling_a_download_that_is_not_running_does_nothing() {
    let downloads = Downloads::default();
    downloads.cancel("not running");
    assert!(downloads.begin(&catalog::dictation().id).unwrap().is_some());
}

#[test]
fn a_model_already_on_disk_finishes_without_fetching() {
    let library = library("models-present");
    let model = catalog::teacher();
    std::fs::create_dir_all(library.models_dir()).unwrap();
    std::fs::File::create(catalog::path(&library.models_dir(), &model))
        .unwrap()
        .set_len(model.bytes)
        .unwrap();
    let mut updates = Vec::new();
    Downloads::default()
        .begin(&model.id)
        .unwrap()
        .unwrap()
        .run(&library.models_dir(), |update| updates.push(update));
    assert_eq!(
        seen(&updates),
        [progress(&model.id, model.bytes, model.bytes, true, "")]
    );
}

#[test]
fn a_download_that_cannot_make_its_folder_finishes_with_the_reason() {
    let library = library("models-blocked");
    let blocked = library.data_dir().join("blocked");
    std::fs::write(&blocked, "").unwrap();
    let model = catalog::teacher();
    let mut updates = Vec::new();
    Downloads::default()
        .begin(&model.id)
        .unwrap()
        .unwrap()
        .run(&blocked, |update| updates.push(update));
    let last = &seen(&updates)[0];
    assert_eq!(last["finished"], true);
    assert!(last["error"].as_str().unwrap().starts_with("Could not create"));
}
