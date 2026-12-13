use super::{Controller, Retry};
use crate::services::{Bar, Engines, Platform};
use speechify_core::pipeline::Draft;
use speechify_core::settings::Settings;
use speechify_core::store;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn discard(&mut self, settings: &Settings, keep: bool) {
        self.deferred_feedback = None;
        let (audio, draft) = {
            let _trace = self.draft.trace().enter();
            self.release()
        };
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

    #[tracing::instrument(name = "stop", skip_all)]
    fn release(&mut self) -> (Vec<f32>, Draft) {
        (self.platform.stop_capture(), std::mem::take(&mut self.draft))
    }
}
