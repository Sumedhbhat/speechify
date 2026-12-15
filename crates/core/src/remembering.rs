use crate::{Event, Feedback, Library};

pub struct Remembering<'a, F> {
    library: &'a Library,
    inner: &'a mut F,
}

impl<'a, F: Feedback> Remembering<'a, F> {
    pub fn new(library: &'a Library, inner: &'a mut F) -> Remembering<'a, F> {
        Remembering { library, inner }
    }
}

impl<F: Feedback> Feedback for Remembering<'_, F> {
    fn report(&mut self, event: Event) {
        let recorded = match &event {
            Event::Finished(text) if !text.is_empty() => self.library.record(text).err(),
            _ => None,
        };
        self.inner.report(event);
        if let Some(error) = recorded {
            self.inner
                .report(Event::Failed(format!("could not save the dictation: {error}")));
        }
    }
}
