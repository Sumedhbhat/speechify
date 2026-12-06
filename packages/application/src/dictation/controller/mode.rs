use super::Controller;
use crate::services::{Bar, Engines, Platform};
use speechify_core::settings::Settings;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn mode(&mut self, settings: &Settings, command: bool, locked: bool, started: bool) {
        self.command = command;
        let bar = Bar::Listening { command, locked };
        match &mut self.deferred_feedback {
            Some((_, held)) if !locked || started => *held = Some(bar),
            _ => self.apply_recording_feedback(settings, Some(bar)),
        }
    }
}
