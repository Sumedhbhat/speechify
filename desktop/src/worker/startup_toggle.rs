use super::run::Worker;
use speechify_application::dictation::Event;

pub(super) fn handle(worker: &mut Worker) -> Option<bool> {
    worker.controller.handle(Event::BarClick);
    None
}
