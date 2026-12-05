use speechify_core::trace::*;
use std::time::{Duration, Instant};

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
    let spans = spans(&[late, piece], released);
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
