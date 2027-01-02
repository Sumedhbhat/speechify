use super::Controller;
use crate::services::{Engines, Platform};
use crate::storage::Recordings;
use speechify_core::pipeline::Draft;
use speechify_core::settings::{Retention, Settings};
use speechify_core::store::{self, Clock};
use speechify_core::Result;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn note(
        &mut self,
        settings: &Settings,
        draft: &Draft,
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
            trace: draft.trace().spans(),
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
            let name = Recordings::name(&format!("{}-{}", clock.now, self.platform.monotonic_ms() % 100_000));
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
        let forgotten = self.forget_reviewed_audio(&settings);
        if expired.is_empty() {
            return forgotten;
        }
        for stale in self.store.delete_dictations(Some(&expired)).unwrap_or_default() {
            self.platform.delete_audio(&stale);
        }
        true
    }

    fn forget_reviewed_audio(&mut self, settings: &Settings) -> bool {
        let Some(before) = settings.reviewed_audio.cutoff(self.platform.clock().now) else {
            return false;
        };
        let mut forgotten = false;
        for (id, name) in self.store.reviewed_recordings(before).unwrap_or_default() {
            self.platform.delete_audio(&name);
            forgotten |= self.store.forget_recording(id, &name).unwrap_or(false);
        }
        forgotten
    }
}
