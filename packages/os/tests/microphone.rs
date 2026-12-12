#![cfg(target_os = "linux")]

mod support;

use speechify_os::capture::{self, Recorder};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use support::{eventually, Listener};

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, sample| peak.max(sample.abs()))
}

#[test]
fn microphones_are_listed_by_name() {
    let _serial = support::serial();
    support::sound();
    let microphones = capture::microphones();
    assert!(microphones.contains(&"Test microphone".to_string()), "{microphones:?}");
    assert!(microphones.iter().all(|name| !name.is_empty()));
}

#[test]
fn the_named_microphone_records_what_is_said() {
    let _serial = support::serial();
    support::sound();
    let chunks = Arc::new(AtomicUsize::new(0));
    let counted = chunks.clone();
    let recorder = Recorder::start(
        "Booth microphone",
        Box::new(move |chunk| {
            counted.fetch_add(chunk.len(), Ordering::SeqCst);
        }),
    )
    .unwrap();
    let rate = recorder.rate();
    assert!(rate >= 8_000, "{rate}");
    std::thread::sleep(Duration::from_millis(300));
    let silence = recorder.take();
    assert!(peak(&silence) < 0.01, "{}", peak(&silence));
    let mut elsewhere = support::say(&support::tone(0.6, 0.5));
    elsewhere.wait().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(peak(&recorder.take()) < 0.01);
    let mut speaking = support::say_into("booth", &support::tone(0.6, 0.5));
    let mut heard = Vec::new();
    eventually("the tone", || {
        heard.extend(recorder.take());
        peak(&heard) > 0.3
    });
    speaking.wait().unwrap();
    let (rest, stopped_rate) = recorder.stop();
    assert_eq!(stopped_rate, rate);
    assert!(peak(&heard) < 0.6, "{}", peak(&heard));
    assert!(chunks.load(Ordering::SeqCst) >= silence.len() + heard.len() + rest.len());
}

#[test]
fn an_empty_or_unknown_name_uses_the_default_microphone() {
    let _serial = support::serial();
    support::sound();
    for name in ["", "A microphone that was unplugged"] {
        let recorder = Recorder::start(name, Box::new(|_| {})).unwrap();
        let mut speaking = support::say(&support::tone(0.4, 0.5));
        let mut heard = Vec::new();
        eventually("the tone", || {
            heard.extend(recorder.take());
            peak(&heard) > 0.3
        });
        speaking.wait().unwrap();
        recorder.stop();
    }
}

#[test]
fn a_microphone_that_cannot_open_is_explained() {
    let _serial = support::serial();
    support::sound();
    let error = Recorder::start("Unplugged microphone", Box::new(|_| {})).err().unwrap();
    assert!(error.starts_with("The microphone could not be"), "{error}");
}

#[test]
fn sounds_play_on_the_default_speaker() {
    let _serial = support::serial();
    support::sound();
    let listener = Listener::speaker();
    let rates = Arc::new(std::sync::Mutex::new(Vec::new()));
    let asked = rates.clone();
    capture::play(move |rate| {
        asked.lock().unwrap().push(rate);
        (0..rate as usize / 4)
            .map(|index| (index as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.5)
            .collect()
    });
    eventually("the sound", || listener.peak() > i16::MAX / 4);
    assert_eq!(rates.lock().unwrap().len(), 1);
}
