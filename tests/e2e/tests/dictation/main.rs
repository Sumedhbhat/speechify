mod model;
mod replay;
mod words;

use replay::{Clip, Events, Moment, Replay, Step};
use speechify_core::{Library, Recognizer, run};

const MOST_WORDS_WRONG: f32 = 0.15;

#[test]
fn dictating_recorded_speech_streams_then_pastes_what_was_said() {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let library = library("clips");
    let mut errors = Vec::new();
    for clip in Clip::all() {
        let mut replay = Replay::holding_key_through(&clip);
        let mut events = Events::default();
        run(&mut recognizer, &library, &mut replay, &mut events).unwrap();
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
fn a_quick_tap_pastes_nothing() {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let mut replay = Replay::new(vec![Step::Press, Step::Release]);
    let mut events = Events::default();
    run(&mut recognizer, &library("tap"), &mut replay, &mut events).unwrap();
    assert_eq!(events.cancelled, 1);
    assert!(replay.pasted.is_empty());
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
    let mut replay = Replay::new(steps);
    run(
        &mut recognizer,
        &library("overlap"),
        &mut replay,
        &mut Events::default(),
    )
    .unwrap();
    use Moment::{MicrophoneOpened, Pasted};
    assert_eq!(replay.moments(), [MicrophoneOpened, MicrophoneOpened, Pasted, Pasted]);
    assert!(!replay.pasted_with_key_down, "a paste never meets the held key");
    for (clip, pasted) in clips.iter().zip(&replay.pasted) {
        let wrong = words::error_rate(&clip.transcript, pasted);
        assert!(wrong <= MOST_WORDS_WRONG, "{} | {pasted}", clip.transcript);
    }
}

fn library(name: &str) -> Library {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    Library::open(&dir).unwrap()
}
