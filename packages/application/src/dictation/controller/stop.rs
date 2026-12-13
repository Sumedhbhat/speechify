use super::Controller;
use crate::dictation::session::Event;
use crate::services::{Engines, Platform};
use speechify_core::audio::Chime;
use speechify_core::pipeline::Draft;
use speechify_core::settings::Settings;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn stop(&mut self, settings: &Settings, command: bool) {
        let _trace = self.draft.trace().enter();
        let (audio, draft, selection) = self.halt(settings, command);
        let target = self.target.clone();
        self.process(settings, audio, draft, target, command, selection);
        self.session.handle(Event::Finished, self.platform.monotonic_ms());
    }

    #[tracing::instrument(name = "stop", skip_all)]
    fn halt(&mut self, settings: &Settings, command: bool) -> (Vec<f32>, Draft, String) {
        self.apply_recording_feedback(settings, None);
        let audio = self.platform.stop_capture();
        self.unmute();
        if settings.sounds {
            self.platform.chime(Chime::Stop);
        }
        let selection = if command { self.platform.selection() } else { String::new() };
        (audio, std::mem::take(&mut self.draft), selection)
    }
}
