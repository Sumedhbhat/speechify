#[path = "../dictation/words.rs"]
mod words;

use speechify_core::{Event, Feedback, Key, Library, Recognizer, Remembering, Timing, Timings, Transcript, run};
use speechify_harness::{Clip, Desk, Pace, Step, model};
use std::sync::{Arc, Mutex};
use tracing_subscriber::layer::SubscriberExt;

const MOST_WORDS_WRONG: f32 = 0.15;
const LONGEST_WAIT_MS: f64 = 15_000.0;
const SHOWN_BEFORE_RELEASE: f32 = 0.75;
const RATE: usize = 16_000;
const TWENTY_MINUTES: usize = 20 * 60 * RATE;

#[test]
fn three_minutes_of_speech_are_written_down_while_you_speak_and_pasted_soon_after_release() {
    let speech = Clip::joined_to(180.0);
    let steps = vec![
        Step::Press,
        Step::SpeakAt {
            recording: 1,
            audio: speech.samples.clone(),
            pace: Pace::Live,
        },
        Step::Release,
    ];
    let done = dictate(&library("three-minutes"), steps);
    assert_eq!(done.pasted.len(), 1, "one paste: {:?}", done.seen.failed);
    let wrong = words::error_rate(&speech.transcript, &done.pasted[0]);
    println!(
        "{wrong:.3} word error rate over three minutes, timing {:?}",
        done.timings
    );
    assert!(
        wrong <= MOST_WORDS_WRONG,
        "word error rate {wrong:.3}: {}",
        done.pasted[0]
    );
    let spoken = word_count(&speech.transcript) as f32;
    let shown = done
        .seen
        .last_live
        .as_ref()
        .map_or(0, |live| word_count(&live.committed)) as f32;
    assert!(
        shown >= spoken * SHOWN_BEFORE_RELEASE,
        "only {shown} of {spoken} words were shown while speaking"
    );
    assert_eq!(done.timings.len(), 1, "{:?}", done.timings);
    assert!(
        done.timings[0].total_ms <= LONGEST_WAIT_MS,
        "the paste came {:.0} ms after release",
        done.timings[0].total_ms
    );
}

#[test]
fn a_dictation_cut_off_by_an_unplugged_microphone_is_written_down_at_the_next_start() {
    let clip = Clip::all().remove(2);
    let library = library("unplugged");
    let steps = vec![
        Step::Press,
        clip.spoken_into(1),
        Step::Unplug,
        Step::Wait(100),
        Step::Release,
    ];
    let cut_off = dictate(&library, steps);
    assert!(cut_off.pasted.is_empty(), "{:?}", cut_off.pasted);
    assert_eq!(cut_off.seen.failed.len(), 1, "{:?}", cut_off.seen.failed);
    assert!(library.history(5).unwrap().is_empty());
    let restarted = dictate(&library, vec![Step::Press, Step::Release]);
    assert!(restarted.pasted.is_empty(), "a recovered dictation is kept, not pasted");
    assert!(restarted.seen.failed.is_empty(), "{:?}", restarted.seen.failed);
    let history = library.history(5).unwrap();
    assert_eq!(history.len(), 1, "{history:?}");
    let wrong = words::error_rate(&clip.transcript, &history[0].text);
    assert!(wrong <= MOST_WORDS_WRONG, "{} | {}", clip.transcript, history[0].text);
    dictate(&library, vec![Step::Press, Step::Release]);
    assert_eq!(library.history(5).unwrap().len(), 1, "it is written down once");
}

#[test]
fn a_recording_stops_at_twenty_minutes_and_pastes_what_was_said_before() {
    let clips = Clip::all();
    let (first, after_the_limit) = (&clips[0], &clips[1]);
    let mut audio = vec![0.0; RATE];
    audio.extend(first.samples());
    audio.resize(TWENTY_MINUTES + RATE, 0.0);
    audio.extend(after_the_limit.samples());
    audio.extend(vec![0.0; RATE]);
    let steps = vec![
        Step::Press,
        Step::SpeakAt {
            recording: 1,
            audio,
            pace: Pace::Flood,
        },
        Step::Wait(500),
        Step::Release,
    ];
    let done = dictate(&library("twenty-minutes"), steps);
    assert_eq!(done.pasted.len(), 1, "{:?}", done.seen.failed);
    let wrong = words::error_rate(&first.transcript, &done.pasted[0]);
    assert!(wrong <= MOST_WORDS_WRONG, "{} | {}", first.transcript, done.pasted[0]);
}

#[derive(Default)]
struct Seen {
    last_live: Option<Transcript>,
    failed: Vec<String>,
}

impl Feedback for Seen {
    fn report(&mut self, event: Event) {
        match event {
            Event::Heard(live) => self.last_live = Some(live),
            Event::Failed(error) => self.failed.push(error),
            _ => {}
        }
    }
}

struct Done {
    pasted: Vec<String>,
    seen: Seen,
    timings: Vec<Timing>,
}

fn dictate(library: &Library, steps: Vec<Step>) -> Done {
    let mut recognizer = Recognizer::load(model::path()).unwrap();
    let desk = Desk::default();
    let mut seen = Seen::default();
    let timings = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&timings);
    let timed = Timings::new(move |timing| kept.lock().unwrap().push(timing));
    tracing::subscriber::with_default(tracing_subscriber::registry().with(timed), || {
        let script = desk.play(Key::RightShift, steps);
        let mut remembering = Remembering::new(library, &mut seen);
        run(&mut recognizer, library, &mut desk.clone(), &mut remembering).unwrap();
        script.join().unwrap();
    });
    let timings = timings.lock().unwrap().clone();
    Done {
        pasted: desk.pasted(),
        seen,
        timings,
    }
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

fn library(name: &str) -> Library {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    Library::open(&dir).unwrap()
}
