use super::Controller;
use crate::services::{Engines, Platform};
use speechify_core::settings::Retention;
use speechify_core::{teacher, Result};

impl<P: Platform, E: Engines> Controller<P, E> {
    /// Runs the nightly review if it is due and the app is idle. Returns the
    /// report when a review ran. `keep_going` lets the shell stop it the
    /// moment the user wants to dictate.
    pub fn review_if_due(&mut self, force: bool, keep_going: &dyn Fn() -> bool) -> Option<Result<teacher::Report>> {
        let settings = self.store.settings();
        let clock = self.platform.clock();
        let last_run = crate::review::last_run(&self.store);
        if !self.is_idle()
            || settings.retention == Retention::Never
            || !(force || teacher::due(&settings, last_run, clock))
        {
            return None;
        }
        if self.store.pending_review(1).unwrap_or_default().is_empty() {
            crate::review::finished(&self.store, clock.now);
            return Some(Ok(teacher::Report::default()));
        }
        let platform = &self.platform;
        let result = self.engines.teacher(&settings).and_then(|(recognizer, rewriter)| {
            teacher::review(
                &self.store,
                &settings,
                recognizer,
                rewriter,
                &|name| platform.load_audio(name),
                clock,
                keep_going,
            )
        });
        if let Ok(report) = &result {
            if keep_going() {
                crate::review::finished(&self.store, clock.now);
            }
            crate::review::save_report(&self.store, report);
        }
        Some(result)
    }
}
