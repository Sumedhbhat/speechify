use speechify_core::store::*;
use speechify_core::testing::dictation;

#[test]
fn recordings_are_listed_and_renamed_only_while_unchanged() {
    let store = Store::memory();
    let kept = store
        .add_dictation(&Dictation {
            audio: "kept.wav".into(),
            ..dictation("kept", "A", 1)
        })
        .unwrap();
    store.add_dictation(&dictation("text only", "A", 2)).unwrap();
    assert_eq!(store.recordings().unwrap(), vec![(kept, "kept.wav".to_string())]);
    assert!(!store.rename_recording(kept, "other.wav", "kept.flac").unwrap());
    assert!(store.rename_recording(kept, "kept.wav", "kept.flac").unwrap());
    assert_eq!(store.dictation(kept).unwrap().audio, "kept.flac");
    assert!(!store.rename_recording(kept, "kept.wav", "kept.flac").unwrap());
    store.delete_dictations(Some(&[kept])).unwrap();
    assert!(!store.rename_recording(kept, "kept.flac", "again.flac").unwrap());
}

#[test]
fn only_transcribed_reviews_older_than_the_cutoff_give_up_their_recordings() {
    let store = Store::memory();
    let clock = Clock {
        now: 500,
        offset_min: 0,
    };
    let add = |name: &str, at: i64| {
        store
            .add_dictation(&Dictation {
                audio: name.into(),
                ..dictation(name, "A", at)
            })
            .unwrap()
    };
    let (old, recent, skipped, waiting) = (
        add("old.flac", 10),
        add("recent.flac", 400),
        add("silent.flac", 10),
        add("new.flac", 10),
    );
    store.save_review(old, "old", "Old.", 0.0, clock).unwrap();
    store.save_review(recent, "recent", "Recent.", 0.0, clock).unwrap();
    store.skip_review(skipped, clock).unwrap();
    assert_eq!(
        store.reviewed_recordings(100).unwrap(),
        vec![(old, "old.flac".to_string())]
    );
    assert_eq!(store.reviewed_recordings(i64::MAX).unwrap().len(), 2);
    assert!(!store.forget_recording(old, "other.flac").unwrap());
    assert!(store.forget_recording(old, "old.flac").unwrap());
    let forgotten = store.dictation(old).unwrap();
    assert_eq!(
        (forgotten.audio.as_str(), forgotten.teacher_text.as_deref()),
        ("", Some("Old."))
    );
    assert_eq!(store.dictation(waiting).unwrap().audio, "new.flac");
    assert!(store.reviewed_recordings(100).unwrap().is_empty());
}

#[test]
fn checkpointing_empties_the_write_ahead_log() {
    let path = speechify_core::testing::temp_dir("checkpoint").join("speechify.db");
    let store = Store::open(&path).unwrap();
    for at in 0..50 {
        store.add_dictation(&dictation(&"words ".repeat(400), "A", at)).unwrap();
    }
    let wal = path.with_extension("db-wal");
    assert!(std::fs::metadata(&wal).unwrap().len() > 0);
    store.checkpoint().unwrap();
    assert_eq!(std::fs::metadata(&wal).unwrap().len(), 0);
    assert_eq!(store.all().unwrap().len(), 50);
}

#[test]
fn checkpointing_gives_way_to_another_connection_instead_of_waiting() {
    let path = speechify_core::testing::temp_dir("checkpoint-busy").join("speechify.db");
    let store = Store::open(&path).unwrap();
    store.add_dictation(&dictation("first", "A", 1)).unwrap();
    let other = rusqlite::Connection::open(&path).unwrap();
    other.execute_batch("BEGIN; SELECT count(*) FROM dictations;").unwrap();
    store.add_dictation(&dictation("second", "A", 2)).unwrap();
    let started = std::time::Instant::now();
    assert!(store.checkpoint().is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    other.execute_batch("COMMIT;").unwrap();
    store.add_dictation(&dictation("third", "A", 3)).unwrap();
    store.checkpoint().unwrap();
}
