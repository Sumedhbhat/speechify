use speechify_core::store::Clock;

pub trait Time {
    fn clock(&self) -> Clock;
    fn monotonic_ms(&self) -> u64;
}
