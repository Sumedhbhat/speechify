use super::Controller;
use crate::dictation::session::Notice;
use crate::services::{Bar, Engines, Platform};

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn notify(&mut self, notice: Notice) {
        match notice {
            Notice::StillProcessing => self.notice("Still working on your last dictation", false, false),
            Notice::LimitWarning => self.notice("One minute left: dictations can be up to 20 minutes", false, false),
            Notice::LimitReached => {
                self.notice("Reached the 20-minute limit; transcribing what you said", false, false)
            }
            Notice::Cancelled => self.notice("Dictation cancelled", false, true),
        }
    }

    pub(super) fn notice(&mut self, message: &str, error: bool, undo: bool) {
        self.platform.show(Bar::Notice {
            message: message.into(),
            error,
            undo,
        });
    }
}
