mod model;
mod replay;
mod words;

use replay::{Clip, Events, Replay, Step};
use speechify_core::{Key, Library, Recognizer, Settings, TextPipeline, Trigger, dictate, run};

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

#[test]
fn a_double_tap_keeps_listening_with_the_chosen_key_until_the_next_tap() {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hands-free");
    let _ = std::fs::remove_dir_all(&dir);
    let library = Library::open(&dir).unwrap();
    library
        .set_settings(Settings {
            key: Key::RightAlt,
            hands_free: true,
            ..Settings::default()
        })
        .unwrap();
    let clip = &Clip::all()[0];
    let tap = |held| Step::For { held, polls: 2 };
    let steps = [
        Step::For { held: false, polls: 1 },
        tap(true),
        tap(false),
        tap(true),
        Step::WhileSpeaking { held: false },
        tap(true),
        tap(false),
    ];
    let mut replay = Replay::new(Key::RightAlt, clip.samples(), steps);
    let mut events = Events::default();
    run(&mut recognizer, &library, &mut replay, &mut events);
    assert_eq!(events.cancelled, 1, "the first tap is a short press");
    assert_eq!(
        replay.pasted.len(),
        1,
        "one paste after the closing tap: {:?}",
        replay.pasted
    );
    assert!(words::error_rate(&clip.transcript, &replay.pasted[0]) <= MOST_WORDS_WRONG);
}
