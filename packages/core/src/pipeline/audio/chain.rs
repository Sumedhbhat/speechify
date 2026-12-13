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
        let step = trace::step("audio", factory.name).entered();
        let output = (factory.build)().apply(input, detector)?;
        let changed = input != &output.samples[..];
        trace::changed(&step, changed, &samples(input.len()), &samples(output.samples.len()));
        drop(step);
        trimmed = Some(output);
    }
    Ok(trimmed.unwrap_or_else(|| Trimmed {
        samples: audio.to_vec(),
        speech_ms: audio.len() as u64 * 1000 / crate::audio::RATE as u64,
        span: 0..audio.len(),
    }))
}

fn samples(count: usize) -> String {
    format!("{count} samples")
}

pub fn isolate_speech(detector: &mut dyn Recognizer, audio: &[f32]) -> Result<Trimmed> {
    run_audio(dictation_audio_steps(), audio, detector)
}
