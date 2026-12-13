use crate::trace::traced;
use speechify_core::asr::{Fixed, Recognizer};
use speechify_core::audio::{tone, Trimmed};
use speechify_core::pipeline::audio::steps::speech;
use speechify_core::pipeline::audio::{
    dictation_audio_steps, isolate_speech, run_audio, sorted, AudioStep, AudioStepFactory,
};
use speechify_core::pipeline::teacher::{self, teacher_audio_steps};
use speechify_core::Result;

fn padded() -> Vec<f32> {
    [vec![0.0; 16_000], tone(1000, 0.3), vec![0.0; 16_000]].concat()
}

struct Unchanged;

impl AudioStep for Unchanged {
    fn apply(&self, audio: &[f32], _: &mut dyn Recognizer) -> Result<Trimmed> {
        Ok(Trimmed {
            samples: audio.to_vec(),
            speech_ms: 0,
            span: 0..audio.len(),
        })
    }
}

struct Halve;

impl AudioStep for Halve {
    fn apply(&self, audio: &[f32], _: &mut dyn Recognizer) -> Result<Trimmed> {
        let half = audio.len() / 2;
        Ok(Trimmed {
            samples: audio[..half].to_vec(),
            speech_ms: half as u64 / 16,
            span: 0..half,
        })
    }
}

static UNCHANGED: AudioStepFactory = AudioStepFactory {
    name: "unchanged",
    priority: 30,
    build: || Box::new(Unchanged),
};

static HALVE: AudioStepFactory = AudioStepFactory {
    name: "halve",
    priority: 20,
    build: || Box::new(Halve),
};

#[test]
fn the_speech_step_cuts_the_silence_around_speech_and_records_the_change() {
    let audio = padded();
    let mut detector = Fixed::detecting(&[]);
    let (trimmed, trace) = traced(|| run_audio(&[&speech::STEP], &audio, &mut detector));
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
fn audio_steps_run_in_turn_on_the_last_ones_output() {
    let audio = tone(1000, 0.3);
    let mut detector = Fixed::new(&[]);
    let (trimmed, trace) = traced(|| run_audio(&[&HALVE, &HALVE], &audio, &mut detector));
    let (trimmed, record) = (trimmed.unwrap(), trace.steps());
    assert_eq!(trimmed.samples.len(), 4000);
    let sizes: Vec<_> = record
        .iter()
        .map(|run| (run.before.as_str(), run.after.as_str()))
        .collect();
    assert_eq!(
        sizes,
        [("16000 samples", "8000 samples"), ("8000 samples", "4000 samples")]
    );
}

#[test]
fn an_audio_step_that_changes_nothing_is_recorded_without_its_sizes() {
    let audio = tone(500, 0.3);
    let (trimmed, trace) = traced(|| run_audio(&[&UNCHANGED], &audio, &mut Fixed::new(&[])));
    let (trimmed, record) = (trimmed.unwrap(), trace.steps());
    assert_eq!(trimmed.samples, audio);
    assert_eq!(
        (
            record[0].step.as_str(),
            record[0].changed,
            record[0].before.as_str(),
            record[0].after.as_str()
        ),
        ("unchanged", false, "", "")
    );
}

#[test]
fn without_audio_steps_the_recording_passes_through_whole() {
    let audio = tone(500, 0.3);
    let (trimmed, trace) = traced(|| run_audio(&[], &audio, &mut Fixed::new(&[])));
    let trimmed = trimmed.unwrap();
    assert_eq!(trimmed.samples, audio);
    assert_eq!((trimmed.speech_ms, trimmed.span), (500, 0..8000));
    assert!(trace.steps().is_empty());
    let trimmed = run_audio(&[&HALVE], &audio, &mut Fixed::new(&[])).unwrap();
    assert_eq!(trimmed.samples.len(), 4000);
}

#[test]
fn a_failing_detector_stops_the_audio_steps() {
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
    let (failed, trace) = traced(|| run_audio(&[&speech::STEP, &HALVE], &padded(), &mut Broken));
    assert_eq!(failed.unwrap_err(), "detector failed");
    let steps: Vec<_> = trace.steps().into_iter().map(|run| (run.step, run.changed)).collect();
    assert_eq!(steps, [("speech".to_string(), false)]);
    assert_eq!(Broken.transcribe(&[], &Default::default()).unwrap(), "");
    assert_eq!(Broken.name(), "broken");
}

#[test]
fn dictations_and_the_teacher_both_isolate_speech_the_same_way() {
    assert_eq!(dictation_audio_steps().len(), 1);
    assert_eq!(dictation_audio_steps()[0].name, "speech");
    assert_eq!(teacher_audio_steps().len(), 1);
    assert_eq!(teacher_audio_steps()[0].name, "speech");
    let audio = padded();
    let live = isolate_speech(&mut Fixed::detecting(&[]), &audio).unwrap();
    let nightly = teacher::isolate_speech(&mut Fixed::detecting(&[]), &audio).unwrap();
    assert_eq!(live, nightly);
}

#[test]
fn audio_steps_are_ordered_by_priority_then_name() {
    let order: Vec<_> = sorted([&UNCHANGED, &speech::STEP, &HALVE].into_iter())
        .iter()
        .map(|step| step.name)
        .collect();
    assert_eq!(order, ["speech", "halve", "unchanged"]);
}
