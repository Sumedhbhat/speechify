use super::Controller;
use crate::services::{Engines, Platform};
use speechify_core::asr::Hint;
use speechify_core::context::categorize;
use speechify_core::pipeline::Destination;
use speechify_core::settings::Settings;

impl<P: Platform, E: Engines> Controller<P, E> {
    /// Recognises what has been said so far, up to the last pause, and
    /// cleans up finished sentences, so that little is left to do when the
    /// recording stops. A failure here costs nothing: that audio is
    /// recognised again when the recording ends.
    pub(super) fn listen(&mut self, settings: &Settings) {
        if !self.draft.live.listening() {
            return;
        }
        let pending = self.platform.recorded(self.draft.live.consumed_samples());
        self.sync_rewrite_settings(settings);
        let Ok((recognizer, rewriter)) = self.engines.everyday(settings) else { return };
        let vocabulary = self.store.vocabulary();
        let hint = Hint {
            language: &settings.speech.language,
            vocabulary: &vocabulary,
            previous: "",
        };
        let advanced = matches!(self.draft.live.advance(&pending, recognizer, &hint), Ok(true));
        if self.command || !(advanced || self.draft.cleaning()) {
            return;
        }
        let into = Destination {
            target: &self.target,
            category: categorize(&self.target, &self.store.rules()),
            settings,
            store: &self.store,
            rewriter,
        };
        let now_ms = self.platform.monotonic_ms();
        self.draft.clean(&into, (&mut self.rewrite_circuit, now_ms));
    }
}
