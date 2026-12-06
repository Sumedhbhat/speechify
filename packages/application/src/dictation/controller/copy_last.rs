use super::Controller;
use crate::services::{Engines, Platform};

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn copy_last(&mut self) {
        let copied = self
            .store
            .last()
            .map(|last| self.platform.copy(last.edited.as_deref().unwrap_or(&last.text)));
        match copied {
            Some(Ok(())) => self.notice("Copied your last dictation", false, false),
            Some(Err(error)) => self.notice(&error, true, false),
            None => self.notice("Nothing to copy yet", false, false),
        }
    }
}
