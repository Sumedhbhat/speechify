use crate::library::Library;
use serde::Serialize;
use speechify_core::store::Store;
use speechify_core::teacher::{self, Report};
use speechify_core::Result;
use std::path::PathBuf;

const LAST_RUN: &str = "teacher_last_run";
const LAST_REPORT: &str = "teacher_last_report";

pub(crate) fn last_run(store: &Store) -> Option<i64> {
    store.get(LAST_RUN).and_then(|value| value.parse().ok())
}

pub(crate) fn finished(store: &Store, now: i64) {
    let _ = store.set(LAST_RUN, &now.to_string());
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::{clock, library};
    use speechify_core::testing::dictation;

    #[test]
    fn status_reads_what_the_last_review_left() {
        let library = library("review-status");
        let empty = library.review_status(false);
        assert_eq!(
            (empty.running, empty.last_run, empty.report.is_none(), empty.waiting),
            (false, None, true, 0)
        );

        let store = library.connect().unwrap();
        let mut spoken = dictation("hello", "Slack", clock().now);
        spoken.audio = "a.wav".into();
        store.add_dictation(&spoken).unwrap();
        finished(&store, 42);
        save_report(
            &store,
            &Report {
                reviewed: 3,
                ..Report::default()
            },
        );
        let status = library.review_status(true);
        assert!(status.running);
        assert_eq!(status.last_run, Some(42));
        assert_eq!(status.report.unwrap().reviewed, 3);
        assert_eq!(status.waiting, 1);
        assert_eq!(
            serde_json::to_value(library.review_status(false)).unwrap()["last_run"],
            serde_json::json!(42)
        );
    }

    #[test]
    fn exports_reviewed_dictations_only() {
        let library = library("review-export");
        assert!(library
            .export_training()
            .unwrap_err()
            .starts_with("Nothing to export yet"));

        let store = library.connect().unwrap();
        let mut spoken = dictation("hello", "Slack", clock().now);
        spoken.audio = "a.wav".into();
        let id = store.add_dictation(&spoken).unwrap();
        store.save_review(id, "hello", "Hello.", 0.0, clock()).unwrap();
        let path = library.export_training().unwrap();
        assert_eq!(path, library.data_dir().join("training.jsonl"));
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("\"teacher_heard\":\"hello\""));

        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(library.export_training().unwrap_err().starts_with("Could not write"));
    }
}
