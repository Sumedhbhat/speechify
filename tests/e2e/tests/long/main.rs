#[path = "../dictation/words.rs"]
mod words;

use speechify_core::{Event, Feedback, Key, Library, Recognizer, Timing, Timings, run};
use speechify_harness::{Clip, Desk, Pace, Step, model};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tracing_subscriber::layer::SubscriberExt;

const MOST_WORDS_WRONG: f32 = 0.15;
const MOST_WORDS_WRONG_OVER_MINUTES: f32 = 0.10;
const MOST_WORDS_LOST_OR_ADDED: f32 = 0.03;
const LONGEST_WAIT_MS: f64 = 15_000.0;
const SHOWN_BEFORE_RELEASE: f32 = 0.8;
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
    let pasted = &done.pasted[0];
    let wrong = words::error_rate(&speech.transcript, pasted);
    let spoken = word_count(&speech.transcript) as f32;
    let written = word_count(pasted) as f32;
    println!(
        "{wrong:.3} word error rate, {written} of {spoken} words, timing {:?}",
        done.timings
    );
    assert!(
        wrong <= MOST_WORDS_WRONG_OVER_MINUTES,
        "word error rate {wrong:.3}: {pasted}"
    );
    assert!(
        (written - spoken).abs() <= spoken * MOST_WORDS_LOST_OR_ADDED,
        "{written} words written for {spoken} spoken: {pasted}"
    );
    let released = done.released_at.expect("the key was released");
    let shown = done
        .seen
        .heard
        .iter()
        .take_while(|(at, _)| *at <= released)
        .last()
        .map_or(0, |(_, words)| *words) as f32;
    assert!(
        shown >= spoken * SHOWN_BEFORE_RELEASE,
        "only {shown} of {spoken} words were shown before release"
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
fn a_recording_stops_at_exactly_twenty_minutes_and_pastes_what_was_said_before() {
    let clips = Clip::all();
    let (before, after) = (&clips[0], &clips[4]);
    let ends_before_the_limit = before.samples();
    let mut audio = vec![0.0; TWENTY_MINUTES - ends_before_the_limit.len() - RATE / 10];
    audio.extend(ends_before_the_limit);
    audio.resize(TWENTY_MINUTES, 0.0);
    audio.extend(after.samples());
    audio.extend(vec![0.0; RATE]);
    let steps = vec![
        Step::Press,
        Step::SpeakAt {
            recording: 1,
            audio,
            pace: Pace::Flood,
        },
        Step::Wait(5_000),
        Step::Release,
    ];
    let done = dictate(&library("twenty-minutes"), steps);
    assert_eq!(done.pasted.len(), 1, "{:?}", done.seen.failed);
    let pasted = done.pasted[0].to_lowercase();
    assert!(
        words::error_rate(&before.transcript, &pasted) <= MOST_WORDS_WRONG && pasted.contains("brand"),
        "everything up to the limit is kept: {pasted}"
    );
    assert!(
        !pasted.contains("can") && !pasted.contains("change"),
        "nothing after the limit is kept: {pasted}"
    );
    assert_eq!(
        done.closed_with_key_down, 1,
        "the microphone closes at the limit, while the key is down"
    );
}

#[test]
fn a_dictation_whose_history_could_not_be_saved_is_saved_once_at_the_next_start() {
    let clip = Clip::all().remove(3);
    let library = library("history-refused");
    let history = library_folder("history-refused").join("history.jsonl");
    std::fs::create_dir_all(&history).unwrap();
    let refused = dictate(&library, vec![Step::Press, clip.spoken_into(1), Step::Release]);
    assert_eq!(refused.pasted.len(), 1, "it is still pasted");
    assert!(
        refused.seen.failed.iter().any(|error| error.contains("could not save")),
        "{:?}",
        refused.seen.failed
    );
    std::fs::remove_dir(&history).unwrap();
    let undeletable = Undeletable::folder(&library_folder("history-refused").join("unfinished"));
    let restarted = dictate(&library, vec![Step::Press, Step::Release]);
    let again = dictate(&library, vec![Step::Press, Step::Release]);
    drop(undeletable);
    assert!(restarted.pasted.is_empty() && again.pasted.is_empty());
    assert!(restarted.seen.failed.is_empty(), "{:?}", restarted.seen.failed);
    let saved = library.history(5).unwrap();
    assert_eq!(
        saved.len(),
        1,
        "saved once, even when the recording can't be deleted: {saved:?}"
    );
    let wrong = words::error_rate(&clip.transcript, &saved[0].text);
    assert!(wrong <= MOST_WORDS_WRONG, "{} | {}", clip.transcript, saved[0].text);
}

struct Undeletable(PathBuf);

impl Undeletable {
    fn folder(path: &Path) -> Undeletable {
        set_read_only(path, true);
        Undeletable(path.to_path_buf())
    }
}

impl Drop for Undeletable {
    fn drop(&mut self) {
        set_read_only(&self.0, false);
    }
}

#[cfg(unix)]
fn set_read_only(path: &Path, read_only: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if read_only { 0o555 } else { 0o755 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(not(unix))]
fn set_read_only(_: &Path, _: bool) {}

#[derive(Default)]
struct Seen {
    heard: Vec<(Instant, usize)>,
    failed: Vec<String>,
}

impl Feedback for Seen {
    fn report(&mut self, event: Event) {
        match event {
            Event::Heard(live) => self.heard.push((Instant::now(), word_count(&live.committed))),
            Event::Failed(error) => self.failed.push(error),
            _ => {}
        }
    }
}

struct Done {
    pasted: Vec<String>,
    seen: Seen,
    timings: Vec<Timing>,
    released_at: Option<Instant>,
    closed_with_key_down: usize,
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
        run(&mut recognizer, library, &mut desk.clone(), &mut seen).unwrap();
        script.join().unwrap();
    });
    let timings = timings.lock().unwrap().clone();
    Done {
        pasted: desk.pasted(),
        seen,
        timings,
        released_at: desk.released_at(),
        closed_with_key_down: desk.microphones_closed_with_key_down(),
    }
}

fn word_count(text: &str) -> usize {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .count()
}

fn library_folder(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn library(name: &str) -> Library {
    let dir = library_folder(name);
    let _ = std::fs::remove_dir_all(&dir);
    Library::open(&dir).unwrap()
}
