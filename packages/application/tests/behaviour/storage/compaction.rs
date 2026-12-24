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
        store(&library).delete_dictations(Some(&[id])).unwrap();
        true
    };
    assert_eq!(library.compact_recordings(&deleted).failed, 1);
    assert!(!library.audio_dir().join("gone.flac").exists());
    assert!(!library.audio_dir().join("gone.part").exists());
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
    let wav = encode_wav(&speech());
    kept(
        &library,
        "left.flac",
        Some(&speechify_core::recording::encode(&speech()).unwrap()),
    );
    std::fs::write(library.audio_dir().join("left.wav"), &wav).unwrap();
    kept(
        &library,
        "other.flac",
        Some(&speechify_core::recording::encode(&speech()).unwrap()),
    );
    std::fs::write(library.audio_dir().join("other.wav"), encode_wav(&speech()[..800])).unwrap();
    let compaction = library.compact_recordings(&|| true);
    assert_eq!((compaction.converted, compaction.failed), (1, 1));
    assert!(!library.audio_dir().join("left.wav").exists());
    assert!(
        library.audio_dir().join("other.wav").exists(),
        "a WAV with different audio is kept"
    );
}

#[test]
fn deleting_a_dictation_removes_every_copy_of_its_recording() {
    let library = library("compaction-copies");
    let id = kept(&library, "all.flac", Some(b"fLaC"));
    for leftover in ["all.wav", "all.part"] {
        std::fs::write(library.audio_dir().join(leftover), b"left").unwrap();
    }
    library.delete_dictations(Some(&[id])).unwrap();
    assert_eq!(std::fs::read_dir(library.audio_dir()).unwrap().count(), 0);
}
