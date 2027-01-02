use crate::bridge::WindowFeedback;
use speechify_core::{Event, Feedback, Library, Result};
use speechify_os::Desktop;
use tauri::{AppHandle, Manager};

pub fn spawn(app: AppHandle, library: Library) {
    std::thread::spawn(move || {
        let mut feedback = WindowFeedback(app.clone());
        if let Err(error) = start(&app, &library, &mut feedback) {
            tracing::error!(%error, "Speechify could not start dictating");
            feedback.report(Event::Failed(error.to_string()));
        }
    });
}

fn start(app: &AppHandle, library: &Library, feedback: &mut WindowFeedback) -> Result<()> {
    let models = app.path().app_data_dir()?.join("models");
    let mut desktop = Desktop::new()?;
    speechify_core::start(&models, library, &mut desktop, feedback)
}
