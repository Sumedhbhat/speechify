use super::speech;
use speechify_application::storage::Recordings;
use speechify_core::audio::{decode_wav, encode_wav};
use speechify_core::recording::is_flac;

#[test]
fn recordings_are_saved_compressed_and_read_back_whole() {
    let dir = speechify_core::testing::temp_dir("recordings");
    let recordings = Recordings::new(dir.join("audio"));
    let name = Recordings::name("1800000000-7000");
    assert_eq!(name, "1800000000-7000.flac");
    recordings.save(&name, &speech()).unwrap();
    let stored = std::fs::read(dir.join("audio").join(&name)).unwrap();
    assert!(is_flac(&stored));
    let wav = encode_wav(&speech());
    assert_eq!(recordings.load(&name).unwrap(), decode_wav(&wav).unwrap());
    assert_eq!(recordings.playable(&name).unwrap(), wav);
    recordings.delete(&name);
    assert!(recordings
        .load(&name)
        .unwrap_err()
        .starts_with("Could not read the recording"));
}

#[test]
fn a_recording_still_named_wav_is_found_after_it_was_compressed() {
    let dir = speechify_core::testing::temp_dir("recordings-renamed");
    let recordings = Recordings::new(dir.clone());
    std::fs::write(dir.join("old.wav"), encode_wav(&speech())).unwrap();
    assert_eq!(recordings.playable("old.wav").unwrap(), encode_wav(&speech()));
    std::fs::remove_file(dir.join("old.wav")).unwrap();
    recordings.save("old.flac", &speech()).unwrap();
    assert_eq!(recordings.playable("old.wav").unwrap(), encode_wav(&speech()));
    recordings.delete("old.wav");
    assert!(dir.join("old.flac").exists(), "only the named file is deleted");
}

#[test]
fn recordings_stay_inside_their_folder() {
    let dir = speechify_core::testing::temp_dir("recordings-confined");
    let recordings = Recordings::new(dir.join("audio"));
    std::fs::write(dir.join("outside.flac"), b"kept").unwrap();
    for name in ["../outside.flac", "/etc/hostname", "..", "sub/x.flac"] {
        assert!(recordings.save(name, &speech()).is_err(), "{name}");
        assert!(recordings.load(name).is_err(), "{name}");
        recordings.delete(name);
    }
    assert_eq!(std::fs::read(dir.join("outside.flac")).unwrap(), b"kept");
}

#[test]
fn a_recording_that_cannot_be_written_is_reported() {
    let dir = speechify_core::testing::temp_dir("recordings-blocked");
    std::fs::write(dir.join("audio"), b"a file in the way").unwrap();
    let error = Recordings::new(dir.join("audio"))
        .save("x.flac", &speech())
        .unwrap_err();
    assert!(error.starts_with("Could not save the recording"), "{error}");
}
