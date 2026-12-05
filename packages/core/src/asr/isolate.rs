use super::Recognizer;
use crate::Result;

/// The part of a recording to recognise. Quiet recordings are first raised
/// to a normal level, so a soft voice reaches the detector and the model as
/// clearly as a loud one. A recording with no signal at all yields nothing.
pub fn isolate(recognizer: &mut dyn Recognizer, samples: &[f32]) -> Result<crate::audio::Trimmed> {
    let Some(loud) = crate::audio::normalize(samples) else { return Ok(crate::audio::Trimmed::default()) };
    let span = crate::audio::loudness_span(samples);
    let Some(found) = recognizer.detect(&loud, crate::audio::DETECTION.threshold) else {
        return Ok(crate::audio::trim(samples));
    };
    let mut regions = found?;
    // A very soft whisper can stay under the detector's usual threshold. If
    // the recording also has sustained sound above its own background, a lower
    // threshold decides: losing someone's words is worse than a stray noise.
    if regions.is_empty() && span.is_some() {
        regions = recognizer
            .detect(&loud, crate::audio::FALLBACK_THRESHOLD)
            .unwrap_or(Ok(Vec::new()))?;
    }
    // The detector decides whether anyone spoke; the cut also keeps the span
    // loudness finds, so soft whispered words at the edges survive.
    Ok(crate::audio::trim_to(&loud, &regions, span))
}
