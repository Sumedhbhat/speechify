use super::record::{last_run, LAST_REPORT};
use crate::library::Library;
use serde::Serialize;
use speechify_core::teacher::Report;

#[derive(Debug, Serialize)]
pub struct TeacherStatus {
    running: bool,
    last_run: Option<i64>,
    report: Option<Report>,
    waiting: usize,
}

impl Library {
    pub fn review_status(&self, running: bool) -> TeacherStatus {
        let store = self.store();
        TeacherStatus {
            running,
            last_run: last_run(&store),
            report: store.get(LAST_REPORT).and_then(|json| serde_json::from_str(&json).ok()),
            waiting: store.pending_review(100_000).map(|rows| rows.len()).unwrap_or(0),
        }
    }
}

#[cfg(feature = "fakes")]
impl TeacherStatus {
    pub fn running(&self) -> bool {
        self.running
    }
    pub fn last_run(&self) -> Option<i64> {
        self.last_run
    }
    pub fn report(&self) -> Option<&Report> {
        self.report.as_ref()
    }
    pub fn waiting(&self) -> usize {
        self.waiting
    }
}
