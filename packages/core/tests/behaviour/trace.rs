use speechify_core::job::Job;
use speechify_core::trace::*;
use std::time::{Duration, Instant};

pub fn traced<T>(work: impl FnOnce() -> T) -> (T, Trace) {
    let trace = Trace::new();
    let done = {
        let _inside = trace.enter();
        work()
    };
    (done, trace)
}

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

#[test]
fn stages_are_placed_around_the_release_and_sorted_by_start() {
    let trace = Trace::new();
    let piece = trace.child(Stage::Piece).entered();
    detail(
        &piece,
        Detail {
            audio_ms: Some(4000),
            words: words("one two three"),
            ..Detail::default()
        },
    );
    wait(30);
    drop(piece);
    wait(20);
    let stopping = trace.child(Stage::Stop);
    wait(5);
    drop(stopping);
    let pasting = trace.child(Stage::Paste);
    drop(pasting);
    let spans = trace.spans();
    let stages: Vec<Stage> = spans.iter().map(|span| span.stage).collect();
    assert_eq!(stages, [Stage::Piece, Stage::Stop, Stage::Paste]);
    assert!(spans[0].at_ms <= -50 && spans[0].ms >= 30, "{:?}", spans[0]);
    assert_eq!(spans[1].at_ms, 0);
    assert!(spans[2].at_ms >= 5);
    let json = serde_json::to_value(spans[0]).unwrap();
    assert_eq!(
        (
            json["stage"].clone(),
            json["chunk"].clone(),
            json["audio_ms"].clone(),
            json["words"].clone()
        ),
        ("piece".into(), 0.into(), 4000.into(), 3.into())
    );
    let back: Span = serde_json::from_value(json).unwrap();
    assert_eq!(back, spans[0]);
}

#[test]
fn without_a_release_spans_are_timed_from_when_processing_began() {
    let trace = Trace::new();
    wait(10);
    drop(trace.child(Stage::Piece));
    assert!(trace.spans()[0].at_ms >= 10);
    wait(10);
    drop(trace.child(Stage::Speech));
    let spans = trace.spans();
    assert!(spans[0].at_ms <= -10 && spans[1].at_ms == 0, "{spans:?}");
}

#[test]
fn repeated_stages_are_numbered_and_the_latest_is_known() {
    let (_, trace) = traced(|| {
        drop(stage(Stage::Feed));
        let slow = stage(Stage::Feed).entered();
        wait(15);
        drop(slow);
        drop(stage(Stage::Model));
    });
    let chunks: Vec<_> = trace
        .spans()
        .iter()
        .map(|span| (span.stage, span.detail.chunk))
        .collect();
    assert_eq!(
        chunks,
        [(Stage::Feed, Some(0)), (Stage::Feed, Some(1)), (Stage::Model, Some(0))]
    );
    assert!(trace.latest(Stage::Feed).unwrap() >= Duration::from_millis(15));
    assert_eq!(trace.latest(Stage::Paste), None);
}

#[test]
fn a_model_call_keeps_its_words_and_the_servers_timings_when_it_answers() {
    let time = ModelTime {
        load_ms: Some(1),
        prompt_ms: Some(2),
        answer_ms: Some(3),
        prompt_tokens: Some(4),
        answer_tokens: Some(5),
    };
    let (answered, trace) = traced(|| {
        let answered = ask_model("one two", || Ok(("Done.".to_string(), time)));
        let failed = ask_model("three", || Err::<(String, ModelTime), _>("down".into()));
        (answered, failed)
    });
    assert_eq!(answered.0.unwrap().0, "Done.");
    assert_eq!(answered.1.unwrap_err(), "down");
    let spans = trace.spans();
    assert_eq!((spans[0].detail.words, spans[0].detail.model), (Some(2), Some(time)));
    assert_eq!((spans[1].detail.words, spans[1].detail.model), (Some(1), None));
}

#[test]
fn steps_keep_their_text_only_when_they_changed_it() {
    let (_, trace) = traced(|| {
        let tidy = step("text", "fillers");
        changed(&tidy, true, "um hi", "hi");
        drop(tidy);
        changed(&step("audio", "speech"), false, "10 samples", "10 samples");
    });
    let steps = trace.steps();
    assert_eq!(
        steps[0],
        StepSpan {
            us: steps[0].us,
            at_ms: steps[0].at_ms,
            stage: "text".into(),
            step: "fillers".into(),
            changed: true,
            before: "um hi".into(),
            after: "hi".into(),
        }
    );
    assert_eq!(
        (steps[1].step.as_str(), steps[1].changed, steps[1].before.as_str()),
        ("speech", false, "")
    );
    assert!(trace.spans().is_empty());
}

#[test]
fn work_on_another_thread_belongs_to_the_dictation_that_started_it() {
    let (job, trace) = traced(|| {
        Job::start(|_| {
            drop(stage(Stage::Piece));
            Ok(())
        })
    });
    let other = Trace::new();
    job.wait().unwrap();
    assert_eq!(trace.spans()[0].stage, Stage::Piece);
    assert!(other.spans().is_empty());
}

#[test]
fn spans_from_other_libraries_are_not_kept() {
    let (_, trace) = traced(|| drop(tracing::info_span!(target: "elsewhere", "model")));
    assert!(trace.spans().is_empty());
}

#[test]
fn spans_outside_a_dictation_are_not_kept() {
    let trace = Trace::new();
    drop(stage(Stage::Model));
    drop(Trace::default().child(Stage::Load));
    assert!(trace.spans().is_empty() && trace.steps().is_empty());
}

#[test]
fn spans_are_placed_around_the_release_and_sorted() {
    let early = Instant::now();
    let released = early + Duration::from_millis(1500);
    let late = Timed {
        stage: Stage::Paste,
        start: released + Duration::from_millis(40),
        took: Duration::from_millis(12),
        detail: Detail::default(),
    };
    let piece = Timed {
        stage: Stage::Piece,
        start: early,
        took: Duration::from_millis(300),
        detail: Detail {
            chunk: Some(0),
            audio_ms: Some(4000),
            words: words("one two three"),
            model: None,
        },
    };
    let spans = speechify_core::trace::spans(&[late, piece], released);
    assert_eq!(
        (spans[0].stage, spans[0].at_ms, spans[0].ms),
        (Stage::Piece, -1500, 300)
    );
    assert_eq!((spans[1].stage, spans[1].at_ms, spans[1].ms), (Stage::Paste, 40, 12));
    let json = serde_json::to_value(spans[0]).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"stage": "piece", "at_ms": -1500, "ms": 300, "chunk": 0, "audio_ms": 4000, "words": 3})
    );
    let back: Span = serde_json::from_value(json).unwrap();
    assert_eq!(back, spans[0]);
}

#[test]
fn a_span_measured_now_has_its_stage_and_detail() {
    let start = Instant::now();
    let timed = Timed::since(Stage::Model, start).with(Detail {
        model: Some(ModelTime {
            prompt_tokens: Some(10),
            ..ModelTime::default()
        }),
        ..Detail::default()
    });
    let span = timed.at(start);
    assert_eq!((span.stage, span.at_ms), (Stage::Model, 0));
    assert_eq!(span.detail.model.unwrap().prompt_tokens, Some(10));
}
