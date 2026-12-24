use super::speech;
use crate::fakes::{clock, library, store};
use speechify_application::library::Library;
use speechify_application::storage::Compaction;
use speechify_core::audio::encode_wav;
use speechify_core::recording::is_flac;
use speechify_core::store::Dictation;
use speechify_core::testing::dictation;

fn kept(library: &Library, audio: &str, bytes: Option<&[u8]>) -> i64 {
    std::fs::create_dir_all(library.audio_dir()).unwrap();
    if let Some(bytes) = bytes {
        std::fs::write(library.audio_dir().join(audio), bytes).unwrap();
    }
    store(library)
        .add_dictation(&Dictation {
            audio: audio.into(),
            ..dictation(audio, "Slack", clock().now)
        })
        .unwrap()
}

#[test]
fn old_recordings_are_compressed_in_place_and_play_back_unchanged() {
    let library = library("compaction");
    let wav = encode_wav(&speech());
    let old = kept(&library, "old.wav", Some(&wav));
    let missing = kept(&library, "missing.wav", None);
    let broken = kept(&library, "broken.wav", Some(b"RIFF not really"));
    let new = kept(&library, "new.flac", Some(b"fLaC as saved"));
    let compaction = library.compact_recordings(&|| true);
    let saved = wav.len() as u64 - std::fs::metadata(library.audio_dir().join("old.flac")).unwrap().len();
    assert_eq!(
        compaction,
        Compaction {
            converted: 1,
            failed: 2,
            saved_bytes: saved
        }
    );
    assert!(saved * 2 > wav.len() as u64, "{saved} of {}", wav.len());
    let store = store(&library);
    assert_eq!(store.dictation(old).unwrap().audio, "old.flac");
    assert!(!library.audio_dir().join("old.wav").exists());
    assert!(is_flac(&std::fs::read(library.audio_dir().join("old.flac")).unwrap()));
    assert_eq!(library.recording(old).unwrap(), Some(wav));
    assert_eq!(store.dictation(missing).unwrap().audio, "missing.wav");
    assert_eq!(store.dictation(broken).unwrap().audio, "broken.wav");
    assert!(library.audio_dir().join("broken.wav").exists());
    assert_eq!(store.dictation(new).unwrap().audio, "new.flac");
    assert_eq!(library.compact_recordings(&|| true).converted, 0);
}

#[test]
fn compressing_stops_when_asked_and_resumes_later() {
    let library = library("compaction-yield");
    for name in ["one.wav", "two.wav"] {
        kept(&library, name, Some(&encode_wav(&speech())));
    }
    assert_eq!(library.compact_recordings(&|| false), Compaction::default());
    let asked = std::cell::Cell::new(0);
    let once = || {
        asked.set(asked.get() + 1);
        asked.get() == 1
    };
    assert_eq!(library.compact_recordings(&once).converted, 1);
    assert_eq!(library.compact_recordings(&|| true).converted, 1);
    assert!(!library.audio_dir().join("one.wav").exists() && !library.audio_dir().join("two.wav").exists());
}

#[test]
fn a_dictation_deleted_while_its_recording_is_compressed_leaves_no_copy() {
    let library = library("compaction-deleted");
    let id = kept(&library, "gone.wav", Some(&encode_wav(&speech())));
    let deleted = || {
        library.delete_dictations(Some(&[id])).unwrap();
        true
    };
    assert_eq!(library.compact_recordings(&deleted).failed, 1);
    assert_eq!(std::fs::read_dir(library.audio_dir()).unwrap().count(), 0);
}

#[test]
fn a_recording_that_cannot_be_written_next_to_the_original_is_left_alone() {
    let library = library("compaction-blocked");
    let id = kept(&library, "stuck.wav", Some(&encode_wav(&speech())));
    std::fs::create_dir_all(library.audio_dir().join("stuck.part")).unwrap();
    assert_eq!(library.compact_recordings(&|| true).failed, 1);
    assert_eq!(store(&library).dictation(id).unwrap().audio, "stuck.wav");
    assert!(library.audio_dir().join("stuck.wav").exists());
}

#[test]
fn a_wav_left_beside_its_compressed_copy_is_removed_on_the_next_start() {
    let library = library("compaction-leftover");
    let flac = speechify_core::recording::encode(&speech()).unwrap();
    let id = kept(&library, "left.flac", Some(&flac));
    std::fs::write(library.audio_dir().join("left.wav"), encode_wav(&speech())).unwrap();
    assert_eq!(library.compact_recordings(&|| true), Compaction::default());
    assert!(!library.audio_dir().join("left.wav").exists());
    assert_eq!(library.recording(id).unwrap(), Some(encode_wav(&speech())));
}

#[test]
fn copies_left_by_a_deleted_dictation_are_cleared_on_the_next_start() {
    let library = library("compaction-copies");
    let id = kept(&library, "all.flac", Some(b"fLaC"));
    let other = kept(&library, "other.wav", Some(&encode_wav(&speech())));
    for leftover in ["all.wav", "all.part", "stray.WAV"] {
        std::fs::write(library.audio_dir().join(leftover), b"left").unwrap();
    }
    library.delete_dictations(Some(&[id])).unwrap();
    library.compact_recordings(&|| false);
    let mut left: Vec<String> = std::fs::read_dir(library.audio_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["other.wav"]);
    assert_eq!(store(&library).dictation(other).unwrap().audio, "other.wav");
}

#[test]
fn a_compressed_name_another_dictation_owns_is_never_touched() {
    let library = library("compaction-collision");
    let wav = encode_wav(&speech());
    let flac = speechify_core::recording::encode(&speech()[..800]).unwrap();
    let old = kept(&library, "clip.wav", Some(&wav));
    let new = kept(&library, "clip.flac", Some(&flac));
    let compaction = library.compact_recordings(&|| true);
    assert_eq!((compaction.converted, compaction.failed), (0, 1));
    assert_eq!(std::fs::read(library.audio_dir().join("clip.flac")).unwrap(), flac);
    assert_eq!(std::fs::read(library.audio_dir().join("clip.wav")).unwrap(), wav);
    let store = store(&library);
    assert_eq!(store.dictation(old).unwrap().audio, "clip.wav");
    assert_eq!(store.dictation(new).unwrap().audio, "clip.flac");
    library.delete_dictations(Some(&[new])).unwrap();
    assert!(library.audio_dir().join("clip.wav").exists());
}

#[test]
fn a_row_that_still_names_its_wav_is_pointed_at_the_compressed_copy() {
    let library = library("compaction-repoint");
    let id = kept(&library, "kept.wav", None);
    std::fs::write(
        library.audio_dir().join("kept.flac"),
        speechify_core::recording::encode(&speech()).unwrap(),
    )
    .unwrap();
    let broken = kept(&library, "broken.wav", None);
    std::fs::write(library.audio_dir().join("broken.flac"), b"fLaC not really").unwrap();
    let compaction = library.compact_recordings(&|| true);
    assert_eq!((compaction.converted, compaction.failed), (1, 1));
    assert_eq!(store(&library).dictation(id).unwrap().audio, "kept.flac");
    assert_eq!(store(&library).dictation(broken).unwrap().audio, "broken.wav");
}

#[test]
fn recordings_named_outside_the_audio_folder_are_left_alone() {
    let library = library("compaction-confined");
    let outside = library.data_dir().join("outside.wav");
    std::fs::write(&outside, encode_wav(&speech())).unwrap();
    for name in ["../outside.wav", outside.to_str().unwrap()] {
        kept(&library, name, None);
    }
    assert_eq!(library.compact_recordings(&|| true).failed, 2);
    assert!(outside.exists());
    assert!(!library.data_dir().join("outside.flac").exists());
}

#[test]
fn checkpointing_waits_for_a_busy_database_while_allowed() {
    let library = library("compaction-checkpoint");
    kept(&library, "a.flac", None);
    let reader = std::cell::RefCell::new(Some(rusqlite::Connection::open(library.database()).unwrap()));
    reader
        .borrow()
        .as_ref()
        .unwrap()
        .execute_batch("BEGIN; SELECT count(*) FROM dictations;")
        .unwrap();
    kept(&library, "b.flac", None);
    assert!(!library.checkpoint(&|| false));
    let release = || {
        reader.borrow_mut().take();
        true
    };
    assert!(library.checkpoint(&release));
}
