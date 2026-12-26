use speechify_core::{Event, Feedback};

#[derive(Default)]
pub struct Events {
    pub heard_before_finish: usize,
    pub finished: Vec<String>,
    pub cancelled: usize,
}

impl Feedback for Events {
    fn report(&mut self, event: Event) {
        match event {
            Event::Heard(_) if self.finished.is_empty() => self.heard_before_finish += 1,
            Event::Finished(text) => self.finished.push(text),
            Event::Cancelled => self.cancelled += 1,
            Event::Failed(error) => panic!("dictation failed: {error}"),
            _ => {}
        }
    }
}
