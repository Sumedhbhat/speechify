use speechify_core::pipeline::record::{spans, StepRun};
use speechify_core::trace::StepSpan;
use std::time::{Duration, Instant};

#[test]
fn a_step_that_changed_its_text_keeps_the_before_and_after() {
    let start = Instant::now();
    let run = StepRun::new(
        "text",
        "fillers",
        start,
        Duration::from_micros(42),
        "um hi".into(),
        "hi".into(),
    );
    assert_eq!(
        run.at(start),
        StepSpan {
            stage: "text".into(),
            step: "fillers".into(),
            at_ms: 0,
            us: 42,
            changed: true,
            before: "um hi".into(),
            after: "hi".into(),
        }
    );
}

#[test]
fn a_step_that_changed_nothing_keeps_no_text() {
    let start = Instant::now();
    let run = StepRun::new("text", "tidy", start, Duration::ZERO, "Hi.".into(), "Hi.".into());
    assert!(!run.changed);
    assert_eq!((run.before.as_str(), run.after.as_str()), ("", ""));
    let sized = StepRun::with_change(
        "audio",
        "speech",
        start,
        Duration::ZERO,
        false,
        "10 samples".into(),
        "10 samples".into(),
    );
    assert_eq!((sized.changed, sized.before.as_str()), (false, ""));
    let cut = StepRun::with_change(
        "audio",
        "speech",
        start,
        Duration::ZERO,
        true,
        "10 samples".into(),
        "4 samples".into(),
    );
    assert_eq!((cut.before.as_str(), cut.after.as_str()), ("10 samples", "4 samples"));
}

#[test]
fn records_are_timed_from_the_release_of_the_shortcut_and_ordered_by_start() {
    let released = Instant::now() + Duration::from_millis(500);
    let early = StepRun::new(
        "audio",
        "speech",
        released - Duration::from_millis(300),
        Duration::ZERO,
        String::new(),
        String::new(),
    );
    let late = StepRun::new(
        "text",
        "tidy",
        released + Duration::from_millis(20),
        Duration::from_secs(5_000),
        String::new(),
        String::new(),
    );
    let order = spans(&[late.clone(), early.clone()], released);
    assert_eq!(
        order
            .iter()
            .map(|span| (span.step.as_str(), span.at_ms))
            .collect::<Vec<_>>(),
        [("speech", -300), ("tidy", 20)]
    );
    assert_eq!(order[1].us, u32::MAX);
    assert!(spans(&[], released).is_empty());
}
