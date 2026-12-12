use super::run::Worker;
use super::teacher::Review;
use speechify_application::dictation::Event;
use speechify_application::services::Bar;
use speechify_application::shortcuts::Bind;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub(super) fn handle(worker: &mut Worker, event: Event, queued_at: Instant, occurred_at: Instant) -> Option<Review> {
    worker.state.queued_inputs.fetch_sub(1, Ordering::SeqCst);
    if queued_at >= worker.accept_after || matches!(event, Event::Up(_)) {
        let was_idle = worker.controller.is_idle();
        let began = Instant::now();
        let input_age_ms = occurred_at.elapsed().as_millis() as u64;
        crate::diagnostics::trace_duration("input.handle", || {
            worker.controller.handle_with_input_age(event, input_age_ms)
        });
        if worker.controller.is_idle() && (!was_idle || began.elapsed() >= Duration::from_millis(100)) {
            worker.accept_after = Instant::now();
        }
    } else if matches!(
        event,
        Event::BarClick | Event::Down(Bind::PushToTalk | Bind::HandsFree | Bind::Command)
    ) {
        crate::diagnostics::event("input.stale", "discarded");
        crate::shell::show_bar(
            worker.app,
            &Bar::Notice {
                message: "Speechify was busy. Try the shortcut again.".into(),
                error: false,
                undo: false,
            },
        );
    }
    None
}
