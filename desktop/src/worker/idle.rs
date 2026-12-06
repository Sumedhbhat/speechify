use super::run::Worker;
use super::teacher::Review;
use std::time::{Duration, Instant};
use tauri::Emitter;

pub(super) fn handle(worker: &mut Worker) -> Option<Review> {
    if !worker.controller.is_idle() {
        None
    } else if worker.last_retention_check.elapsed() > Duration::from_secs(60) {
        worker.last_retention_check = Instant::now();
        if worker.controller.apply_retention() {
            let _ = worker.app.emit("history-changed", ());
        }
        Some(Review::Due)
    } else {
        None
    }
}
