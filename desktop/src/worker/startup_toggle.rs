use super::run::Worker;
use super::teacher::Review;
use speechify_application::dictation::Event;

pub(super) fn handle(worker: &mut Worker) -> Option<Review> {
    worker.controller.handle(Event::BarClick);
    None
}
