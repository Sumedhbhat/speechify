use super::Controller;
use crate::dictation::session::Event;
use crate::services::{Engines, Platform};
use speechify_core::audio::Chime;
use speechify_core::settings::Settings;
use speechify_core::trace::{Stage, Timed};
use std::time::Instant;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn stop(&mut self, settings: &Settings, command: bool) {
        let released = Instant::now();
        self.apply_recording_feedback(settings, None);
        let audio = self.platform.stop_capture();
        self.unmute();
        if settings.sounds {
            self.platform.chime(Chime::Stop);
        }
        let target = self.target.clone();
        let selection = if command { self.platform.selection() } else { String::new() };
        let mut draft = std::mem::take(&mut self.draft);
        draft.released = Some(released);
        draft.mark(Timed::since(Stage::Stop, released));
        self.process(settings, audio, draft, target, command, selection);
        self.session.handle(Event::Finished, self.platform.monotonic_ms());
    }
}
