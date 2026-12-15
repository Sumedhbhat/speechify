mod model;
mod replay;
mod words;

use replay::{Clip, Events, Replay};
use speechify_core::{Recognizer, TextPipeline, dictate};

const MOST_WORDS_WRONG: f32 = 0.15;

#[test]
fn dictating_recorded_speech_streams_then_pastes_what_was_said() {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let mut errors = Vec::new();
    for clip in Clip::all() {
        let mut replay = Replay::holding_key_through(&clip);
        let mut events = Events::default();
        dictate(&mut recognizer, &TextPipeline::rules(), &mut replay, &mut events).unwrap();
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
    dictate(&mut recognizer, &TextPipeline::rules(), &mut replay, &mut events).unwrap();
    assert_eq!(events.cancelled, 1);
    assert!(replay.pasted.is_empty());
}
