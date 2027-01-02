use crate::{Timing, Transcript};
use serde::Serialize;
use ts_rs::TS;

#[derive(Clone, Debug, Serialize, TS)]
#[serde(tag = "kind", content = "data")]
#[ts(export)]
pub enum Event {
    Downloading {
        #[ts(type = "number")]
        received: u64,
        #[ts(type = "number")]
        total: u64,
    },
    Loading,
    Ready,
    Heard(Transcript),
    Polishing,
    Finished(String),
    Unpolished(String),
    Timed(Timing),
    Cancelled,
    Failed(String),
}
