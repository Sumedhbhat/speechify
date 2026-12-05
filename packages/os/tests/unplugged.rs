#![cfg(target_os = "linux")]

mod support;

use speechify_os::capture::{self, Recorder};
use std::time::Duration;

#[test]
fn an_unplugged_default_microphone_is_explained() {
    support::sound_with_unplugged_defaults();
    let error = Recorder::start("", Box::new(|_| {})).err().unwrap();
    assert!(error.starts_with("The microphone could not be opened: "), "{error}");
}

#[test]
fn an_unplugged_speaker_plays_nothing() {
    support::sound_with_unplugged_defaults();
    let (asked, called) = std::sync::mpsc::channel();
    capture::play(move |rate| {
        let _ = asked.send(rate);
        vec![0.5; 100]
    });
    assert_eq!(
        called.recv_timeout(Duration::from_secs(10)),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
    );
}
