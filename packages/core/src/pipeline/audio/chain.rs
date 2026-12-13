use super::step::{dictation_audio_steps, AudioStepFactory};
use crate::asr::Recognizer;
use crate::audio::Trimmed;
use crate::trace;
use crate::Result;

pub fn run_audio(
    factories: &[&'static AudioStepFactory],
    audio: &[f32],
    detector: &mut dyn Recognizer,
) -> Result<Trimmed> {
    let mut trimmed: Option<Trimmed> = None;
    for factory in factories {
        let input = trimmed.as_ref().map_or(audio, |trimmed| &trimmed.samples[..]);
        trimmed = Some(apply(factory, input, detector)?);
    }
    Ok(trimmed.unwrap_or_else(|| Trimmed {
        samples: audio.to_vec(),
        speech_ms: audio.len() as u64 * 1000 / crate::audio::RATE as u64,
        span: 0..audio.len(),
    }))
}

#[tracing::instrument(
    name = "step",
    skip_all,
    fields(stage = %"audio", step = %factory.name, changed, before, after)
)]
fn apply(factory: &AudioStepFactory, input: &[f32], detector: &mut dyn Recognizer) -> Result<Trimmed> {
    let output = (factory.build)().apply(input, detector)?;
    let changed = input != &output.samples[..];
    trace::changed(changed, &samples(input.len()), &samples(output.samples.len()));
    Ok(output)
}

fn samples(count: usize) -> String {
    format!("{count} samples")
}

pub fn isolate_speech(detector: &mut dyn Recognizer, audio: &[f32]) -> Result<Trimmed> {
    run_audio(dictation_audio_steps(), audio, detector)
}
