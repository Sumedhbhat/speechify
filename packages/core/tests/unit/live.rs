use super::*;
use crate::asr::tests::Talker;
use crate::asr::{Fixed, Shared};
use crate::audio::tone;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const HINT: Hint = Hint {
    language: "en",
    vocabulary: &[],
    previous: "ignored",
};

fn silence(ms: usize) -> Vec<f32> {
    vec![0.0; ms * MS]
}

fn join(parts: &[Vec<f32>]) -> Vec<f32> {
    parts.concat()
}

#[test]
fn pieces_end_in_pauses_and_the_rest_waits_for_the_end() {
    let recording = join(&[tone(4000, 0.3), silence(1000), tone(2500, 0.3), silence(200)]);
    let mut asr = Fixed::detecting(&["first part.", "and the rest."]);
    let mut live = Live::default();
    // Too little to bother with yet.
    assert!(!live.advance(&recording[..2000 * MS], &mut asr, &HINT).unwrap());
    // Speech, but no pause after it yet.
    assert!(!live.advance(&recording[..4300 * MS], &mut asr, &HINT).unwrap());
    // Once the pause has lasted, the speech before it is recognised.
    assert!(live.advance(&recording[..4800 * MS], &mut asr, &HINT).unwrap());
    assert_eq!(live.done(), 4400 * MS);
    assert_eq!(asr.heard.len(), 1);
    let scans = live.spans.iter().filter(|span| span.stage == Stage::Scan).count();
    assert_eq!(scans, 2);
    assert_eq!(live.spans[0].detail.audio_ms, Some(4300));
    // The second piece has not ended; it is recognised when the recording does.
    let rest = &recording[live.done()..];
    assert!(!live.advance(&rest[..2500 * MS], &mut asr, &HINT).unwrap());
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!(heard.raw, "first part. and the rest.");
    assert_eq!(heard.pieces, 2);
    assert_eq!(heard.speech_ms, 6500);
    // Each piece is told what came before it, never the caller's text.
    assert_eq!(asr.heard[0].3, "");
    assert_eq!(asr.heard[1].3, "first part.");
}

#[test]
fn a_slow_recogniser_gets_pieces_twice_as_long_as_it_takes() {
    let recording = join(&[tone(4000, 0.3), silence(1000), tone(3000, 0.3), silence(1000)]);
    let mut asr = Fixed::detecting(&["first", "second"]);
    // The last piece took 4 s: a piece must be 8 s long.
    let mut live = Live::costing(4000);
    assert_eq!(live.cost_ms(), 4000);
    assert!(!live.advance(&recording[..5000 * MS], &mut asr, &HINT).unwrap());
    assert!(live.advance(&recording, &mut asr, &HINT).unwrap());
    assert_eq!(live.done(), 8500 * MS);
    // Recognising "first" took no time at all.
    assert!(live.cost_ms() < 1000);
    // An ending with no speech is not recognised, and says nothing about speed.
    let mut quiet = Live::costing(4000);
    assert_eq!(quiet.finish(&silence(2000), &mut asr, &HINT).unwrap(), None);
    assert_eq!(quiet.cost_ms(), 4000);
}

#[test]
fn a_look_for_a_pause_waits_for_new_audio() {
    let recording = join(&[tone(3500, 0.3), silence(300), tone(300, 0.3), silence(100)]);
    let mut asr = Fixed::detecting(&["one"]);
    let mut live = Live::default();
    assert!(!live.advance(&recording[..3600 * MS], &mut asr, &HINT).unwrap());
    // The pause is now long enough, but too little new audio has arrived to look again.
    let longer = join(&[recording.clone(), silence(800)]);
    assert!(!live.advance(&longer[..3900 * MS], &mut asr, &HINT).unwrap());
    assert!(live.advance(&longer, &mut asr, &HINT).unwrap());
}

#[test]
fn short_pauses_end_a_piece_only_when_it_grows_too_long() {
    // Talking with only 200 ms breaths: no pause counts until 20 seconds.
    let mut breathless = Vec::new();
    for _ in 0..8 {
        breathless.extend(tone(2300, 0.3));
        breathless.extend(silence(200));
    }
    let mut asr = Fixed::detecting(&["long", "end"]);
    let mut live = Live::default();
    assert!(!live.advance(&breathless[..15_000 * MS], &mut asr, &HINT).unwrap());
    assert!(live.advance(&breathless, &mut asr, &HINT).unwrap());
    // The breaths are equally long; the latest one wins, leaving least behind.
    assert_eq!(live.done(), 17_400 * MS);
    // One sound with no gap at all is never cut.
    let unbroken = tone(21_000, 0.3);
    let mut live = Live::default();
    assert!(!live.advance(&unbroken, &mut asr, &HINT).unwrap());
}

#[test]
fn silence_and_recognisers_without_a_detector_wait_for_the_end() {
    let mut asr = Fixed::detecting(&[]);
    let mut live = Live::default();
    assert!(!live.advance(&silence(5000), &mut asr, &HINT).unwrap());
    assert_eq!(live.finish(&silence(5000), &mut asr, &HINT).unwrap(), None);

    let recording = join(&[tone(4000, 0.3), silence(1000)]);
    let mut plain = Fixed::new(&["all of it"]);
    let mut live = Live::default();
    assert!(live.listening());
    assert!(!live.advance(&recording, &mut plain, &HINT).unwrap());
    // Having found no detector, it stops asking for audio.
    assert!(!live.listening());
    assert!(!live
        .advance(&join(&[recording.clone(), silence(1000)]), &mut plain, &HINT)
        .unwrap());
    let heard = live.finish(&recording, &mut plain, &HINT).unwrap().unwrap();
    assert_eq!((heard.raw.as_str(), heard.pieces), ("all of it", 1));
}

#[test]
fn phantoms_and_empty_pieces_add_no_words() {
    let recording = join(&[tone(3500, 0.3), silence(1000), tone(200, 0.3), silence(100)]);
    let mut asr = Fixed::detecting(&["[BLANK_AUDIO]", "Thank you."]);
    let mut live = Live::default();
    assert!(live.advance(&recording, &mut asr, &HINT).unwrap());
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    // Speech was there, so this is "nothing", not "silent".
    assert_eq!((heard.raw.as_str(), heard.pieces), ("", 2));
}

/// Waits for `ready`, for up to five seconds.
fn eventually(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[test]
fn a_shared_recogniser_works_on_its_own_thread() {
    let recording = join(&[
        tone(4000, 0.3),
        silence(1000),
        tone(3500, 0.3),
        silence(1000),
        tone(2500, 0.3),
    ]);
    let gate = Arc::new(Mutex::new(()));
    let mut fixed = Fixed::detecting(&["first part.", "second part.", "the rest."]);
    fixed.gate = Some(gate.clone());
    let mut asr = Shared::new(fixed);
    assert_eq!(asr.name(), "fixed");
    let mut live = Live::default();
    let held = gate.lock().unwrap();
    // The piece is sent off, and the caller carries on at once.
    assert!(!live.advance(&recording[..4800 * MS], &mut asr, &HINT).unwrap());
    eventually(|| asr.busy());
    // While it is out, nothing more is looked at.
    assert!(!live.advance(&recording[..8800 * MS], &mut asr, &HINT).unwrap());
    assert_eq!(live.done(), 0);
    drop(held);
    let mut landed = false;
    eventually(|| {
        landed = live.advance(&recording[..8800 * MS], &mut asr, &HINT).unwrap();
        landed
    });
    assert_eq!(
        (live.done(), live.pieces()),
        (4400 * MS, &["first part.".to_string()][..])
    );
    // The next piece is still out when the recording ends: the end waits
    // for it, then recognises the rest.
    let pending = &recording[live.done()..9300 * MS];
    assert!(!live.advance(pending, &mut asr, &HINT).unwrap());
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!(heard.raw, "first part. second part. the rest.");
    assert_eq!(heard.pieces, 3);
    let calls = asr.lock().heard.clone();
    assert_eq!(calls[1].3, "first part.");
    assert_eq!(calls[2].3, "first part. second part.");
    assert!(asr.heard().is_empty());
}

#[test]
fn a_piece_that_fails_on_its_own_thread_is_tried_again() {
    let recording = join(&[tone(3500, 0.3), silence(1000)]);
    let mut fixed = Fixed::detecting(&[]);
    fixed.answers = vec![Err("busy".into()), Err("busy".into()), Ok("again".into())];
    let mut asr = Shared::new(fixed);
    let mut live = Live::default();
    assert!(!live.advance(&recording, &mut asr, &HINT).unwrap());
    let mut failed = None;
    eventually(|| {
        failed = live.advance(&recording, &mut asr, &HINT).err();
        failed.is_some()
    });
    assert_eq!((failed.unwrap().as_str(), live.done()), ("busy", 0));
    // Out again, and failing again, when the recording ends.
    live.looked = 0;
    assert!(!live.advance(&recording, &mut asr, &HINT).unwrap());
    assert_eq!(live.finish(&recording, &mut asr, &HINT).unwrap().unwrap().raw, "again");
}

/// Takes forever, unless told to stop.
struct Patient;

impl Recognizer for Patient {
    fn transcribe(&mut self, _: &[f32], _: &Hint) -> Result<String> {
        Ok("never".into())
    }
    fn transcribe_until(&mut self, _: &[f32], _: &Hint, stop: &AtomicBool) -> Result<String> {
        eventually(|| stop.load(Ordering::SeqCst));
        Err("stopped".into())
    }
    fn name(&self) -> &str {
        "patient"
    }
    fn detect(&mut self, audio: &[f32], _: f64) -> Option<Result<Vec<Range<usize>>>> {
        Some(Ok(crate::testing::sounding(audio)))
    }
}

#[test]
fn a_cancelled_piece_is_told_to_stop_and_holds_nothing_up() {
    let recording = join(&[tone(4000, 0.3), silence(1000)]);
    let mut asr = Shared::new(Patient);
    assert_eq!(asr.lock().transcribe(&[], &HINT).unwrap(), "never");
    let mut live = Live::default();
    assert!(!live.advance(&recording, &mut asr, &HINT).unwrap());
    eventually(|| asr.busy());
    // A new recording meanwhile does not wait for the recogniser.
    let mut next = Live::default();
    assert!(!next.advance(&recording, &mut asr, &HINT).unwrap());
    assert_eq!(next.looked, 0);
    // Cancelling the first lets it go.
    drop(live);
    eventually(|| !asr.busy());
    assert!(!next.advance(&recording, &mut asr, &HINT).unwrap());
    assert!(next.flight.is_some());
}

#[test]
fn a_failed_piece_is_tried_again() {
    let recording = join(&[tone(3500, 0.3), silence(1000)]);
    let mut asr = Fixed::detecting(&[]);
    asr.answers = vec![Err("busy".into()), Ok("again".into())];
    let mut live = Live::default();
    assert_eq!(live.advance(&recording, &mut asr, &HINT).unwrap_err(), "busy");
    assert_eq!(live.done(), 0);
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!(heard.raw, "again");
    // A detector failure is reported the same way.
    struct Broken;
    impl Recognizer for Broken {
        fn transcribe(&mut self, _: &[f32], _: &Hint) -> Result<String> {
            Ok(String::new())
        }
        fn name(&self) -> &str {
            "broken"
        }
        fn detect(&mut self, _: &[f32], _: f64) -> Option<Result<Vec<Range<usize>>>> {
            Some(Err("detector failed".into()))
        }
    }
    let mut live = Live::new(Cuts::default());
    assert_eq!(
        live.advance(&recording, &mut Broken, &HINT).unwrap_err(),
        "detector failed"
    );
    assert_eq!(Broken.transcribe(&[], &HINT).unwrap(), "");
    assert_eq!(Broken.name(), "broken");
}

#[test]
fn a_streaming_model_is_given_the_audio_as_it_comes() {
    let recording = tone(3500, 0.3);
    let mut asr = Talker::new(
        &["", "Hello there. How", "Hello there. How are you? I"],
        "Hello there. How are you? I am fine.",
    );
    let mut live = Live::default();
    // Too little to be worth feeding yet.
    assert!(!live.advance(&recording[..200 * MS], &mut asr, &HINT).unwrap());
    assert_eq!(asr.started, 0);
    // Nothing settled yet.
    assert!(!live.advance(&recording[..1000 * MS], &mut asr, &HINT).unwrap());
    assert_eq!((asr.started, live.done()), (1, 1000 * MS));
    // Each settled sentence becomes a piece, once the next one has begun.
    assert!(live.advance(&recording[1000 * MS..2000 * MS], &mut asr, &HINT).unwrap());
    assert!(live.advance(&recording[2000 * MS..3000 * MS], &mut asr, &HINT).unwrap());
    assert_eq!(live.pieces(), ["Hello there.", "How are you?"]);
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!(heard.raw, "Hello there. How are you? I am fine.");
    assert_eq!(heard.parts, ["Hello there.", "How are you?", "I am fine."]);
    assert!(!heard.revised);
    assert_eq!((heard.speech_ms, heard.pieces), (3500, 1));
    // The stream was started once and given every sample once.
    assert_eq!((asr.started, asr.fed), (1, recording.len()));
    let spans = live.take_spans();
    let feeds: Vec<_> = spans.iter().filter(|span| span.stage == Stage::Feed).collect();
    assert_eq!(feeds.len(), 4);
    assert_eq!(feeds[3].detail.chunk, Some(3));
    assert_eq!(feeds[0].detail.audio_ms, Some(1000));
    assert_eq!(spans.last().unwrap().stage, Stage::Piece);
    assert!(live.take_spans().is_empty());
    assert_eq!(asr.transcribe(&[], &HINT).unwrap(), "");
    assert_eq!(asr.name(), "talker");
}

#[test]
fn a_stream_that_changes_its_mind_or_breaks_is_taken_from_the_start() {
    let recording = tone(2500, 0.3);
    // The model hears the start differently once it has heard the end.
    let mut asr = Talker::new(&["One. Two"], "Won. Two too.");
    let mut live = Live::default();
    assert!(live.advance(&recording[..1000 * MS], &mut asr, &HINT).unwrap());
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert!(heard.revised);
    assert_eq!(heard.parts, ["Won. Two too."]);
    // The same words, but the handed sentence no longer ends there.
    let mut asr = Talker::new(&["Hello. And"], "Hello... and then.");
    let mut live = Live::default();
    assert!(live.advance(&recording[..1000 * MS], &mut asr, &HINT).unwrap());
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!(
        (heard.revised, heard.parts),
        (true, vec!["Hello... and then.".to_string()])
    );

    // A failed feed gives the stream up; the whole recording is
    // recognised at the end instead.
    let mut asr = Talker::new(&[], "never");
    asr.settles = vec![Err("The graphics card was lost".into())];
    asr.whole = "from the start".into();
    let mut live = Live::default();
    let failed = live.advance(&recording[..1000 * MS], &mut asr, &HINT).unwrap_err();
    assert_eq!(failed, "The graphics card was lost");
    assert!(!live.advance(&recording[..2000 * MS], &mut asr, &HINT).unwrap());
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!((heard.raw.as_str(), heard.revised), ("from the start", false));

    // So does a failure at the very end, after pieces were handed out.
    let mut asr = Talker::new(&["Done. And"], "");
    asr.ending = Err("The graphics card was lost".into());
    asr.whole = "Done and more.".into();
    let mut live = Live::default();
    assert!(live.advance(&recording[..1000 * MS], &mut asr, &HINT).unwrap());
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!((heard.raw.as_str(), heard.revised), ("Done and more.", true));
    let stages: Vec<Stage> = live.take_spans().iter().map(|span| span.stage).collect();
    assert_eq!(
        stages,
        [Stage::Feed, Stage::Feed, Stage::Piece, Stage::Detect, Stage::Piece]
    );
}

#[test]
fn silence_streams_to_nothing_and_a_phantom_is_dropped() {
    let quiet = silence(1500);
    let mut asr = Talker::new(&[""], "");
    let mut live = Live::default();
    assert!(!live.advance(&quiet, &mut asr, &HINT).unwrap());
    assert_eq!(live.finish(&quiet, &mut asr, &HINT).unwrap(), None);
    // Without a detector, all the audio counts as speech: not enough
    // for "Thank you." said in earnest.
    let short = tone(600, 0.3);
    let mut asr = Talker::new(&[""], "Thank you.");
    asr.detects = false;
    let mut live = Live::default();
    assert!(!live.advance(&short, &mut asr, &HINT).unwrap());
    let heard = live.finish(&short, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!((heard.raw.as_str(), heard.speech_ms), ("", 600));
    assert!(heard.parts.is_empty());
    // Words with nothing handed out before them were not revised.
    let mut asr = Talker::new(&[""], "Hi there.");
    let mut live = Live::default();
    assert!(!live.advance(&short, &mut asr, &HINT).unwrap());
    let heard = live.finish(&short, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!((heard.raw.as_str(), heard.revised), ("Hi there.", false));
}

#[test]
fn a_shared_streaming_model_is_fed_on_its_own_thread() {
    let recording = tone(2000, 0.3);
    let gate = Arc::new(Mutex::new(()));
    let mut talker = Talker::new(
        &["Fed elsewhere. Then", "Fed elsewhere. Then more"],
        "Fed elsewhere. Then more.",
    );
    talker.gate = Some(gate.clone());
    let mut asr = Shared::new(talker);
    let mut live = Live::default();
    let held = gate.lock().unwrap();
    assert!(!live.advance(&recording[..1000 * MS], &mut asr, &HINT).unwrap());
    // Still being fed: nothing to collect yet, and nothing new is sent.
    assert!(!live.advance(&recording[..1000 * MS], &mut asr, &HINT).unwrap());
    assert_eq!(live.done(), 0);
    drop(held);
    let mut settled = false;
    eventually(|| {
        settled = live
            .advance(&recording[live.done()..1000 * MS], &mut asr, &HINT)
            .unwrap();
        settled
    });
    assert_eq!(
        (live.done(), live.pieces()),
        (1000 * MS, &["Fed elsewhere.".to_string()][..])
    );
    // A release while audio is still being fed waits for it.
    assert!(!live.advance(&recording[1000 * MS..], &mut asr, &HINT).unwrap());
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!(heard.parts, ["Fed elsewhere.", "Then more."]);
    assert_eq!(asr.lock().fed, recording.len());
}

#[test]
fn a_stream_that_falls_behind_is_given_up() {
    let recording = tone(6000, 0.3);
    let gate = Arc::new(Mutex::new(()));
    let mut talker = Talker::new(&["Too slow. To"], "never");
    talker.whole = "in one go".into();
    talker.gate = Some(gate.clone());
    let mut asr = Shared::new(talker);
    let mut live = Live::default();
    // The first feed, which also warms the model up, answers in time.
    eventually(|| {
        live.advance(&recording[live.done()..1000 * MS], &mut asr, &HINT)
            .unwrap()
    });
    let held = gate.lock().unwrap();
    assert!(!live.advance(&recording[1000 * MS..1500 * MS], &mut asr, &HINT).unwrap());
    // The model is still on that half second when the speaker is six in.
    assert!(live.listening());
    assert!(!live.advance(&recording[1000 * MS..], &mut asr, &HINT).unwrap());
    // Given up: the rest of the recording need not be fetched any more.
    assert!(!live.listening());
    drop(held);
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!((heard.raw.as_str(), heard.revised), ("in one go", true));
    // Falling behind is noticed at the end too.
    let mut asr = Talker::new(&["Slow."], "never");
    asr.whole = "at the end".into();
    let mut live = Live::default();
    assert!(!live.advance(&recording[..1000 * MS], &mut asr, &HINT).unwrap());
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!(heard.raw, "at the end");
}

#[test]
fn a_feed_that_has_finished_counts_before_the_lag_is_judged() {
    let recording = tone(6000, 0.3);
    // Feeds the first second, then three and a half more, and lets the
    // second feed finish without looking at it yet.
    let start = |asr: &mut Shared<Talker>| {
        let mut live = Live::default();
        eventually(|| live.advance(&recording[live.done()..1000 * MS], asr, &HINT).unwrap());
        assert!(!live.advance(&recording[1000 * MS..4500 * MS], asr, &HINT).unwrap());
        eventually(|| !asr.busy());
        std::thread::sleep(std::time::Duration::from_millis(50));
        live
    };
    let talker = || Talker::new(&["Kept up. To", "Kept up. Too. Then"], "Kept up. Too. Then done.");
    // Counted, the model is one second behind, not four and a half.
    let mut asr = Shared::new(talker());
    let mut live = start(&mut asr);
    assert!(live.advance(&recording[1000 * MS..5500 * MS], &mut asr, &HINT).unwrap());
    assert!(live.listening());
    let heard = live.finish(&recording, &mut asr, &HINT).unwrap().unwrap();
    assert_eq!((heard.raw.as_str(), heard.revised), ("Kept up. Too. Then done.", false));
    // The same holds when the key goes up before it is looked at.
    let mut asr = Shared::new(talker());
    let mut live = start(&mut asr);
    let heard = live.finish(&recording[..5500 * MS], &mut asr, &HINT).unwrap().unwrap();
    assert_eq!((heard.raw.as_str(), heard.revised), ("Kept up. Too. Then done.", false));
}

#[test]
fn a_sentence_ends_only_once_the_next_word_has_begun() {
    assert_eq!(sentences_end("Hi. There", 0), Some(3));
    assert_eq!(sentences_end("Hi. There", 3), None);
    assert_eq!(sentences_end("Hi.", 0), None);
    assert_eq!(sentences_end("3.5 kg", 0), None);
    assert_eq!(sentences_end("Hi", 9), None);
}
