use serde::Serialize;
use std::time::{Duration, Instant};

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Progress {
    pub(super) id: String,
    pub(super) done: u64,
    pub(super) total: u64,
    pub(super) finished: bool,
    pub(super) error: String,
}

const REPORT_EVERY: Duration = Duration::from_millis(200);

pub(super) struct Throttle(pub(super) Option<Instant>);

impl Throttle {
    pub(super) fn due(&mut self) -> bool {
        let due = self.0.is_none_or(|last| last.elapsed() > REPORT_EVERY);
        if due {
            self.0 = Some(Instant::now());
        }
        due
    }
}

#[cfg(feature = "fakes")]
impl Progress {
    pub fn new(id: &str, done: u64, total: u64, finished: bool, error: &str) -> Progress {
        Progress {
            id: id.into(),
            done,
            total,
            finished,
            error: error.into(),
        }
    }
}
