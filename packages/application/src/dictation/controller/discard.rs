use super::{Controller, Retry};
use crate::services::{Bar, Engines, Platform};
use speechify_core::settings::Settings;
use speechify_core::store;
use speechify_core::trace::{Stage, Timed};
use std::time::Instant;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn discard(&mut self, settings: &Settings, keep: bool) {
        self.deferred_feedback = None;
        let released = Instant::now();
        let audio = self.platform.stop_capture();
        let mut draft = std::mem::take(&mut self.draft);
        draft.released = Some(released);
        draft.mark(Timed::since(Stage::Stop, released));
        if keep {
            self.note(
                settings,
                &mut draft,
                store::Ending::Cancelled,
                String::new(),
                audio.len(),
            );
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
