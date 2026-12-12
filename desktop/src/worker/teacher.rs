use super::run::Worker;
use std::sync::atomic::Ordering;
use std::time::Instant;
use tauri::Emitter;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Review {
    Due,
    Forced,
}

pub(super) fn handle() -> Option<Review> {
    Some(Review::Forced)
}

pub(super) fn review(worker: &mut Worker, review: Review) {
    let forced = review == Review::Forced;
    let state = worker.state;
    state.teacher_running.store(true, Ordering::Relaxed);
    let result = if state.queued_inputs.load(Ordering::SeqCst) == 0 {
        worker.controller.review_if_due(forced, &|| {
            state.queued_inputs.load(Ordering::SeqCst) == 0 && !state.quitting.load(Ordering::SeqCst)
        })
    } else {
        None
    };
    worker.controller.engines.release_teacher();
    if result.is_some() {
        worker.accept_after = Instant::now();
    }
    state.teacher_running.store(false, Ordering::Relaxed);
    if let Some(result) = result {
        let payload = match result {
            Ok(report) => serde_json::json!({ "report": report, "error": "" }),
            Err(error) => serde_json::json!({ "report": null, "error": error }),
        };
        let _ = worker.app.emit("teacher-finished", payload);
        let _ = worker.app.emit("history-changed", ());
    } else if forced {
        let _ = worker.app.emit(
            "teacher-finished",
            serde_json::json!({ "report": null, "error": "Finish dictating first, then try again." }),
        );
    }
}
