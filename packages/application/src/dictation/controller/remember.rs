use super::Controller;
use crate::services::{Engines, Platform};
use speechify_core::pipeline::Draft;
use speechify_core::settings::{Retention, Settings};
use speechify_core::store::{self, Clock};
use speechify_core::Result;
use std::time::Instant;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn note(
        &mut self,
        settings: &Settings,
        draft: &mut Draft,
        ending: store::Ending,
        error: String,
        samples: usize,
    ) {
        if settings.retention == Retention::Never {
            return;
        }
        let clock = self.platform.clock();
        let _ = self.store.prune_attempts(settings.retention, clock);
        let _ = self.store.add_attempt(&store::Attempt {
            created_at: clock.now,
            offset_min: clock.offset_min,
            ending,
            duration_ms: (samples as u64 * 1000 / speechify_core::audio::RATE as u64) as u32,
            error,
            trace: draft.trace(Instant::now()),
            ..store::Attempt::default()
        });
    }

    pub(super) fn remember(
        &mut self,
        settings: &Settings,
        record: &mut store::Dictation,
        audio: &[f32],
        clock: Clock,
    ) -> Result<bool> {
        for stale in self.store.prune(settings.retention, clock)? {
            self.platform.delete_audio(&stale);
        }
        if settings.retention == Retention::Never {
            return Ok(false);
        }
        if settings.keep_audio {
            let name = format!("{}-{}.wav", clock.now, self.platform.monotonic_ms() % 100_000);
            // The whole recording is kept: the nightly review finds the
            // speech again itself, and quiet speech must not be cut here.
            if self.platform.save_audio(&name, audio).is_ok() {
                record.audio = name;
            }
        }
        if let Err(error) = self.store.add_dictation(record) {
            if !record.audio.is_empty() {
                self.platform.delete_audio(&record.audio);
            }
            return Err(error);
        }
        Ok(true)
    }

    pub fn apply_retention(&mut self) -> bool {
        let settings = self.store.settings();
        let _ = self.store.prune_attempts(settings.retention, self.platform.clock());
        let expired = self
            .store
            .expired(settings.retention, self.platform.clock())
            .unwrap_or_default();
        if expired.is_empty() {
            return false;
        }
        for stale in self.store.delete_dictations(Some(&expired)).unwrap_or_default() {
            self.platform.delete_audio(&stale);
        }
        true
    }
}
