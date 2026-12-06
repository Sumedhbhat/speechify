use super::step::{dictation_audio_steps, AudioStepFactory};
use crate::asr::Recognizer;
use crate::audio::Trimmed;
use crate::pipeline::record::StepRun;
use crate::Result;
use std::time::Instant;

pub fn run_audio(
    factories: &[&'static AudioStepFactory],
    audio: &[f32],
    detector: &mut dyn Recognizer,
    mut record: Option<&mut Vec<StepRun>>,
) -> Result<Trimmed> {
    let mut trimmed: Option<Trimmed> = None;
    for factory in factories {
        let input = trimmed.as_ref().map_or(audio, |trimmed| &trimmed.samples[..]);
        let start = Instant::now();
        let output = (factory.build)().apply(input, detector)?;
        if let Some(record) = record.as_deref_mut() {
            let took = start.elapsed();
            let changed = input != &output.samples[..];
            let (before, after) = if changed {
                (samples(input.len()), samples(output.samples.len()))
            } else {
                (String::new(), String::new())
            };
            record.push(StepRun {
                stage: "audio",
                step: factory.name,
                start,
                took,
                changed,
                before,
                after,
            });
        }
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

pub fn isolate_speech(detector: &mut dyn Recognizer, audio: &[f32], record: &mut Vec<StepRun>) -> Result<Trimmed> {
    run_audio(dictation_audio_steps(), audio, detector, Some(record))
}
