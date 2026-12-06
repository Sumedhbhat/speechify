use super::Recognizer;
use crate::Result;

pub fn isolate(recognizer: &mut dyn Recognizer, samples: &[f32]) -> Result<crate::audio::Trimmed> {
    let Some(loud) = crate::audio::normalize(samples) else { return Ok(crate::audio::Trimmed::default()) };
    let span = crate::audio::loudness_span(samples);
    let Some(found) = recognizer.detect(&loud, crate::audio::DETECTION.threshold) else {
        return Ok(crate::audio::trim(samples));
    };
    let mut regions = found?;
    if regions.is_empty() && span.is_some() {
        regions = recognizer
            .detect(&loud, crate::audio::FALLBACK_THRESHOLD)
            .unwrap_or(Ok(Vec::new()))?;
    }
    Ok(crate::audio::trim_to(&loud, &regions, span))
}
