use crate::{Event, Feedback, Library, ModelFile, Platform, Recognizer, Remembering, Result, run};
use std::path::Path;

const UNKNOWN_SIZE_STEP: u64 = 8 << 20;

pub fn start(
    model: &ModelFile,
    models: &Path,
    library: &Library,
    platform: &mut impl Platform,
    feedback: &mut impl Feedback,
) -> Result<()> {
    feedback.report(Event::Loading);
    let mut last_step = None;
    let path = model.ensure(models, |received, total| {
        let step = match total {
            0 => received / UNKNOWN_SIZE_STEP,
            _ => received * 100 / total,
        };
        if last_step != Some(step) {
            last_step = Some(step);
            feedback.report(Event::Downloading { received, total });
        }
    })?;
    if last_step.is_some() {
        feedback.report(Event::Loading);
    }
    let mut recognizer = Recognizer::load(path)?;
    run(
        &mut recognizer,
        library,
        platform,
        &mut Remembering::new(library, feedback),
    )?;
    Err("Speechify can no longer hear the keyboard. Quit it and start it again.".into())
}
