use crate::trace::traced;
use speechify_core::asr::{Fixed, Recognizer};
use speechify_core::audio::tone;
use speechify_core::pipeline::audio::isolate_speech;
use speechify_core::Result;

fn padded() -> Vec<f32> {
    [vec![0.0; 16_000], tone(1000, 0.3), vec![0.0; 16_000]].concat()
}

#[test]
fn the_speech_step_cuts_the_silence_around_speech_and_records_the_change() {
    let audio = padded();
    let mut detector = Fixed::detecting(&[]);
    let (trimmed, trace) = traced(|| isolate_speech(&mut detector, &audio));
    let (trimmed, record) = (trimmed.unwrap(), trace.steps());
    assert!(trimmed.samples.len() < audio.len() && trimmed.samples.len() >= 16_000);
    assert_eq!(trimmed.speech_ms, 1000);
    assert_eq!(record.len(), 1);
    let run = &record[0];
    assert_eq!(
        (run.stage.as_str(), run.step.as_str(), run.changed),
        ("audio", "speech", true)
    );
    assert_eq!(run.before, "48000 samples");
    assert_eq!(run.after, format!("{} samples", trimmed.samples.len()));
}

#[test]
fn an_audio_step_that_changes_nothing_is_recorded_without_its_sizes() {
    let audio = tone(500, 0.3);
    let (trimmed, trace) = traced(|| isolate_speech(&mut Fixed::new(&[]), &audio));
    let (trimmed, record) = (trimmed.unwrap(), trace.steps());
    assert_eq!(trimmed.samples, audio);
    assert_eq!(
        (
            record[0].step.as_str(),
            record[0].changed,
            record[0].before.as_str(),
            record[0].after.as_str()
        ),
        ("speech", false, "", "")
    );
}

#[test]
fn a_failing_detector_reports_the_error_and_records_the_attempt() {
    struct Broken;
    impl Recognizer for Broken {
        fn transcribe(&mut self, _: &[f32], _: &speechify_core::asr::Hint) -> Result<String> {
            Ok(String::new())
        }
        fn name(&self) -> &str {
            "broken"
        }
        fn detect(&mut self, _: &[f32], _: f64) -> Option<Result<Vec<std::ops::Range<usize>>>> {
            Some(Err("detector failed".into()))
        }
    }
    let (failed, trace) = traced(|| isolate_speech(&mut Broken, &padded()));
    assert_eq!(failed.unwrap_err(), "detector failed");
    let steps: Vec<_> = trace.steps().into_iter().map(|run| (run.step, run.changed)).collect();
    assert_eq!(steps, [("speech".to_string(), false)]);
    assert_eq!(Broken.transcribe(&[], &Default::default()).unwrap(), "");
    assert_eq!(Broken.name(), "broken");
}
