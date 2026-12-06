use super::Controller;
use crate::services::{Engines, Platform};
use speechify_core::store;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn paste_last(&mut self) {
        let Some(last) = self.store.last() else {
            return self.notice("Nothing to paste yet", false, false);
        };
        let target = self.platform.target();
        if self.deliver(last.edited.as_deref().unwrap_or(&last.text), &target, false) {
            let _ = self.store.set_outcome(last.id, store::Outcome::Pasted);
        }
    }
}
