use crate::bridge::WindowFeedback;
use speechify_core::{Event, Feedback, Result, Timings};
use std::fs::File;
use std::path::Path;
use std::sync::Mutex;
use tauri::AppHandle;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::prelude::*;

const LOG: &str = "speechify.log";

pub fn install(app: &AppHandle, data: &Path) -> Result<()> {
    let log = File::create(data.join(LOG))?;
    let written = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_span_events(FmtSpan::CLOSE)
        .with_writer(Mutex::new(log))
        .with_filter(LevelFilter::INFO);
    let window = app.clone();
    let timed = Timings::new(move |timing| WindowFeedback(window.clone()).report(Event::Timed(timing)));
    tracing_subscriber::registry().with(written).with(timed).try_init()?;
    Ok(())
}
