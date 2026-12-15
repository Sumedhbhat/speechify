use crate::{Event, Feedback, ModelFile, Platform, Recognizer, Result, run};
use std::path::Path;

pub fn start(models: &Path, platform: &mut impl Platform, feedback: &mut impl Feedback) -> Result<()> {
    let model = ModelFile::reference();
    let mut last_percent = None;
    let path = model.ensure(models, |received, total| {
        let percent = (received * 100).checked_div(total);
        if percent != last_percent {
            last_percent = percent;
            feedback.report(Event::Downloading { received, total });
        }
    })?;
    feedback.report(Event::Loading);
    let mut recognizer = Recognizer::load(path)?;
    run(&mut recognizer, platform, feedback)
}
