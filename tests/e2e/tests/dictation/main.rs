mod model;
mod replay;
mod words;

use replay::{Clip, Replay};
use speechify_core::{dictate, Recognizer};

const MOST_WORDS_WRONG: f32 = 0.15;

#[test]
fn dictating_recorded_speech_pastes_what_was_said() {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let clips = Clip::all();
    let mut errors = Vec::new();
    for clip in &clips {
        let mut replay = Replay::holding_key_through(clip);
        dictate(&mut recognizer, &mut replay).unwrap();
        let pasted = replay.pasted();
        assert_eq!(pasted.len(), 1, "{}: expected one paste, got {pasted:?}", clip.audio);
        let wrong = words::error_rate(&clip.transcript, &pasted[0]);
        println!("{:.2} {} | {}", wrong, clip.transcript, pasted[0]);
        errors.push(wrong);
    }
    let average = errors.iter().sum::<f32>() / errors.len() as f32;
    assert!(
        average <= MOST_WORDS_WRONG,
        "average word error rate {average:.2} is above {MOST_WORDS_WRONG}"
    );
}
