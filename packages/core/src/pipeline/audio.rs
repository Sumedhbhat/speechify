use crate::asr::{isolate, Recognizer};
use crate::audio::Trimmed;
use crate::{trace, Result};

#[tracing::instrument(
    name = "step",
    skip_all,
    fields(stage = %"audio", step = %"speech", changed, before, after)
)]
pub fn isolate_speech(detector: &mut dyn Recognizer, audio: &[f32]) -> Result<Trimmed> {
    let trimmed = isolate(detector, audio)?;
    if trace::recording() {
        trace::changed(
            audio != trimmed.samples,
            &format!("{} samples", audio.len()),
            &format!("{} samples", trimmed.samples.len()),
        );
    }
    Ok(trimmed)
}
