use super::Desktop;
use speechify_application::services::Time;
use speechify_core::store::Clock;

impl Time for Desktop {
    fn clock(&self) -> Clock {
        super::clock()
    }

    fn monotonic_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
}
