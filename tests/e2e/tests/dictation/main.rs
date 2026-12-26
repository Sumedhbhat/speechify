mod events;
mod words;

use events::Events;
use speechify_core::{Key, Library, Recognizer, Settings, Term, Timing, Timings, run};
use speechify_harness::{Clip, Desk, FakeChat, Moment, Step, model};
use std::sync::{Arc, Mutex};
use tracing_subscriber::layer::SubscriberExt;

const MOST_WORDS_WRONG: f32 = 0.15;

#[test]
fn dictating_recorded_speech_streams_then_pastes_what_was_said() {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let library = library("clips");
    let mut errors = Vec::new();
    let clips = Clip::all();
    for clip in &clips {
        let mut events = Events::default();
        let replay = dictate(
            &mut recognizer,
            &library,
            Key::RightShift,
            holding_through(clip),
            &mut events,
        );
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
    let kept = kept_dictations("clips");
    assert_eq!(kept.len(), clips.len(), "every dictation is kept for learning");
    for (line, clip) in kept.iter().zip(&clips) {
        assert!(
            !line["raw"].as_str().unwrap().is_empty(),
            "{}: the raw text is kept",
            clip.audio
        );
        assert_eq!(line["model"], "parakeet-unified-en-0.6b-Q8_0");
        let file = dir_of("clips").join("recordings").join(line["audio"].as_str().unwrap());
        let recorded: Vec<i32> = claxon::FlacReader::open(file)
            .unwrap()
            .samples()
            .map(Result::unwrap)
            .collect();
        let spoken = clip.samples();
        assert_eq!(
            recorded.len(),
            spoken.len(),
            "{}: the whole recording is kept",
            clip.audio
        );
        let furthest = recorded
            .iter()
            .zip(&spoken)
            .map(|(kept, said)| (*kept as f32 / 32_767.0 - said).abs())
            .fold(0.0, f32::max);
        assert!(
            furthest < 1e-3,
            "{}: the recording is the sound that was heard",
            clip.audio
        );
    }
}

fn dir_of(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn kept_dictations(name: &str) -> Vec<serde_json::Value> {
    std::fs::read_to_string(dir_of(name).join("history.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn a_quick_tap_pastes_nothing() {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let mut events = Events::default();
    let steps = vec![Step::Press, Step::Release];
    let replay = dictate(&mut recognizer, &library("tap"), Key::RightShift, steps, &mut events);
    assert_eq!(events.cancelled, 1);
    assert!(replay.pasted.is_empty());
    assert!(kept_dictations("tap").is_empty(), "nothing is kept");
}

#[test]
fn a_press_while_the_last_dictation_is_finishing_records_at_once_and_pastes_in_order() {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let clips = &Clip::all()[..2];
    let steps = vec![
        Step::Press,
        clips[0].spoken_into(1),
        Step::Release,
        Step::Press,
        clips[1].spoken_into(2),
        Step::Release,
    ];
    let mut events = Events::default();
    let replay = dictate(
        &mut recognizer,
        &library("overlap"),
        Key::RightShift,
        steps,
        &mut events,
    );
    use Moment::{MicrophoneOpened, Pasted};
    assert_eq!(replay.moments, [MicrophoneOpened, MicrophoneOpened, Pasted, Pasted]);
    assert!(!replay.pasted_with_key_down, "a paste never meets the held key");
    for (clip, pasted) in clips.iter().zip(&replay.pasted) {
        let wrong = words::error_rate(&clip.transcript, pasted);
        assert!(wrong <= MOST_WORDS_WRONG, "{} | {pasted}", clip.transcript);
    }
}

struct Replay {
    pasted: Vec<String>,
    pasted_with_key_down: bool,
    moments: Vec<Moment>,
}

fn dictate(recognizer: &mut Recognizer, library: &Library, key: Key, steps: Vec<Step>, events: &mut Events) -> Replay {
    let desk = Desk::default();
    let script = desk.play(key, steps);
    run(recognizer, library, &mut desk.clone(), events).unwrap();
    script.join().unwrap();
    Replay {
        pasted: desk.pasted(),
        pasted_with_key_down: desk.pasted_with_key_down(),
        moments: desk.moments(),
    }
}

fn holding_through(clip: &Clip) -> Vec<Step> {
    vec![Step::Press, clip.spoken_into(1), Step::Release]
}

fn library(name: &str) -> Library {
    let dir = dir_of(name);
    let _ = std::fs::remove_dir_all(&dir);
    Library::open(&dir).unwrap()
}

fn double_tap(gap_millis: u64, between: Step) -> Vec<Step> {
    vec![
        Step::Press,
        Step::Wait(60),
        Step::Release,
        Step::Wait(gap_millis),
        Step::Press,
        Step::Wait(60),
        Step::Release,
        between,
        Step::Press,
        Step::Wait(60),
        Step::Release,
    ]
}

fn hands_free_run(settings: Settings, terms: &[Term], steps: Vec<Step>) -> (Replay, Events, Vec<Timing>) {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let library = library("hands-free");
    library.set_settings(settings).unwrap();
    library.set_vocabulary(terms).unwrap();
    let mut events = Events::default();
    let mut replay = None;
    let timings = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&timings);
    let timed = Timings::new(move |timing| seen.lock().unwrap().push(timing));
    tracing::subscriber::with_default(tracing_subscriber::registry().with(timed), || {
        replay = Some(dictate(&mut recognizer, &library, Key::RightAlt, steps, &mut events));
    });
    let replay = replay.unwrap();
    let timings = timings.lock().unwrap().clone();
    (replay, events, timings)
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
    let clip = Clip::all().remove(0);
    let settings = Settings {
        keep_recordings: false,
        ..hands_free(true)
    };
    let (replay, events, _) = hands_free_run(settings, &[], double_tap(60, clip.spoken_into(2)));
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
    let kept = kept_dictations("hands-free");
    assert_eq!(kept.len(), 1, "the text is kept: {kept:?}");
    assert!(
        kept[0].get("audio").is_none(),
        "the recording is not kept when you turn it off"
    );
    assert!(!dir_of("hands-free").join("recordings").exists());
}

#[test]
fn a_tap_then_a_hold_dictates_while_held_with_your_words_and_the_language_model() {
    let clip = Clip::all().remove(0);
    let steps = vec![
        Step::Press,
        Step::Wait(60),
        Step::Release,
        Step::Wait(60),
        Step::Press,
        clip.spoken_into(2),
        Step::Release,
    ];
    let brand = Term {
        written: "BRAND".into(),
        heard: vec!["brand".into()],
    };
    let shouting = FakeChat::answering(|said| {
        std::thread::sleep(std::time::Duration::from_millis(30));
        said.to_uppercase()
    });
    let settings = Settings {
        polish: true,
        polish_url: shouting.url.clone(),
        ..hands_free(true)
    };
    let (replay, _, timings) = hands_free_run(settings, &[brand], steps);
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
        let (replay, _, timings) = hands_free_run(settings, &[], double_tap(gap, Step::Wait(500)));
        assert!(timings.is_empty(), "nothing pasted, nothing timed: {timings:?}");
        assert!(replay.pasted.is_empty(), "nothing is pasted: {:?}", replay.pasted);
    }
}
