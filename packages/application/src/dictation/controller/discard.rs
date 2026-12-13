use super::{Controller, Retry};
use crate::services::{Bar, Engines, Platform};
use speechify_core::settings::Settings;
use speechify_core::store;
use speechify_core::trace::Stage;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn discard(&mut self, settings: &Settings, keep: bool) {
        self.deferred_feedback = None;
        let stopping = self.draft.trace().child(Stage::Stop).entered();
        let audio = self.platform.stop_capture();
        let draft = std::mem::take(&mut self.draft);
        drop(stopping);
        if keep {
            self.note(settings, &draft, store::Ending::Cancelled, String::new(), audio.len());
        }
        self.unmute();
        self.retry_recording = keep.then(|| {
            let selection = if self.command { self.platform.selection() } else { String::new() };
            Retry {
                audio,
                target: self.target.clone(),
                command: self.command,
                selection,
            }
        });
        self.platform.show(Bar::Idle);
    }
}
