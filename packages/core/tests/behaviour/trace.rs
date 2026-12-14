use speechify_core::job::Job;
use speechify_core::trace::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::span::{Attributes, Id, Record};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::registry::Registry;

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

#[tracing::instrument(target = "speechify", name = "piece", skip_all, fields(audio_ms, words))]
fn piece(work: impl FnOnce()) {
    work()
}

#[tracing::instrument(target = "speechify", name = "stop", skip_all)]
fn stop(work: impl FnOnce()) {
    work()
}

#[tracing::instrument(target = "speechify", name = "paste", skip_all)]
fn paste() {}

#[tracing::instrument(target = "speechify", name = "speech", skip_all)]
fn speech() {}

#[tracing::instrument(
    target = "speechify",
    name = "speech",
    skip_all,
    fields(dictation.language = %language, dictation.channels = 2_u64, unrelated = "private")
)]
fn recognize(language: &str) {}

#[test]
fn function_fields_belong_to_their_dictation_without_adding_stages() {
    let trace = Trace::new();
    let _inside = trace.enter();
    recognize("en");
    let (_, other) = traced(|| recognize("es"));
    assert_eq!(
        trace.metadata::<serde_json::Value>().unwrap(),
        serde_json::json!({"language": "en", "channels": 2})
    );
    assert_eq!(other.metadata::<serde_json::Value>().unwrap()["language"], "es");
    let spans = trace.spans();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].stage, Stage::Speech);
    assert_eq!(
        spans[0].detail,
        Detail {
            chunk: Some(0),
            ..Detail::default()
        }
    );
    assert!(trace.steps().is_empty());
}

#[tracing::instrument(target = "speechify", name = "feed", skip_all)]
fn feed(work: impl FnOnce()) {
    work()
}

#[tracing::instrument(
    target = "speechify",
    name = "step",
    skip_all,
    fields(stage = %of, step = %name, changed, before, after)
)]
fn step(of: &str, name: &str, before: &str, after: &str) {
    changed(before != after, before, after);
}

#[test]
fn stages_are_placed_around_the_release_and_sorted_by_start() {
    let (_, trace) = traced(|| {
        piece(|| {
            detail(Detail {
                audio_ms: Some(4000),
                words: words("one two three"),
                ..Detail::default()
            });
            wait(30);
        });
        wait(20);
        stop(|| wait(5));
        paste();
    });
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
    let _inside = trace.enter();
    wait(10);
    piece(|| {});
    assert!(trace.spans()[0].at_ms >= 10);
    wait(10);
    speech();
    let spans = trace.spans();
    assert!(spans[0].at_ms <= -10 && spans[1].at_ms == 0, "{spans:?}");
}

#[test]
fn repeated_stages_are_numbered_and_the_latest_is_known() {
    let (_, trace) = traced(|| {
        feed(|| {});
        feed(|| wait(15));
        let _ = ask_model("", || Ok(((), ModelTime::default())));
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
        step("text", "fillers", "um hi", "hi");
        step("audio", "speech", "10 samples", "10 samples");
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
            piece(|| {});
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
    let _also_listening = tracing::Dispatch::new(Registry::default());
    let (_, trace) = traced(|| drop(tracing::info_span!(target: "elsewhere", "model")));
    assert!(trace.spans().is_empty());
}

#[derive(Clone, Default)]
struct Host(Arc<Mutex<Vec<String>>>);

impl<S: tracing::Subscriber> Layer<S> for Host {
    fn on_new_span(&self, attributes: &Attributes<'_>, _: &Id, _: Context<'_, S>) {
        let mut seen = self.0.lock().unwrap();
        seen.push(format!("{} {attributes:?}", attributes.metadata().target()));
    }

    fn on_record(&self, _: &Id, values: &Record<'_>, _: Context<'_, S>) {
        self.0.lock().unwrap().push(format!("{values:?}"));
    }
}

#[test]
fn an_application_subscriber_neither_takes_the_trace_nor_sees_what_was_said() {
    let host = Host::default();
    let _installed = tracing::subscriber::set_default(Registry::default().with(host.clone()));
    let (job, trace) = traced(|| {
        step("text", "fillers", "um the secret plan", "The secret plan.");
        Job::start(|_| {
            piece(|| {});
            Ok(())
        })
    });
    job.wait().unwrap();
    assert!(host.0.lock().unwrap().is_empty());
    step("text", "fillers", "um a preview", "A preview.");
    tracing::info_span!(target: "elsewhere", "host").in_scope(|| {});
    assert_eq!(trace.spans()[0].stage, Stage::Piece);
    assert_eq!(trace.steps()[0].before, "um the secret plan");
    let seen = host.0.lock().unwrap();
    assert!(seen.iter().all(|line| !line.contains("preview")), "{seen:?}");
    assert!(seen.iter().any(|line| line.starts_with("speechify")), "{seen:?}");
    assert!(seen.iter().any(|line| line.starts_with("elsewhere")), "{seen:?}");
}

#[tracing::instrument(target = "speechify", name = "scan", skip_all)]
fn scan() {}

#[test]
fn a_span_first_reached_outside_a_dictation_is_still_kept_inside_one() {
    drop(Trace::new());
    scan();
    let (_, trace) = traced(scan);
    assert_eq!(trace.spans()[0].stage, Stage::Scan);
}

#[test]
fn spans_outside_a_dictation_are_not_kept() {
    let trace = Trace::new();
    piece(|| {});
    step("text", "fillers", "um", "");
    assert!(trace.spans().is_empty() && trace.steps().is_empty());
}
