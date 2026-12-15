#[path = "../support/fake_chat.rs"]
#[expect(dead_code, reason = "the polish tests use the fake's other replies")]
mod fake_chat;
mod model;
mod replay;
mod words;

use replay::{Clip, Events, Replay, Step};
use speechify_core::{Key, Library, Recognizer, Settings, Term, TextPipeline, Timing, Timings, Trigger, dictate, run};
use std::sync::{Arc, Mutex};
use tracing_subscriber::layer::SubscriberExt;

const MOST_WORDS_WRONG: f32 = 0.15;

#[test]
fn dictating_recorded_speech_streams_then_pastes_what_was_said() {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let mut errors = Vec::new();
    for clip in Clip::all() {
        let mut replay = Replay::holding_key_through(&clip);
        let mut events = Events::default();
        dictate(
            &mut recognizer,
            &TextPipeline::rules(),
            &mut replay,
            &mut events,
            Trigger::Hold(Key::RightShift),
        )
        .unwrap();
        assert!(
            events.heard_before_finish > 0,
            "{}: no live text before release",
            clip.audio
        );
        assert_eq!(
            replay.pasted.len(),
            1,
            "{}: expected one paste, got {:?}",
            clip.audio,
            replay.pasted
        );
        let wrong = words::error_rate(&clip.transcript, &replay.pasted[0]);
        println!("{wrong:.2} {} | {}", clip.transcript, replay.pasted[0]);
        errors.push(wrong);
    }
    let average = errors.iter().sum::<f32>() / errors.len() as f32;
    assert!(
        average <= MOST_WORDS_WRONG,
        "average word error rate {average:.2} is above {MOST_WORDS_WRONG}"
    );
}

#[test]
fn a_short_tap_pastes_nothing() {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let mut replay = Replay::tapping_key();
    let mut events = Events::default();
    dictate(
        &mut recognizer,
        &TextPipeline::rules(),
        &mut replay,
        &mut events,
        Trigger::Hold(Key::RightShift),
    )
    .unwrap();
    assert_eq!(events.cancelled, 1);
    assert!(replay.pasted.is_empty());
}

fn double_tap(gap_millis: u64, between: Step) -> Vec<Step> {
    let step = |held, millis| Step::For { held, millis };
    vec![
        step(false, 30),
        step(true, 60),
        step(false, gap_millis),
        step(true, 60),
        between,
        step(true, 60),
        step(false, 100),
    ]
}

fn hands_free_run(settings: Settings, terms: &[Term], steps: Vec<Step>) -> (Replay, Events, Clip, Vec<Timing>) {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hands-free");
    let _ = std::fs::remove_dir_all(&dir);
    let library = Library::open(&dir).unwrap();
    library.set_settings(settings).unwrap();
    library.set_vocabulary(terms).unwrap();
    let clip = Clip::all().remove(0);
    let mut replay = Replay::new(Key::RightAlt, clip.samples(), steps);
    let mut events = Events::default();
    let timings = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&timings);
    let timed = Timings::new(move |timing| seen.lock().unwrap().push(timing));
    tracing::subscriber::with_default(tracing_subscriber::registry().with(timed), || {
        run(&mut recognizer, &library, &mut replay, &mut events);
    });
    let timings = timings.lock().unwrap().clone();
    (replay, events, clip, timings)
}

fn hands_free(on: bool) -> Settings {
    Settings {
        key: Key::RightAlt,
        hands_free: on,
        ..Settings::default()
    }
}

#[test]
fn a_double_tap_keeps_listening_with_the_chosen_key_until_the_next_tap() {
    let (replay, events, clip, _) = hands_free_run(
        hands_free(true),
        &[],
        double_tap(60, Step::WhileSpeaking { held: false }),
    );
    assert_eq!(events.cancelled, 1, "the first tap is a short press");
    assert_eq!(
        replay.pasted.len(),
        1,
        "one paste after the closing tap: {:?}",
        replay.pasted
    );
    assert!(
        !replay.pasted_with_key_down,
        "the paste waits until the closing tap is released"
    );
    assert!(words::error_rate(&clip.transcript, &replay.pasted[0]) <= MOST_WORDS_WRONG);
}

#[test]
fn a_tap_then_a_hold_dictates_while_held_with_your_words_and_the_language_model() {
    let step = |held, millis| Step::For { held, millis };
    let steps = vec![
        step(false, 30),
        step(true, 60),
        step(false, 60),
        Step::WhileSpeaking { held: true },
        step(false, 200),
    ];
    let brand = Term {
        written: "BRAND".into(),
        heard: vec!["brand".into()],
    };
    let shouting = fake_chat::FakeChat::answering(|said| {
        std::thread::sleep(std::time::Duration::from_millis(30));
        said.to_uppercase()
    });
    let settings = Settings {
        polish: true,
        polish_url: shouting.url.clone(),
        ..hands_free(true)
    };
    let (replay, _, clip, timings) = hands_free_run(settings, &[brand], steps);
    assert_eq!(
        replay.pasted.len(),
        1,
        "the hold pastes on release: {:?}",
        replay.pasted
    );
    assert!(words::error_rate(&clip.transcript, &replay.pasted[0]) <= MOST_WORDS_WRONG);
    assert!(
        replay.pasted[0].contains("BRAND"),
        "your words apply: {}",
        replay.pasted[0]
    );
    assert_eq!(
        replay.pasted[0],
        replay.pasted[0].to_uppercase(),
        "the model's answer is pasted"
    );
    let warmed = shouting
        .requests
        .lock()
        .unwrap()
        .iter()
        .any(|request| request.path == "/api/generate");
    assert!(warmed, "the model is woken when the key goes down");
    assert_eq!(shouting.chats().len(), 1, "one dictation asks the model once");
    assert_eq!(timings.len(), 1, "one pasted dictation is timed once: {timings:?}");
    let timing = &timings[0];
    assert!(timing.recognition_ms > 0.0, "{timing:?}");
    assert!(
        timing.polish_ms >= 30.0,
        "the model's time is counted as polish: {timing:?}"
    );
    assert!(
        timing.total_ms >= timing.recognition_ms + timing.cleanup_ms + timing.polish_ms + timing.paste_ms,
        "the time after release covers every part: {timing:?}"
    );
}

#[test]
fn a_double_tap_does_nothing_when_hands_free_is_off_or_the_taps_are_too_far_apart() {
    for (settings, gap) in [(hands_free(false), 60), (hands_free(true), 600)] {
        let pause = Step::For {
            held: false,
            millis: 500,
        };
        let (replay, _, _, timings) = hands_free_run(settings, &[], double_tap(gap, pause));
        assert!(timings.is_empty(), "nothing pasted, nothing timed: {timings:?}");
        assert!(replay.pasted.is_empty(), "nothing is pasted: {:?}", replay.pasted);
    }
}
