use super::*;

const NOW: Clock = Clock {
    now: 1_800_000_000,
    offset_min: 330,
};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("speechify-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn seeds_the_fixture_the_tests_use() {
    let dir = scratch("fixture");
    let fixture = include_str!("../../fixtures/library.json");
    seed(&dir, fixture, NOW).unwrap();
    let store = Store::open(&dir.join("speechify.db")).unwrap();
    let expected: Value = serde_json::from_str(fixture).unwrap();
    let count = |key: &str| expected[key].as_array().unwrap().len();
    assert_eq!(store.all().unwrap().len(), count("dictations"));
    assert_eq!(store.dictionary().unwrap().len(), count("words"));
    assert_eq!(store.suggestions().unwrap().len(), count("suggestions"));
    assert_eq!(store.snippets().unwrap().len(), count("snippets"));
    assert_eq!(store.notes().unwrap().len(), count("notes"));
    let newest = store.last().unwrap();
    assert_eq!(newest.created_at, NOW.now - 4 * 60);
    assert_eq!(newest.offset_min, 330);
    assert!(!store.settings().rewrite.enabled);
    assert_eq!(store.all().unwrap().iter().filter(|d| d.flagged).count(), 1);
}

#[test]
fn refuses_fields_the_app_does_not_store() {
    let dir = scratch("unknown");
    let typo = r#"{"dictations": [{"minutes_ago": 1, "txt": "hello"}]}"#;
    assert_eq!(
        seed(&dir, typo, NOW).unwrap_err(),
        "dictation.txt is not a field the app stores"
    );
    let nested = r#"{"settings": {"rewrite": {"enabeld": false}}}"#;
    assert_eq!(
        seed(&dir, nested, NOW).unwrap_err(),
        "settings.rewrite.enabeld is not a field the app stores"
    );
    assert_eq!(
        seed(&dir, r#"{"dictations": [{"minutes_ago": 1, "teacher_wer": 0.5}]}"#, NOW).unwrap_err(),
        "dictation.teacher_wer is set by the app and cannot be seeded"
    );
    assert!(seed(&dir, r#"{"dictations": [{"text": "hi"}]}"#, NOW)
        .unwrap_err()
        .contains("minutes_ago"));
    assert!(seed(&dir, r#"{"note": []}"#, NOW).unwrap_err().starts_with("fixture:"));
}

#[test]
fn recording_command_reads_the_saved_file_and_handles_expiration() {
    let dir = scratch("recording");
    seed(&dir, include_str!("../../fixtures/library.json"), NOW).unwrap();
    let library = Library::open(&dir, || NOW).unwrap();
    let item = library.history("get hub", 1, 0).unwrap().remove(0);
    let recording = library.audio_dir().join(&item.audio);
    let read = || {
        invoke::Command::DictationAudio { id: item.id }
            .execute(&library)
            .unwrap()
    };

    assert_eq!(read(), Value::Null);
    let wav = include_bytes!("../../../../packages/core/tests/fixtures/jfk.wav");
    std::fs::create_dir_all(library.audio_dir()).unwrap();
    std::fs::write(&recording, wav).unwrap();
    assert_eq!(read(), serde_json::to_value(&wav[..]).unwrap());
    std::fs::remove_file(recording).unwrap();
    assert_eq!(read(), Value::Null);
}
