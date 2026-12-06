use super::Controller;
use crate::services::{Bar, Engines, Platform};
use speechify_core::audio::Chime;
use speechify_core::settings::Settings;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn apply_recording_feedback(&mut self, settings: &Settings, bar: Option<Bar>) {
        let mut bar = bar;
        if let Some((_, held)) = self.deferred_feedback.take() {
            if settings.mute_while_dictating {
                self.platform.mute(true);
                self.muted = true;
            }
            if settings.sounds {
                self.platform.chime(Chime::Start);
            }
            bar = bar.or(held);
        }
        if let Some(bar) = bar {
            self.platform.show(bar);
        }
    }

    pub(super) fn unmute(&mut self) {
        if self.muted {
            self.platform.mute(false);
            self.muted = false;
        }
    }
}
