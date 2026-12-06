use speechify_core::store::Store;
use speechify_core::teacher::Report;

const LAST_RUN: &str = "teacher_last_run";
pub(super) const LAST_REPORT: &str = "teacher_last_report";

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
