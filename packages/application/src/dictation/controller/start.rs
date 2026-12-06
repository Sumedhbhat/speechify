use super::Controller;
use crate::dictation::session::Session;
use crate::services::{Engines, Platform};
use speechify_core::audio::Chime;
use speechify_core::pipeline::recognize::Live;
use speechify_core::pipeline::Draft;
use speechify_core::settings::Settings;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn start(&mut self, settings: &Settings, defer_feedback: bool, at: u64) -> bool {
        // Remember where the text is headed before the bar or anything else can take focus.
        self.target = self.platform.target();
        if self.timed_speech_settings != settings.speech {
            self.last_piece_recognition_ms = 0;
            self.timed_speech_settings = settings.speech.clone();
        }
        self.draft = Draft::new(Live::with_previous_recognition_time(self.last_piece_recognition_ms));
        if let Err(error) = self.platform.start_capture(&settings.microphone) {
            self.session = Session::new();
            self.platform.chime(Chime::Error);
            self.notice(&error, true, false);
            return false;
        }
        self.deferred_feedback = Some((at + crate::shortcuts::SETTLE_MS, None));
        if !defer_feedback {
            self.apply_recording_feedback(settings, None);
        }
        self.sync_rewrite_settings(settings);
        let mut warm = settings.clone();
        warm.rewrite.enabled &= !self.rewrite_circuit.cooling(self.platform.monotonic_ms()) || self.command;
        self.engines.warm(&warm);
        true
    }
}
