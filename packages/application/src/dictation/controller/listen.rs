use super::Controller;
use crate::services::{Engines, Platform};
use speechify_core::pipeline::DictationPipeline;
use speechify_core::settings::Settings;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn listen(&mut self, settings: &Settings) {
        if !self.draft.live.listening() {
            return;
        }
        let pending = self.platform.recorded(self.draft.live.consumed_samples());
        self.sync_rewrite_settings(settings);
        let Ok((recognizer, rewriter)) = self.engines.everyday(settings) else { return };
        let now_ms = self.platform.monotonic_ms();
        DictationPipeline::new(settings, &self.store, recognizer, rewriter).listen(
            &mut self.draft,
            &pending,
            &self.target,
            self.command,
            (&mut self.rewrite_circuit, now_ms),
        );
    }
}
