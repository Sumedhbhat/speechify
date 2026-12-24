use crate::fakes::library;
use serde_json::Value;
use speechify_application::models::Downloads;
use speechify_core::catalog;

fn listed(library: &speechify_application::library::Library) -> Vec<Value> {
    library
        .speech_models()
        .iter()
        .map(|model| serde_json::to_value(model).unwrap())
        .collect()
}

#[test]
fn the_catalog_is_listed_with_what_is_installed_active_and_used_for_review() {
    let library = library("models-list");
    let dictation = catalog::dictation();
    std::fs::create_dir_all(library.models_dir()).unwrap();
    std::fs::File::create(catalog::path(&library.models_dir(), &dictation))
        .unwrap()
        .set_len(dictation.bytes)
        .unwrap();
    let models = listed(&library);
    assert_eq!(models.len(), catalog::models().len());
    let active: Vec<&Value> = models.iter().filter(|model| model["active"] == true).collect();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0]["id"], dictation.id.as_str());
    assert_eq!(active[0]["installed"], true);
    assert_eq!(active[0]["teacher"], false);
    let teacher: Vec<&Value> = models.iter().filter(|model| model["teacher"] == true).collect();
    assert_eq!(teacher[0]["id"], catalog::teacher().id.as_str());
    assert_eq!(teacher[0]["installed"], false);
    for field in ["name", "bytes", "notes", "wants_gpu", "streaming"] {
        assert!(models[0].get(field).is_some(), "{field}");
    }
}

#[test]
fn deleting_a_model_removes_it_and_its_partial_download() {
    let library = library("models-delete");
    let downloads = Downloads::default();
    let model = catalog::teacher();
    let path = catalog::path(&library.models_dir(), &model);
    library.delete_model(&downloads, &model.id).unwrap();
    std::fs::create_dir_all(library.models_dir()).unwrap();
    std::fs::write(&path, b"model").unwrap();
    std::fs::write(path.with_extension("part"), b"part").unwrap();
    library.delete_model(&downloads, &model.id).unwrap();
    assert!(!path.exists() && !path.with_extension("part").exists());
}

#[test]
fn an_unknown_model_cannot_be_deleted() {
    let library = library("models-delete-unknown");
    assert!(library.delete_model(&Downloads::default(), "nope").is_err());
}

#[test]
fn a_model_still_downloading_cannot_be_deleted() {
    let library = library("models-delete-busy");
    let downloads = Downloads::default();
    let id = catalog::dictation().id;
    let _running = downloads.begin(&id).unwrap().unwrap();
    assert!(library
        .delete_model(&downloads, &id)
        .unwrap_err()
        .starts_with("Cancel this download"));
}

#[test]
fn a_model_that_cannot_be_removed_says_so() {
    let library = library("models-delete-stuck");
    let model = catalog::teacher();
    let path = catalog::path(&library.models_dir(), &model);
    std::fs::create_dir_all(path.join("busy")).unwrap();
    let error = library.delete_model(&Downloads::default(), &model.id).unwrap_err();
    assert!(
        error.starts_with(&format!("Could not delete {}", model.name)),
        "{error}"
    );
}

#[test]
fn models_the_app_no_longer_uses_are_removed_and_the_current_ones_kept() {
    let library = library("models-superseded");
    assert!(library.remove_superseded_models().is_empty());
    let dir = library.models_dir();
    std::fs::create_dir_all(dir.join("folder.gguf")).unwrap();
    let current = catalog::path(&dir, &catalog::dictation());
    let resuming = catalog::path(&dir, &catalog::teacher()).with_extension("part");
    let shouted = dir.join(catalog::dictation().file.to_uppercase());
    for kept in [&current, &resuming, &dir.join("notes.txt"), &shouted] {
        std::fs::write(kept, b"kept").unwrap();
    }
    for replaced in [
        "whisper-large-v3-turbo-Q8_0.gguf",
        "parakeet-tdt-0.6b-v3-Q8_0.part",
        "WHISPER-SMALL-Q8_0.GGUF",
    ] {
        std::fs::write(dir.join(replaced), b"replaced").unwrap();
    }
    let mut removed = library.remove_superseded_models();
    removed.sort();
    assert_eq!(
        removed,
        [
            "WHISPER-SMALL-Q8_0.GGUF",
            "parakeet-tdt-0.6b-v3-Q8_0.part",
            "whisper-large-v3-turbo-Q8_0.gguf"
        ]
    );
    assert!(current.exists() && resuming.exists() && dir.join("notes.txt").exists() && shouted.exists());
    assert!(dir.join("folder.gguf").is_dir());
}
