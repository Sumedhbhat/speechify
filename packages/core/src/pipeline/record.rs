use crate::trace::StepSpan;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct StepRun {
    pub stage: &'static str,
    pub step: &'static str,
    pub start: Instant,
    pub took: Duration,
    pub changed: bool,
    pub before: String,
    pub after: String,
}

impl StepRun {
    pub fn new(
        stage: &'static str,
        step: &'static str,
        start: Instant,
        took: Duration,
        before: String,
        after: String,
    ) -> StepRun {
        let changed = before != after;
        StepRun::with_change(stage, step, start, took, changed, before, after)
    }

    pub fn with_change(
        stage: &'static str,
        step: &'static str,
        start: Instant,
        took: Duration,
        changed: bool,
        before: String,
        after: String,
    ) -> StepRun {
        let (before, after) = if changed { (before, after) } else { (String::new(), String::new()) };
        StepRun {
            stage,
            step,
            start,
            took,
            changed,
            before,
            after,
        }
    }

    pub fn at(&self, released: Instant) -> StepSpan {
        let at_ms = match self.start.checked_duration_since(released) {
            Some(after) => after.as_millis() as i64,
            None => -(released.duration_since(self.start).as_millis() as i64),
        };
        StepSpan {
            stage: self.stage.to_string(),
            step: self.step.to_string(),
            at_ms,
            us: self.took.as_micros().min(u32::MAX as u128) as u32,
            changed: self.changed,
            before: self.before.clone(),
            after: self.after.clone(),
        }
    }
}

pub fn spans(runs: &[StepRun], released: Instant) -> Vec<StepSpan> {
    let mut runs: Vec<&StepRun> = runs.iter().collect();
    runs.sort_by_key(|run| run.start);
    runs.into_iter().map(|run| run.at(released)).collect()
}
