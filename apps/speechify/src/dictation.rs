use crate::Computer;
use crate::bridge::WindowFeedback;
use speechify_core::{Event, Feedback, Library, Result};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Runtime};

pub fn spawn<R: Runtime>(app: AppHandle<R>, library: Library, models: PathBuf, computer: impl Computer<R>) {
    std::thread::spawn(move || {
        let mut feedback = WindowFeedback(app);
        if let Err(error) = start(&computer, &library, &models, &mut feedback) {
            tracing::error!(%error, "Speechify could not start dictating");
            feedback.report(Event::Failed(error.to_string()));
        }
    });
}

fn start<R: Runtime>(
    computer: &impl Computer<R>,
    library: &Library,
    models: &Path,
    feedback: &mut WindowFeedback<R>,
) -> Result<()> {
    let mut platform = computer.platform()?;
    speechify_core::start(&computer.speech_model(), models, library, &mut platform, feedback)
}
