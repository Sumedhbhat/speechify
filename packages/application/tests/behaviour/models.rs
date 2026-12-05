use crate::library::library;
use speechify_application::models::{pull_rewrite_model, rewrite_status, Downloads, Progress};
use speechify_core::catalog;
use speechify_core::settings::Settings;
use speechify_core::testing::{Reply, Server};

fn progress(id: &str, done: u64, total: u64, finished: bool, error: &str) -> Progress {
    Progress::new(id, done, total, finished, error)
}

#[test]
fn lists_the_catalog_with_what_is_installed() {
    let library = library("models-list");
    let dictation = catalog::dictation();
    std::fs::create_dir_all(library.models_dir()).unwrap();
    std::fs::File::create(catalog::path(&library.models_dir(), &dictation))
        .unwrap()
        .set_len(dictation.bytes)
        .unwrap();
    let models = library.speech_models();
    let active = models.iter().find(|model| model.active()).unwrap();
    assert_eq!(
        (active.id(), active.installed(), active.teacher()),
        (dictation.id.as_str(), true, false)
    );
    let teacher = models.iter().find(|model| model.teacher()).unwrap();
    assert!(!teacher.installed() && !teacher.active());
    let json = serde_json::to_value(&models[0]).unwrap();
    for field in [
        "id",
        "name",
        "bytes",
        "notes",
        "wants_gpu",
        "streaming",
        "installed",
        "active",
        "teacher",
    ] {
        assert!(json.get(field).is_some(), "{field}");
    }
}

#[test]
fn one_download_per_model_reporting_progress_until_it_finishes() {
    let downloads = Downloads::default();
    assert!(downloads.begin("nope").is_err());
    let id = catalog::dictation().id;
    let download = downloads.begin(&id).unwrap().unwrap();
    assert!(downloads.begin(&id).unwrap().is_none(), "already running");

    let library = library("models-download");
    assert!(library
        .delete_model(&downloads, &id)
        .unwrap_err()
        .starts_with("Cancel this download"));

    let mut seen = Vec::new();
    let mut answers = Vec::new();
    download.run_with(
        |progress| {
            answers.push(progress(1, 10));
            answers.push(progress(2, 10));
            downloads.cancel(&id);
            answers.push(progress(3, 10));
            Err("stopped".into())
        },
        |update| seen.push(update),
    );
    assert_eq!(answers, [true, true, false], "the cancel flag stops the fetch");
    let bytes = catalog::dictation().bytes;
    assert_eq!(
        seen,
        [
            progress(&id, 1, 10, false, ""),
            progress(&id, bytes, bytes, true, "stopped")
        ],
        "updates within a fraction of a second are skipped"
    );
    assert!(
        downloads.begin(&id).unwrap().is_some(),
        "a finished download can start again"
    );
    downloads.cancel("not running");
}

#[test]
fn a_download_already_on_disk_finishes_without_fetching() {
    let library = library("models-present");
    let model = catalog::teacher();
    std::fs::create_dir_all(library.models_dir()).unwrap();
    std::fs::File::create(catalog::path(&library.models_dir(), &model))
        .unwrap()
        .set_len(model.bytes)
        .unwrap();
    let mut seen = Vec::new();
    Downloads::default()
        .begin(&model.id)
        .unwrap()
        .unwrap()
        .run(&library.models_dir(), |update| seen.push(update));
    assert_eq!(seen, [progress(&model.id, model.bytes, model.bytes, true, "")]);
}

#[test]
fn deletes_a_model_and_its_partial_download() {
    let library = library("models-delete");
    let downloads = Downloads::default();
    let model = catalog::teacher();
    let path = catalog::path(&library.models_dir(), &model);
    assert!(library.delete_model(&downloads, "nope").is_err());
    library.delete_model(&downloads, &model.id).unwrap();

    std::fs::create_dir_all(library.models_dir()).unwrap();
    std::fs::write(&path, b"model").unwrap();
    std::fs::write(path.with_extension("part"), b"part").unwrap();
    library.delete_model(&downloads, &model.id).unwrap();
    assert!(!path.exists() && !path.with_extension("part").exists());

    std::fs::create_dir_all(path.join("busy")).unwrap();
    let error = library.delete_model(&downloads, &model.id).unwrap_err();
    assert!(error.starts_with("Could not delete Whisper large-v3"), "{error}");
}

#[test]
fn asks_the_server_for_its_models_and_pulls_one() {
    let mut settings = Settings::default();
    settings.rewrite.url = "http://127.0.0.1:9".into();
    let status = rewrite_status(&settings);
    assert!(!status.reachable && status.models.is_empty());
    assert!(pull_rewrite_model(&settings, "qwen3:1.7b").is_err());

    let tags = r#"{"models":[{"name":"qwen3:1.7b"}]}"#;
    let lines = "{\"completed\":1,\"total\":4}\n{\"completed\":2,\"total\":4}\n{\"status\":\"success\"}\n";
    let server = Server::start(vec![Reply::json(tags), Reply::json(tags), Reply::json(lines)]);
    settings.rewrite.url = server.base();
    let status = rewrite_status(&settings);
    assert!(status.reachable);
    assert_eq!(status.models, ["qwen3:1.7b"]);

    let mut seen = Vec::new();
    pull_rewrite_model(&settings, "gemma3:4b")
        .unwrap()
        .run(|update| seen.push(update));
    assert_eq!(
        seen,
        [
            progress("gemma3:4b", 1, 4, false, ""),
            progress("gemma3:4b", 0, 0, true, "")
        ]
    );
    assert!(String::from_utf8_lossy(&server.requests()[2].body).contains("gemma3:4b"));
}
