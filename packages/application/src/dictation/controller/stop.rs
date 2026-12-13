use super::Controller;
use crate::dictation::session::Event;
use crate::services::{Engines, Platform};
use speechify_core::audio::Chime;
use speechify_core::settings::Settings;
use speechify_core::trace::Stage;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn stop(&mut self, settings: &Settings, command: bool) {
        let stopping = self.draft.trace().child(Stage::Stop).entered();
        self.apply_recording_feedback(settings, None);
        let audio = self.platform.stop_capture();
        self.unmute();
        if settings.sounds {
            self.platform.chime(Chime::Stop);
        }
        let target = self.target.clone();
        let selection = if command { self.platform.selection() } else { String::new() };
        let draft = std::mem::take(&mut self.draft);
        drop(stopping);
        self.process(settings, audio, draft, target, command, selection);
        self.session.handle(Event::Finished, self.platform.monotonic_ms());
    }
}
