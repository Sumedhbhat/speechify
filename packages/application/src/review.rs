use crate::library::Library;
use serde::Serialize;
use speechify_core::store::Store;
use speechify_core::teacher::{self, Report};
use speechify_core::Result;
use std::path::PathBuf;

const LAST_RUN: &str = "teacher_last_run";
const LAST_REPORT: &str = "teacher_last_report";

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(crate) fn last_run(store: &Store) -> Option<i64> {
    store.get(LAST_RUN).and_then(|value| value.parse().ok())
}

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(crate) fn finished(store: &Store, now: i64) {
    let _ = store.set(LAST_RUN, &now.to_string());
}

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(crate) fn save_report(store: &Store, report: &Report) {
    let _ = store.set(LAST_REPORT, &serde_json::to_string(report).unwrap_or_default());
}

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

    pub fn export_training(&self) -> Result<PathBuf> {
        let lines = teacher::export(&self.store().all()?);
        if lines.is_empty() {
            return Err("Nothing to export yet. Dictations appear here after a nightly review.".into());
        }
        let path = self.data_dir().join("training.jsonl");
        std::fs::write(&path, lines).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        Ok(path)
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
