use crate::bridge::WindowFeedback;
use speechify_core::{Event, Feedback, Result, Timings};
use std::path::Path;
use tauri::{AppHandle, Manager, Runtime};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::prelude::*;

const LOG: &str = "speechify";
const DAYS_KEPT: usize = 3;

struct LogWriter(#[expect(dead_code, reason = "dropping the guard stops the log writer")] WorkerGuard);

pub fn install<R: Runtime>(app: &AppHandle<R>, data: &Path) -> Result<()> {
    let window = app.clone();
    let timed = Timings::new(move |timing| WindowFeedback(window.clone()).report(Event::Timed(timing)));
    let file = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(LOG)
        .filename_suffix("log")
        .max_log_files(DAYS_KEPT)
        .build(data);
    let written = match file {
        Ok(file) => {
            let (writer, guard) = tracing_appender::non_blocking(file);
            app.manage(LogWriter(guard));
            let layer = tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_span_events(FmtSpan::CLOSE)
                .with_writer(writer)
                .with_filter(LevelFilter::INFO);
            Some(layer)
        }
        Err(error) => {
            eprintln!("speechify: no log file in {}: {error}", data.display());
            None
        }
    };
    tracing_subscriber::registry().with(written).with(timed).try_init()?;
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        tracing::error!(%panic, "Speechify panicked");
        previous(panic);
    }));
    Ok(())
}
