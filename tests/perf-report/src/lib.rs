mod metrics;
mod reading;
mod report;
mod stats;

pub use metrics::{METRICS, Metric, Unit};
pub use reading::Reading;
pub use report::{Cell, Options, Verdict, judge, read, report};
pub use stats::{Interval, ratio_interval};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
