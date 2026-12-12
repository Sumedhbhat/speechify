use super::{Controller, Retry};
use crate::dictation::session::Event;
use crate::services::{Engines, Platform};
use speechify_core::pipeline::recognize::Live;
use speechify_core::pipeline::Draft;
use speechify_core::settings::Settings;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn retry(&mut self, settings: &Settings) {
        if let Some(Retry {
            audio,
            target,
            command,
            selection,
        }) = self.retry_recording.take()
        {
            let draft = Draft::new(Live::with_previous_recognition_time(self.last_piece_recognition_ms));
            self.process(settings, audio, draft, target, command, selection);
        }
        self.session.handle(Event::Finished, self.platform.monotonic_ms());
    }
}
