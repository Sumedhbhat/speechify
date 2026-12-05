use super::step::{dictation_audio_steps, AudioStepFactory};
use crate::asr::Recognizer;
use crate::audio::Trimmed;
use crate::Result;

pub fn run_audio(
    factories: &[&'static AudioStepFactory],
    audio: &[f32],
    detector: &mut dyn Recognizer,
) -> Result<Trimmed> {
    let mut steps = factories.iter().map(|factory| (factory.build)());
    let Some(first) = steps.next() else {
        return Ok(Trimmed {
            samples: audio.to_vec(),
            speech_ms: audio.len() as u64 * 1000 / crate::audio::RATE as u64,
            span: 0..audio.len(),
        });
    };
    let trimmed = first.apply(audio, detector)?;
    steps.try_fold(trimmed, |trimmed, step| step.apply(&trimmed.samples, detector))
}

pub fn isolate_speech(detector: &mut dyn Recognizer, audio: &[f32]) -> Result<Trimmed> {
    run_audio(dictation_audio_steps(), audio, detector)
}
