use super::run::Worker;
use super::teacher::Review;
use std::time::Instant;
use tauri::Emitter;

pub(super) fn handle(worker: &mut Worker) -> Option<Review> {
    worker.reload = true;
    None
}

pub(super) fn apply(worker: &mut Worker) {
    if worker.controller.apply_retention() {
        let _ = worker.app.emit("history-changed", ());
    }
    worker.controller.engines.preload(&worker.controller.settings());
    worker.reload = false;
    worker.accept_after = Instant::now();
}
